import asyncio
import io
import json
import os
import sys
import time
import wave
import numpy as np
import sounddevice as sd
import torch
import aiohttp
from aiohttp import web

from pipecat.frames.frames import (
    AudioRawFrame,
    Frame,
    InputAudioRawFrame,
    InterruptionFrame,
    TextFrame,
    UserStartedSpeakingFrame,
    UserStoppedSpeakingFrame,
)
from pipecat.pipeline.pipeline import Pipeline
from pipecat.pipeline.runner import PipelineRunner
from pipecat.pipeline.task import PipelineTask
from pipecat.processors.frame_processor import FrameDirection, FrameProcessor

# Ensure project root is on sys.path
SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_ROOT = os.path.abspath(os.path.join(SCRIPT_DIR, ".."))
if PROJECT_ROOT not in sys.path:
    sys.path.insert(0, PROJECT_ROOT)

from core.local_auth import build_aiohttp_security_middleware

from config import Config
from voice.ecapa_verifier import EcapaSpeakerVerifier
from voice.audio_enhancer import AudioEnhancer
from voice.text_postprocess import postprocess_transcript

SAMPLE_RATE = 16000
VAD_FRAME_SAMPLES = 512      # 32 ms @ 16 kHz (required by Silero VAD)
OWW_FRAME_SAMPLES = 1280     # 80 ms @ 16 kHz (required by openWakeWord)
CONTROL_PORT = int(os.environ.get("PIPECAT_CONTROL_PORT", "5007"))


def emit_event(payload: dict):
    print(json.dumps(payload, ensure_ascii=False), flush=True)


class SileroWakeWordProcessor(FrameProcessor):
    """
    Pipecat FrameProcessor combining:
    - Silero VAD (16 kHz neural voice activity detection)
    - openWakeWord ('hey_jarvis' ONNX wake-word detection)
    """

    def __init__(self):
        super().__init__()
        from silero_vad import load_silero_vad
        self._vad_model = load_silero_vad()
        self._vad_speaking = False
        self._silence_frames = 0
        self._speech_buffer = bytearray()

        # Initialize openWakeWord with configured wake-word model
        import openwakeword
        from openwakeword.model import Model as OWWModel

        wakeword_model = os.getenv("JARVIS_WAKEWORD_MODEL", "hey_jarvis").strip() or "hey_jarvis"
        try:
            openwakeword.utils.download_models([wakeword_model])
        except Exception:
            pass
        self._oww = OWWModel(wakeword_models=[wakeword_model], inference_framework="onnx")
        self._oww_buf = np.zeros(0, dtype=np.int16)
        self._vad_buf = np.zeros(0, dtype=np.int16)
        self._recent_ring = np.zeros(0, dtype=np.int16)
        self._last_wake_ts = 0.0
        self.muted = False
        self.tts_active = False
        self._last_partial_ts = 0.0
        self.enhancer = AudioEnhancer(sample_rate=SAMPLE_RATE)

    async def process_frame(self, frame: Frame, direction: FrameDirection):
        await super().process_frame(frame, direction)

        if not isinstance(frame, AudioRawFrame):
            await self.push_frame(frame, direction)
            return

        if self.muted:
            self._speech_buffer.clear()
            if self._vad_speaking:
                self._vad_speaking = False
                emit_event({"event": "vad", "speaking": False})
            return

        pcm_i16 = np.frombuffer(frame.audio, dtype=np.int16)
        # Apply WebRTC AEC3 + RNNoise before wake-word and VAD
        pcm_i16 = self.enhancer.process(pcm_i16)
        enhanced_bytes = pcm_i16.tobytes()

        # 1. openWakeWord check (1280-sample chunks)
        self._oww_buf = np.concatenate([self._oww_buf, pcm_i16])
        while len(self._oww_buf) >= OWW_FRAME_SAMPLES:
            chunk = self._oww_buf[:OWW_FRAME_SAMPLES]
            self._oww_buf = self._oww_buf[OWW_FRAME_SAMPLES:]
            preds = self._oww.predict(chunk)
            score = max(preds.values()) if preds else 0.0
            now = time.time()
            if score >= 0.55 and (now - self._last_wake_ts) > 2.0:
                self._last_wake_ts = now
                emit_event({"event": "wake_word", "text": "hey jarvis", "score": round(float(score), 3)})

        # 2. Silero VAD check (512-sample chunks via framing buffer)
        self._recent_ring = np.concatenate([self._recent_ring, pcm_i16])[-(SAMPLE_RATE * 4):]
        self._vad_buf = np.concatenate([self._vad_buf, pcm_i16])
        while len(self._vad_buf) >= VAD_FRAME_SAMPLES:
            vad_chunk = self._vad_buf[:VAD_FRAME_SAMPLES]
            self._vad_buf = self._vad_buf[VAD_FRAME_SAMPLES:]
            audio_f32 = vad_chunk.astype(np.float32) / 32768.0
            with torch.no_grad():
                prob = float(self._vad_model(torch.from_numpy(audio_f32), SAMPLE_RATE).item())

            speech_thresh = 0.45 if self._vad_speaking else (0.72 if self.tts_active else 0.58)
            if prob >= speech_thresh:
                self._silence_frames = 0
                self._speech_buffer.extend(vad_chunk.tobytes())
                if not self._vad_speaking:
                    self._vad_speaking = True
                    self._last_partial_ts = time.time()
                    emit_event({"event": "vad", "speaking": True, "ts_ms": round(time.perf_counter() * 1000, 1)})
                    if self.tts_active:
                        emit_event({"event": "interruption", "reason": "user_barge_in", "ts_ms": round(time.perf_counter() * 1000, 1)})
                        await self.push_frame(InterruptionFrame(), direction)
                    await self.push_frame(UserStartedSpeakingFrame(), direction)
                # Cap continuous speech buffer at 15 seconds to prevent unbounded growth
                if len(self._speech_buffer) >= SAMPLE_RATE * 2 * 15:
                    utterance = bytes(self._speech_buffer)
                    self._speech_buffer.clear()
                    self._vad_speaking = False
                    emit_event({"event": "vad", "speaking": False, "vad_completed_ts_ms": round(time.perf_counter() * 1000, 1)})
                    await self.push_frame(UserStoppedSpeakingFrame(), direction)
                    await self.push_frame(
                        InputAudioRawFrame(audio=utterance, sample_rate=SAMPLE_RATE, num_channels=1),
                        direction,
                    )
            else:
                if self._vad_speaking:
                    self._speech_buffer.extend(vad_chunk.tobytes())
                    self._silence_frames += 1
                    # ~0.4s silence (12 * 32ms = 384ms) ends the utterance
                    if self._silence_frames >= 12:
                        self._vad_speaking = False
                        self._silence_frames = 0
                        emit_event({"event": "vad", "speaking": False, "vad_completed_ts_ms": round(time.perf_counter() * 1000, 1)})
                        await self.push_frame(UserStoppedSpeakingFrame(), direction)
                        if len(self._speech_buffer) >= SAMPLE_RATE * 2 * 0.35:
                            utterance = bytes(self._speech_buffer)
                            self._speech_buffer.clear()
                            await self.push_frame(
                                InputAudioRawFrame(audio=utterance, sample_rate=SAMPLE_RATE, num_channels=1),
                                direction,
                            )
                        else:
                            self._speech_buffer.clear()


class EcapaAndSttProcessor(FrameProcessor):
    """
    Pipecat FrameProcessor performing:
    1. ECAPA-TDNN speaker verification on completed speech segments
    2. Moonshine ONNX primary local STT (with Faster-Whisper & optional cloud fallback)
    """

    def __init__(self, verifier: EcapaSpeakerVerifier):
        super().__init__()
        self._verifier = verifier
        self._moonshine_model = None
        self._moonshine_tokenizer = None
        self._faster_whisper = None
        self.last_audio_i16 = None

    def _load_offline_moonshine(self):
        if self._moonshine_model is not None and self._moonshine_tokenizer is not None:
            return self._moonshine_model, self._moonshine_tokenizer
        if not Config.MOONSHINE_MODEL:
            return None, None
        try:
            from moonshine_onnx import MoonshineOnnxModel, load_tokenizer
            model_name = Config.MOONSHINE_MODEL
            self._moonshine_model = MoonshineOnnxModel(model_name=model_name)
            self._moonshine_tokenizer = load_tokenizer()
            emit_event({"event": "offline_stt_loaded", "engine": "moonshine", "model": model_name})
            return self._moonshine_model, self._moonshine_tokenizer
        except Exception as e:
            emit_event({"event": "offline_stt_load_failed", "engine": "moonshine", "error": str(e)})
            return None, None

    @staticmethod
    def _pcm_to_wav_bytes(pcm_bytes: bytes) -> bytes:
        buf = io.BytesIO()
        with wave.open(buf, "wb") as wf:
            wf.setnchannels(1)
            wf.setsampwidth(2)
            wf.setframerate(SAMPLE_RATE)
            wf.writeframes(pcm_bytes)
        return buf.getvalue()

    def _load_offline_whisper(self):
        if self._faster_whisper is not None:
            return self._faster_whisper
        if not Config.OFFLINE_STT_MODEL:
            return None
        from faster_whisper import WhisperModel
        model_name = Config.OFFLINE_STT_MODEL
        cpu_threads = int(os.getenv("JARVIS_CPU_THREADS", "6"))
        self._faster_whisper = WhisperModel(
            model_name,
            device="cpu",
            compute_type="int8",
            cpu_threads=cpu_threads,
        )
        self._offline_model_name = model_name
        emit_event({"event": "offline_stt_loaded", "model": model_name})
        return self._faster_whisper

    async def _transcribe(self, pcm_bytes: bytes) -> tuple[str, str]:
        """Fully local STT: Moonshine ONNX primary with Faster-Whisper int8 fallback."""
        def _clean_stt_text(raw: str) -> str:
            t = postprocess_transcript((raw or "").strip(), project_root=PROJECT_ROOT)
            stripped = "".join(ch for ch in t if ch.isalnum() or ch.isspace()).strip()
            if not stripped or len(stripped) < 2:
                return ""
            if stripped.lower() in {"thank you", "thanks for watching", "you", "bye", "mbc"}:
                return ""
            return t

        def _transcribe_moonshine_sync() -> str:
            m_model, m_tok = self._load_offline_moonshine()
            if m_model is None or m_tok is None:
                return ""
            audio_f32 = np.frombuffer(pcm_bytes, dtype=np.int16).astype(np.float32) / 32768.0
            if audio_f32.size < 1600:
                return ""
            audio_in = audio_f32[None, :] if audio_f32.ndim == 1 else audio_f32
            tokens = m_model.generate(audio_in)
            return _clean_stt_text(" ".join(m_tok.decode_batch(tokens)))

        if os.getenv("JARVIS_DISABLE_MOONSHINE", "0") != "1":
            try:
                text = await asyncio.to_thread(_transcribe_moonshine_sync)
                if text:
                    return text, "moonshine_onnx"
            except Exception as e:
                emit_event({"event": "stt_error", "provider": "moonshine", "error": str(e)})

        # Offline Faster-Whisper int8 fallback
        if os.getenv("JARVIS_DISABLE_WHISPER", "0") != "1":
            try:
                model = await asyncio.to_thread(self._load_offline_whisper)
                if model is not None:
                    audio_f32 = np.frombuffer(pcm_bytes, dtype=np.int16).astype(np.float32) / 32768.0
                    segments, _ = await asyncio.to_thread(
                        model.transcribe,
                        audio_f32,
                        beam_size=1,
                        vad_filter=True,
                        language="en",
                    )
                    text = _clean_stt_text(" ".join(s.text.strip() for s in segments))
                    if text:
                        return text, "faster_whisper_int8"
            except Exception as e:
                emit_event({"event": "stt_error", "provider": "faster_whisper", "error": str(e)})
        return "", "none"

    async def process_frame(self, frame: Frame, direction: FrameDirection):
        await super().process_frame(frame, direction)
        if not isinstance(frame, AudioRawFrame):
            await self.push_frame(frame, direction)
            return

        pcm_i16 = np.frombuffer(frame.audio, dtype=np.int16)
        self.last_audio_i16 = pcm_i16

        # 1. ECAPA-TDNN speaker verification + SpeechBrain-compatible anti-spoofing
        ver = await asyncio.to_thread(self._verifier.verify_with_antispoof, pcm_i16)
        emit_event({
            "event": "speaker_verified",
            "verified": ver["verified"],
            "confidence": ver["confidence"],
            "is_live": ver["is_live"],
            "spoof_score": ver["spoof_score"],
            "message": ver["message"],
        })
        if not ver["verified"] or not ver["is_live"]:
            emit_event({
                "event": "speaker_rejected",
                "reason": ver["message"],
                "confidence": ver["confidence"],
                "is_live": ver["is_live"],
            })
            return

        # 2. Transcribe speech
        t_stt = time.perf_counter()
        text, stt_engine = await self._transcribe(frame.audio)
        stt_ms = round((time.perf_counter() - t_stt) * 1000, 1)
        if text:
            lower = text.lower()
            is_wake = any(w in lower for w in ("hey jarvis", "jarvis", "ok jarvis"))
            emit_event({
                "event": "speech",
                "text": text,
                "is_wake_word": is_wake,
                "stt_engine": stt_engine,
                "stt_ms": stt_ms,
            })
            await self.push_frame(TextFrame(text=text), direction)


async def run_control_server(vad_proc: SileroWakeWordProcessor, stt_proc: EcapaAndSttProcessor, verifier: EcapaSpeakerVerifier, probe_fn):
    async def handle_health(_req):
        return web.json_response({"status": "ok", "engine": "pipecat-silero-oww-ecapa"})

    async def handle_probe(_req):
        res = await probe_fn()
        return web.json_response(res)

    async def handle_mute(req):
        try:
            data = await req.json()
        except Exception:
            return web.json_response({"ok": False, "error": "Invalid JSON"}, status=400)
        vad_proc.muted = bool(data.get("muted", False))
        return web.json_response({"ok": True, "muted": vad_proc.muted})

    async def handle_tts_state(req):
        try:
            data = await req.json()
        except Exception:
            return web.json_response({"ok": False, "error": "Invalid JSON"}, status=400)
        vad_proc.tts_active = bool(data.get("speaking", False))
        return web.json_response({"ok": True, "tts_active": vad_proc.tts_active})

    async def handle_enroll(_req):
        # Use buffered pipeline mic audio if available to avoid contending with active InputStream
        def _record_and_enroll():
            if len(vad_proc._recent_ring) >= SAMPLE_RATE:
                return verifier.enroll(vad_proc._recent_ring[-int(3.0 * SAMPLE_RATE):])
            audio = sd.rec(int(3.0 * SAMPLE_RATE), samplerate=SAMPLE_RATE, channels=1, dtype="int16")
            sd.wait()
            return verifier.enroll(audio.reshape(-1))

        ok, msg = await asyncio.to_thread(_record_and_enroll)
        return web.json_response({"ok": ok, "message": msg}, status=200 if ok else 400)

    app = web.Application(middlewares=[build_aiohttp_security_middleware(public_paths=("/health",))])
    app.router.add_get("/health", handle_health)
    app.router.add_get("/probe", handle_probe)
    app.router.add_post("/mute", handle_mute)
    app.router.add_post("/tts_state", handle_tts_state)
    app.router.add_post("/enroll", handle_enroll)

    runner = web.AppRunner(app)
    await runner.setup()
    site = web.TCPSite(runner, "127.0.0.1", CONTROL_PORT)
    await site.start()


async def main():
    verifier = EcapaSpeakerVerifier()
    vad_oww = SileroWakeWordProcessor()
    ecapa_stt = EcapaAndSttProcessor(verifier)

    probe_status = {
        "mic": {"ok": False, "detail": "pending"},
        "vad": {"ok": False, "detail": "pending"},
        "stt": {"ok": False, "detail": "pending"},
    }
    mic_frame_seen = False

    async def run_mic_probe() -> dict:
        if mic_frame_seen:
            probe_status["mic"] = {"ok": True, "detail": "stream active"}
            return probe_status["mic"]

        def _read_one_frame():
            with sd.InputStream(
                samplerate=SAMPLE_RATE,
                channels=1,
                dtype="int16",
                blocksize=VAD_FRAME_SAMPLES,
            ) as stream:
                data, _ = stream.read(VAD_FRAME_SAMPLES)
                return int(len(data))

        try:
            t0 = time.perf_counter()
            n_frames = await asyncio.wait_for(asyncio.to_thread(_read_one_frame), timeout=10.0)
            ok = n_frames > 0
            probe_status["mic"] = {
                "ok": ok,
                "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
                "detail": "frame read ok" if ok else "empty frame",
            }
        except Exception as e:
            probe_status["mic"] = {"ok": False, "detail": str(e)}
        return probe_status["mic"]

    async def run_vad_probe() -> dict:
        def _vad_silent():
            dummy_vad = torch.zeros(VAD_FRAME_SAMPLES, dtype=torch.float32)
            with torch.no_grad():
                prob = float(vad_oww._vad_model(dummy_vad, SAMPLE_RATE).item())
            return prob

        try:
            t0 = time.perf_counter()
            prob = await asyncio.wait_for(asyncio.to_thread(_vad_silent), timeout=10.0)
            probe_status["vad"] = {
                "ok": True,
                "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
                "prob": round(prob, 4),
            }
        except Exception as e:
            probe_status["vad"] = {"ok": False, "detail": str(e)}
        return probe_status["vad"]

    async def run_stt_probe() -> dict:
        try:
            t0 = time.perf_counter()
            silence_1s = bytes(SAMPLE_RATE * 2)  # 1 second of 16kHz 16-bit mono silence
            _, engine = await asyncio.wait_for(ecapa_stt._transcribe(silence_1s), timeout=10.0)
            # Moonshine or Faster-Whisper loaded & processed 1s silence without error
            loaded = (
                ecapa_stt._moonshine_model is not None
                or ecapa_stt._faster_whisper is not None
                or engine != "none"
            )
            probe_status["stt"] = {
                "ok": loaded,
                "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
                "engine": "moonshine_onnx" if ecapa_stt._moonshine_model is not None else ("faster_whisper" if ecapa_stt._faster_whisper is not None else engine),
            }
        except Exception as e:
            probe_status["stt"] = {"ok": False, "detail": str(e)}
        return probe_status["stt"]

    async def run_all_probes() -> dict:
        tasks = []
        if not probe_status["mic"]["ok"]:
            tasks.append(run_mic_probe())
        if not probe_status["vad"]["ok"]:
            tasks.append(run_vad_probe())
        if not probe_status["stt"]["ok"]:
            tasks.append(run_stt_probe())
        if tasks:
            await asyncio.gather(*tasks)
        all_ok = probe_status["mic"]["ok"] and probe_status["vad"]["ok"] and probe_status["stt"]["ok"]
        return {"ok": all_ok, **probe_status}

    # Start control server immediately so /probe and /health are reachable
    await run_control_server(vad_oww, ecapa_stt, verifier, run_all_probes)

    # Run Mic, VAD, and STT (1s silence warmup) probes in parallel (~10s timeout each)
    probe_res = await run_all_probes()
    emit_event({"event": "voice_probes_complete", **probe_res})
    if probe_res["stt"]["ok"]:
        emit_event({"event": "stt_warmup_complete"})

    pipeline = Pipeline([vad_oww, ecapa_stt])
    task = PipelineTask(
        pipeline,
        idle_timeout_secs=None,
        cancel_on_idle_timeout=False,
        cancel_runner_on_idle_timeout=False,
    )
    runner = PipelineRunner(handle_sigint=False)

    loop = asyncio.get_running_loop()
    audio_queue: asyncio.Queue[bytes] = asyncio.Queue(maxsize=100)

    def _enqueue_audio(raw: bytes):
        try:
            audio_queue.put_nowait(raw)
        except asyncio.QueueFull:
            pass

    def mic_callback(indata, frames, time_info, status):
        nonlocal mic_frame_seen
        mic_frame_seen = True
        raw = indata.copy().tobytes()
        try:
            loop.call_soon_threadsafe(_enqueue_audio, raw)
        except Exception:
            pass

    async def feed_audio():
        while True:
            raw = await audio_queue.get()
            await task.queue_frame(InputAudioRawFrame(audio=raw, sample_rate=SAMPLE_RATE, num_channels=1))

    emit_event({"status": "ready", "engine": "Pipecat_Silero_OpenWakeWord_ECAPA", "probes": probe_res})

    async def _run_pipeline_loop():
        while True:
            try:
                with sd.InputStream(
                    samplerate=SAMPLE_RATE,
                    channels=1,
                    dtype="int16",
                    blocksize=VAD_FRAME_SAMPLES,
                    callback=mic_callback,
                ):
                    await asyncio.gather(runner.run(task), feed_audio())
            except Exception as e:
                emit_event({"event": "audio_stream_error", "error": str(e)})
                await asyncio.sleep(2.0)

    await _run_pipeline_loop()


if __name__ == "__main__":
    asyncio.run(main())
