# JARVIS Fully Offline Neural Voice Synthesis Engine
# Primary: Kokoro-82M ONNX int8 (Local Neural Weights)
# Fallback 1: Piper ONNX (Local Python API: en_GB-alan-medium)
# Emergency Fallback 2: Windows SAPI5 via pyttsx3

from collections import OrderedDict
import asyncio
import io
import os
import random
import sys
import tempfile
import threading
import time
import wave
from pathlib import Path
from aiohttp import web
import soundfile as sf

# Optimize ONNX / OpenMP thread count for i7-8700B (6 physical cores / 12 threads)
_CPU_THREADS = int(os.getenv("JARVIS_CPU_THREADS", "6"))
os.environ.setdefault("OMP_NUM_THREADS", str(_CPU_THREADS))
os.environ.setdefault("ORT_NUM_THREADS", str(_CPU_THREADS))

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_ROOT = os.path.abspath(os.path.join(SCRIPT_DIR, ".."))
if PROJECT_ROOT not in sys.path:
    sys.path.insert(0, PROJECT_ROOT)

from core.local_auth import build_aiohttp_security_middleware

MAX_TTS_CHARS = 5000
PROJECT_ROOT = os.path.abspath(os.path.join(SCRIPT_DIR, ".."))
ACK_DIR = os.path.join(PROJECT_ROOT, "data", "ack_clips")
GREETING_DIR = os.path.join(PROJECT_ROOT, "data", "greeting_clips")

MODEL_CANDIDATES = [
    os.path.join(PROJECT_ROOT, "models", "kokoro", "kokoro-v0_19.onnx"),
    os.path.join(PROJECT_ROOT, "models", "kokoro", "kokoro-v1.0.int8.onnx"),
]

VOICES_CANDIDATES = [
    os.path.join(PROJECT_ROOT, "models", "kokoro", "voices.bin"),
    os.path.join(PROJECT_ROOT, "models", "kokoro", "voices-v1.0.bin"),
]

PIPER_MODEL_CANDIDATES = [
    os.getenv("PIPER_MODEL_PATH", ""),
    os.path.join(PROJECT_ROOT, "models", "piper", "en_GB-alan-medium.onnx"),
    os.path.join(PROJECT_ROOT, "models", "piper", "en_US-lessac-medium.onnx"),
]

kokoro_model_path = next((p for p in MODEL_CANDIDATES if p and os.path.exists(p)), None)
kokoro_voices_path = next((p for p in VOICES_CANDIDATES if p and os.path.exists(p)), None)
piper_model_path = next((p for p in PIPER_MODEL_CANDIDATES if p and os.path.exists(p)), None)

DEFAULT_KOKORO_VOICE = os.getenv("JARVIS_TTS_VOICE", "").strip() or "bm_george"
KOKORO_VOICE_MAP = {
    "jarvis": DEFAULT_KOKORO_VOICE,
    "default": DEFAULT_KOKORO_VOICE,
    "george": "bm_george",
    "bm_george": "bm_george",
    "af_heart": "af_heart",
    "am_adam": "am_adam",
    "am_michael": "am_michael",
    "bf_emma": "bf_emma",
}

kokoro_engine = None
kokoro_available = False
if os.getenv("JARVIS_DISABLE_KOKORO", "0") != "1" and kokoro_model_path and kokoro_voices_path:
    try:
        from kokoro_onnx import Kokoro
        print(f"[Neural TTS] Initializing Kokoro ONNX (bm_george) from {kokoro_model_path} (threads={_CPU_THREADS})...", flush=True)
        kokoro_engine = Kokoro(kokoro_model_path, kokoro_voices_path)
        kokoro_available = True
        print("[Neural TTS] Kokoro ONNX (bm_george) loaded successfully.", flush=True)
    except Exception as e:
        print(f"[Neural TTS Warning] Failed to load Kokoro ONNX ({e}).", file=sys.stderr, flush=True)

piper_voice = None
piper_available = False
if os.getenv("JARVIS_DISABLE_PIPER", "0") != "1" and piper_model_path:
    try:
        from piper.voice import PiperVoice
        piper_voice = PiperVoice.load(piper_model_path)
        piper_available = True
        print(f"[Neural TTS] Piper ONNX loaded from {piper_model_path}.", flush=True)
    except Exception as e:
        print(f"[Neural TTS Warning] Failed to load Piper ONNX ({e}).", file=sys.stderr, flush=True)

_sapi_available = False
_sapi_lock = threading.Lock()
if os.getenv("JARVIS_DISABLE_SAPI", "0") != "1":
    try:
        import importlib.util as _ilu
        if _ilu.find_spec("pyttsx3") is not None:
            _sapi_available = True
    except Exception:
        _sapi_available = False

# Short-phrase LRU audio cache
_TTS_CACHE: OrderedDict[tuple, tuple[bytes, str, str]] = OrderedDict()
_TTS_CACHE_MAX = 96

# Rolling latency & engine metrics
_ENGINE_STATS = {
    "kokoro": {"calls": 0, "failures": 0, "avg_ms": 0.0},
    "piper": {"calls": 0, "failures": 0, "avg_ms": 0.0},
    "sapi": {"calls": 0, "failures": 0, "avg_ms": 0.0},
}


def _record_stat(engine: str, elapsed_ms: float, ok: bool):
    st = _ENGINE_STATS[engine]
    st["calls"] += 1
    if not ok:
        st["failures"] += 1
        return
    st["avg_ms"] = round((st["avg_ms"] * 0.8) + (elapsed_ms * 0.2), 1) if st["avg_ms"] > 0 else round(elapsed_ms, 1)


def generate_kokoro_sync(text: str, voice_name: str, speed: float = 1.0) -> bytes:
    """Generate audio synchronously using Kokoro ONNX int8 model and export as WAV bytes."""
    if not kokoro_available or kokoro_engine is None:
        return b""
    lang = "en-gb" if voice_name.startswith("b") else "en-us"
    samples, sample_rate = kokoro_engine.create(text, voice=voice_name, speed=speed, lang=lang)
    buf = io.BytesIO()
    sf.write(buf, samples, sample_rate, format="WAV", subtype="PCM_16")
    return buf.getvalue()


def generate_piper_sync(text: str) -> bytes:
    """Offline Piper Python API fallback returning WAV bytes."""
    if not piper_available or piper_voice is None:
        return b""
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wf:
        piper_voice.synthesize_wav(text, wf)
    return buf.getvalue()


def generate_sapi_sync(text: str) -> bytes:
    """Emergency offline Windows SAPI5 fallback via pyttsx3 returning WAV bytes."""
    if not _sapi_available:
        return b""
    import pyttsx3
    with _sapi_lock:
        with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tf:
            tmp_wav = tf.name
        try:
            engine = pyttsx3.init()
            engine.setProperty("rate", 185)
            engine.save_to_file(text, tmp_wav)
            engine.runAndWait()
            engine.stop()
            if os.path.exists(tmp_wav) and os.path.getsize(tmp_wav) > 100:
                with open(tmp_wav, "rb") as f:
                    return f.read()
        except Exception as e:
            print(f"[Neural TTS SAPI Error]: {e}", file=sys.stderr, flush=True)
        finally:
            try:
                os.remove(tmp_wav)
            except OSError:
                pass
    return b""


# Pre-generate and preload 5 acknowledgement clips
ACK_PHRASES = [
    ("yes_sir", "Yes, sir."),
    ("okay_sir", "Okay, sir."),
    ("sure_sir", "Sure, sir."),
    ("right_away_sir", "Right away, sir."),
    ("on_it_sir", "On it, sir."),
]
_ACK_CLIPS: list[tuple[str, str, bytes]] = []
_last_ack_key: str | None = None


def _ensure_and_preload_ack_clips():
    os.makedirs(ACK_DIR, exist_ok=True)
    loaded = []
    for key, phrase in ACK_PHRASES:
        wav_path = os.path.join(ACK_DIR, f"{key}.wav")
        wav_bytes = b""
        if os.path.exists(wav_path) and os.path.getsize(wav_path) > 100:
            with open(wav_path, "rb") as f:
                wav_bytes = f.read()
        elif kokoro_available and kokoro_engine is not None:
            try:
                wav_bytes = generate_kokoro_sync(phrase, DEFAULT_KOKORO_VOICE, 1.05)
                if wav_bytes:
                    with open(wav_path, "wb") as f:
                        f.write(wav_bytes)
            except Exception as e:
                print(f"[Neural TTS Ack Gen Error] {key}: {e}", file=sys.stderr, flush=True)
        elif piper_available and piper_voice is not None:
            wav_bytes = generate_piper_sync(phrase)
            if wav_bytes:
                with open(wav_path, "wb") as f:
                    f.write(wav_bytes)
        if wav_bytes:
            loaded.append((key, phrase, wav_bytes))
    return loaded


# Warm up models and preload acknowledgement clips on startup
_WARMED_UP = False
if kokoro_available and kokoro_engine is not None:
    try:
        _t0 = time.perf_counter()
        _ = generate_kokoro_sync("Systems are online and ready, sir.", DEFAULT_KOKORO_VOICE, 1.0)
        _WARMED_UP = True
        print(f"[Neural TTS] Kokoro ONNX warmed up in {(time.perf_counter() - _t0)*1000:.1f}ms", flush=True)
    except Exception:
        pass

if piper_available and piper_voice is not None:
    try:
        _t0 = time.perf_counter()
        _ = generate_piper_sync("Ready.")
        _WARMED_UP = True
        print(f"[Neural TTS] Piper ONNX warmed up in {(time.perf_counter() - _t0)*1000:.1f}ms", flush=True)
    except Exception:
        pass

_ACK_CLIPS = _ensure_and_preload_ack_clips()
print(f"[Neural TTS] Preloaded {len(_ACK_CLIPS)}/5 acknowledgement clips in memory.", flush=True)

GREETING_PHRASES = {
    "morning": ("good_morning_sir", "Good morning, sir."),
    "afternoon": ("good_afternoon_sir", "Good afternoon, sir."),
    "evening": ("good_evening_sir", "Good evening, sir."),
    "ready": ("all_systems_ready", "All systems are ready. I'm listening."),
    "welcome_init": (
        "welcome_init_sir",
        "Welcome back, sir. Jarvis systems are initializing. All AI models are currently loading. Establishing connections with neural networks.",
    ),
    "welcome_ready": (
        "welcome_ready_sir",
        "System diagnostics: Complete. AI agents: Online. Voice interface: Active. Neural network: Connected. All systems: Operational. Everything is ready, sir. Jarvis is online. At your service, sir.",
    ),
}
_GREETING_CLIPS: dict[str, tuple[str, bytes]] = {}


def _ensure_and_preload_greeting_clips():
    os.makedirs(GREETING_DIR, exist_ok=True)
    loaded = {}
    for part, (filename, phrase) in GREETING_PHRASES.items():
        wav_path = os.path.join(GREETING_DIR, f"{filename}.wav")
        wav_bytes = b""
        if os.path.exists(wav_path) and os.path.getsize(wav_path) > 100:
            with open(wav_path, "rb") as f:
                wav_bytes = f.read()
        elif kokoro_available and kokoro_engine is not None:
            try:
                wav_bytes = generate_kokoro_sync(phrase, DEFAULT_KOKORO_VOICE, 1.0)
                if wav_bytes:
                    with open(wav_path, "wb") as f:
                        f.write(wav_bytes)
            except Exception as e:
                print(f"[Neural TTS Greeting Gen Error] {part}: {e}", file=sys.stderr, flush=True)
        elif piper_available and piper_voice is not None:
            wav_bytes = generate_piper_sync(phrase)
            if wav_bytes:
                with open(wav_path, "wb") as f:
                    f.write(wav_bytes)
        if wav_bytes:
            loaded[part] = (phrase, wav_bytes)
    return loaded


_GREETING_CLIPS = _ensure_and_preload_greeting_clips()
print(f"[Neural TTS] Preloaded {len(_GREETING_CLIPS)}/{len(GREETING_PHRASES)} greeting clips in memory.", flush=True)


def _build_audio_response(body: bytes, content_type: str, engine_name: str, voice_name: str, extra_headers: dict | None = None):
    headers = {
        "Cache-Control": "no-cache",
        "X-Jarvis-Engine": engine_name,
        "X-Jarvis-Voice": voice_name,
    }
    if extra_headers:
        headers.update(extra_headers)
    return web.Response(body=body, content_type=content_type, headers=headers)


async def handle_ack(request):
    """Return a random preloaded acknowledgement clip without repeating the previous clip."""
    global _last_ack_key
    if not _ACK_CLIPS:
        return web.Response(status=503, text="No acknowledgement clips available")
    candidates = [c for c in _ACK_CLIPS if c[0] != _last_ack_key] or _ACK_CLIPS
    key, phrase, wav_bytes = random.choice(candidates)
    _last_ack_key = key
    return _build_audio_response(
        wav_bytes,
        "audio/wav",
        "Kokoro-Ack-Preloaded",
        DEFAULT_KOKORO_VOICE,
        extra_headers={"X-Jarvis-Ack-Key": key, "X-Jarvis-Ack-Phrase": phrase},
    )


async def handle_speech(request):
    try:
        try:
            data = await request.json()
        except Exception:
            return web.Response(status=400, text="Invalid JSON body")
        if not isinstance(data, dict):
            return web.Response(status=400, text="JSON object required")
        text = (data.get("input") or data.get("text") or "").strip()
        if not text:
            return web.Response(status=400, text="Missing input text")
        if len(text) > MAX_TTS_CHARS:
            return web.Response(status=413, text=f"Input exceeds maximum length of {MAX_TTS_CHARS} characters")

        req_voice = str(data.get("voice", "jarvis")).lower().strip()
        try:
            speed = max(0.6, min(1.8, float(data.get("speed", 1.0))))
        except (TypeError, ValueError):
            return web.Response(status=400, text="Invalid speed value")
        force_engine = str(data.get("engine", "auto")).lower().strip()

        cache_key = (text, req_voice, round(speed, 2), force_engine)
        if len(text) <= 120 and force_engine == "auto" and cache_key in _TTS_CACHE:
            cached_bytes, cached_ct, cached_eng = _TTS_CACHE[cache_key]
            _TTS_CACHE.move_to_end(cache_key)
            return _build_audio_response(cached_bytes, cached_ct, f"{cached_eng}-Cache", req_voice)

        # 1. Primary: Kokoro ONNX int8
        if force_engine in ("auto", "kokoro") and kokoro_available and kokoro_engine is not None:
            target_kokoro_voice = KOKORO_VOICE_MAP.get(req_voice, DEFAULT_KOKORO_VOICE)
            t0 = time.perf_counter()
            try:
                wav_bytes = await asyncio.to_thread(generate_kokoro_sync, text, target_kokoro_voice, speed)
                elapsed = (time.perf_counter() - t0) * 1000
                if wav_bytes and len(wav_bytes) > 100:
                    _record_stat("kokoro", elapsed, True)
                    if len(text) <= 120:
                        _TTS_CACHE[cache_key] = (wav_bytes, "audio/wav", "Kokoro-int8")
                        if len(_TTS_CACHE) > _TTS_CACHE_MAX:
                            _TTS_CACHE.popitem(last=False)
                    return _build_audio_response(wav_bytes, "audio/wav", "Kokoro-int8", target_kokoro_voice)
            except Exception as ke:
                _record_stat("kokoro", (time.perf_counter() - t0) * 1000, False)
                print(f"[Neural TTS Kokoro Error]: {ke}. Failing over to Piper...", file=sys.stderr, flush=True)

        # 2. Fallback 1: Piper ONNX
        if force_engine in ("auto", "piper") and piper_available and piper_voice is not None:
            t0 = time.perf_counter()
            try:
                piper_bytes = await asyncio.to_thread(generate_piper_sync, text)
                elapsed = (time.perf_counter() - t0) * 1000
                if piper_bytes and len(piper_bytes) > 100:
                    _record_stat("piper", elapsed, True)
                    return _build_audio_response(piper_bytes, "audio/wav", "Piper-ONNX", "en_GB-alan-medium")
            except Exception as pe:
                _record_stat("piper", (time.perf_counter() - t0) * 1000, False)
                print(f"[Neural TTS Piper Error]: {pe}. Failing over to Windows SAPI...", file=sys.stderr, flush=True)

        # 3. Emergency Fallback 2: Windows SAPI via pyttsx3
        if force_engine in ("auto", "sapi") and _sapi_available:
            t0 = time.perf_counter()
            sapi_bytes = await asyncio.to_thread(generate_sapi_sync, text)
            elapsed = (time.perf_counter() - t0) * 1000
            if sapi_bytes and len(sapi_bytes) > 100:
                _record_stat("sapi", elapsed, True)
                return _build_audio_response(sapi_bytes, "audio/wav", "Windows-SAPI-pyttsx3", "sapi5")
            _record_stat("sapi", elapsed, False)

        return web.Response(status=500, text="All offline TTS engines failed to produce audio")
    except Exception as e:
        print(f"[Neural TTS Error]: {e}", file=sys.stderr, flush=True)
        return web.Response(status=500, text="Internal TTS synthesis error")


async def handle_health(request):
    active_engine = (
        "Kokoro-int8" if kokoro_available
        else ("Piper-ONNX" if piper_available else ("Windows-SAPI" if _sapi_available else "none"))
    )
    return web.json_response({
        "status": "online",
        "offline_only": True,
        "warmed_up": _WARMED_UP,
        "engine": active_engine,
        "kokoro_ready": kokoro_available,
        "piper_ready": piper_available,
        "sapi_ready": _sapi_available,
        "ack_clips_loaded": len(_ACK_CLIPS),
        "cpu_threads": _CPU_THREADS,
        "default_voice": DEFAULT_KOKORO_VOICE,
        "cache_entries": len(_TTS_CACHE),
        "engine_stats": _ENGINE_STATS,
    })


async def handle_speech_stream(request):
    """TTS endpoint returning a single valid WAV (Kokoro -> Piper -> SAPI fallback)."""
    try:
        try:
            data = await request.json()
        except Exception:
            return web.Response(status=400, text="Invalid JSON body")
        if not isinstance(data, dict):
            return web.Response(status=400, text="JSON object required")
        text = str(data.get("input", data.get("text", ""))).strip()
        if not text:
            return web.Response(status=400, text="Missing input text")
        if len(text) > MAX_TTS_CHARS:
            return web.Response(status=413, text=f"Input exceeds maximum length of {MAX_TTS_CHARS} characters")
        voice_req = str(data.get("voice", DEFAULT_KOKORO_VOICE)).lower()
        target_kokoro_voice = KOKORO_VOICE_MAP.get(voice_req, DEFAULT_KOKORO_VOICE)
        try:
            speed = max(0.6, min(1.8, float(data.get("speed", 0.98))))
        except (TypeError, ValueError):
            return web.Response(status=400, text="Invalid speed value")

        if kokoro_available and kokoro_engine is not None:
            wav_bytes = await asyncio.to_thread(generate_kokoro_sync, text, target_kokoro_voice, speed)
            if wav_bytes and len(wav_bytes) > 100:
                return _build_audio_response(wav_bytes, "audio/wav", "Kokoro-int8", target_kokoro_voice)

        if piper_available and piper_voice is not None:
            wav_bytes = await asyncio.to_thread(generate_piper_sync, text)
            if wav_bytes and len(wav_bytes) > 100:
                return _build_audio_response(wav_bytes, "audio/wav", "Piper-ONNX", "en_GB-alan-medium")

        if _sapi_available:
            wav_bytes = await asyncio.to_thread(generate_sapi_sync, text)
            if wav_bytes and len(wav_bytes) > 100:
                return _build_audio_response(wav_bytes, "audio/wav", "Windows-SAPI-pyttsx3", "sapi5")

        return web.Response(status=500, text="All offline TTS engines failed")
    except Exception as e:
        print(f"[Neural TTS Stream Error]: {e}", file=sys.stderr, flush=True)
        return web.Response(status=500, text="Internal TTS stream error")


async def handle_greeting(request):
    """Return a pre-rendered Kokoro greeting clip by part (morning, afternoon, evening, ready)."""
    part = str(request.query.get("part", "morning")).lower().strip()
    if part not in GREETING_PHRASES:
        part = "morning"
    if part in _GREETING_CLIPS:
        phrase, wav_bytes = _GREETING_CLIPS[part]
        return _build_audio_response(
            wav_bytes,
            "audio/wav",
            "Kokoro-Greeting-Preloaded",
            DEFAULT_KOKORO_VOICE,
            extra_headers={"X-Jarvis-Greeting-Part": part, "X-Jarvis-Greeting-Phrase": phrase},
        )
    return web.Response(status=503, text="Greeting clip not available")


async def handle_probe(request):
    """Probe TTS synthesis through Kokoro -> Piper -> SAPI fallback chain (~10s timeout)."""
    phrase = "Ready."
    t0 = time.perf_counter()

    async def _run_chain():
        if kokoro_available and kokoro_engine is not None:
            try:
                b = await asyncio.to_thread(generate_kokoro_sync, phrase, DEFAULT_KOKORO_VOICE, 1.0)
                if b and len(b) > 100:
                    return True, "Kokoro-int8"
            except Exception:
                pass
        if piper_available and piper_voice is not None:
            try:
                b = await asyncio.to_thread(generate_piper_sync, phrase)
                if b and len(b) > 100:
                    return True, "Piper-ONNX"
            except Exception:
                pass
        if _sapi_available:
            try:
                b = await asyncio.to_thread(generate_sapi_sync, phrase)
                if b and len(b) > 100:
                    return True, "Windows-SAPI"
            except Exception:
                pass
        return False, "none"

    try:
        ok, eng = await asyncio.wait_for(_run_chain(), timeout=10.0)
        return web.json_response({
            "ok": ok,
            "engine": eng,
            "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
            "greeting_clips": len(_GREETING_CLIPS),
            "ack_clips": len(_ACK_CLIPS),
        })
    except Exception as e:
        return web.json_response({
            "ok": False,
            "engine": "none",
            "error": str(e),
            "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
        }, status=503)


app = web.Application(middlewares=[build_aiohttp_security_middleware(public_paths=("/health", "/"))])
app.router.add_post("/v1/audio/speech", handle_speech)
app.router.add_get("/v1/audio/ack", handle_ack)
app.router.add_get("/v1/audio/greeting", handle_greeting)
app.router.add_post("/tts/stream", handle_speech_stream)
app.router.add_get("/probe", handle_probe)
app.router.add_get("/health", handle_health)
app.router.add_get("/", handle_health)

if __name__ == "__main__":
    port = 5000
    if len(sys.argv) > 1:
        try:
            port = int(sys.argv[1])
        except ValueError:
            pass
    print(f"[Neural TTS] Starting JARVIS Offline Speech Matrix (Kokoro int8 -> Piper -> SAPI) on http://127.0.0.1:{port}...", flush=True)
    web.run_app(app, host="127.0.0.1", port=port, print=None)
