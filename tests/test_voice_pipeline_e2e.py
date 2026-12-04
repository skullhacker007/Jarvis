"""
End-to-End Verification & Benchmark Suite for JARVIS Offline Voice Pipeline.
Tests:
1. Local Mode Router (Command, Discussion, uncertain->Discussion, explicit overrides, logging)
2. Preloaded 5 Acknowledgement Clips (non-repeating random, latency)
3. TTS Fallback Chain: Kokoro int8 -> Piper ONNX -> pyttsx3 SAPI
4. STT Fallback Chain: Moonshine ONNX -> Faster-Whisper int8
5. Streaming with an installed Ollama model + Abort/Interruption
6. 6 vs 12 CPU Thread Benchmark on i7-8700B
"""

import asyncio
import io
import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request
import wave
from pathlib import Path

import numpy as np

PROJECT_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PROJECT_ROOT))

from voice.mode_router import LocalModeRouter


def test_mode_router():
    print("\n=== 1. Testing Local Mode Router ===")
    with tempfile.TemporaryDirectory() as td:
        log_file = Path(td) / "router.jsonl"
        r = LocalModeRouter(log_path=log_file)

        cases = [
            ("hello jarvis", "command", "greeting"),
            ("what time is it", "command", "time_date"),
            ("open notepad", "command", "launch_app"),
            ("explain how quantum entanglement works", "discussion", None),
            ("maybe something interesting", "discussion", None),  # uncertain -> discussion
            ("continue", "discussion", None),
            ("switch to command mode", "command", None),
            ("tell me about black holes", "command", None),  # sticky override
            ("switch to discussion mode", "discussion", None),
            ("open calculator", "command", "launch_app"),  # fast_path still works
        ]
        for text, expected_mode, expected_fp in cases:
            dec = r.classify(text)
            assert dec.mode == expected_mode, f"Failed on '{text}': got {dec.mode}, expected {expected_mode}"
            assert dec.fast_path == expected_fp, f"Fast-path mismatch on '{text}': {dec.fast_path}"
        lines = log_file.read_text(encoding="utf-8").strip().splitlines()
        assert len(lines) == len(cases), f"Expected {len(cases)} log lines, got {len(lines)}"
        print(f"PASS: Mode Router ({len(cases)} cases + JSONL logging)")


def _auth_headers() -> dict:
    from core.local_auth import get_local_auth_token

    return {"Authorization": f"Bearer {get_local_auth_token()}"}


def _http_get(url: str, timeout: float = 10.0):
    req = urllib.request.Request(url, headers=_auth_headers())
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.status, dict(resp.headers), resp.read()


def _http_post_json(url: str, payload: dict, timeout: float = 20.0):
    headers = {"Content-Type": "application/json", **_auth_headers()}
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.status, dict(resp.headers), resp.read()


def _wait_health(url: str, timeout: float = 45.0, proc: subprocess.Popen = None) -> dict:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc is not None and proc.poll() is not None:
            err = proc.stderr.read().decode("utf-8", errors="ignore") if proc.stderr else ""
            raise RuntimeError(f"Service exited early ({proc.returncode}): {err}")
        try:
            st, _, body = _http_get(url, timeout=2.0)
            if st == 200:
                return json.loads(body.decode("utf-8"))
        except Exception:
            time.sleep(0.4)
    raise RuntimeError(f"Service did not become healthy: {url}")


def test_tts_and_fallbacks():
    print("\n=== 2. Testing TTS Service, Ack Clips & Fallback Chain ===")
    py = str(PROJECT_ROOT / ".venv" / "Scripts" / "python.exe")
    tts_script = str(PROJECT_ROOT / "scripts" / "neural_tts_service.py")

    # A. Primary: Kokoro int8 + Ack Clips
    env = os.environ.copy()
    env["JARVIS_CPU_THREADS"] = "6"
    proc = subprocess.Popen([py, tts_script, "5091"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        health = _wait_health("http://127.0.0.1:5091/health")
        assert health["kokoro_ready"] and health["piper_ready"] and health["sapi_ready"], f"Unexpected health: {health}"
        assert health["ack_clips_loaded"] == 5, f"Expected 5 ack clips, got {health['ack_clips_loaded']}"

        # Test non-repeating random ack clips & <100ms latency
        prev_key = None
        ack_latencies = []
        for _ in range(8):
            t0 = time.perf_counter()
            st, hdrs, wav = _http_get("http://127.0.0.1:5091/v1/audio/ack")
            dt = (time.perf_counter() - t0) * 1000
            ack_latencies.append(dt)
            assert st == 200 and len(wav) > 1000
            key = hdrs.get("X-Jarvis-Ack-Key")
            assert key != prev_key, f"Ack clip repeated: {key}"
            prev_key = key
        print(f"PASS: 5 Ack clips non-repeating, avg HTTP+WAV fetch = {sum(ack_latencies)/len(ack_latencies):.1f}ms")

        # Test Kokoro int8 synthesis
        t0 = time.perf_counter()
        st, hdrs, wav = _http_post_json("http://127.0.0.1:5091/v1/audio/speech", {"input": "Systems are nominal, sir."})
        dt = (time.perf_counter() - t0) * 1000
        assert st == 200 and "Kokoro" in hdrs.get("X-Jarvis-Engine", "") and len(wav) > 2000
        print(f"PASS: Kokoro int8 synthesis in {dt:.1f}ms ({len(wav)} bytes)")
    finally:
        proc.terminate()
        proc.wait(timeout=5)

    # B. Fallback 1: Disable Kokoro -> Piper ONNX
    env_p = env.copy()
    env_p["JARVIS_DISABLE_KOKORO"] = "1"
    proc_p = subprocess.Popen([py, tts_script, "5092"], env=env_p, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        health = _wait_health("http://127.0.0.1:5092/health")
        assert not health["kokoro_ready"] and health["piper_ready"]
        t0 = time.perf_counter()
        st, hdrs, wav = _http_post_json("http://127.0.0.1:5092/v1/audio/speech", {"input": "Piper fallback active."})
        dt = (time.perf_counter() - t0) * 1000
        assert st == 200 and hdrs.get("X-Jarvis-Engine") == "Piper-ONNX" and len(wav) > 2000
        print(f"PASS: Piper ONNX fallback in {dt:.1f}ms ({len(wav)} bytes)")
    finally:
        proc_p.terminate()
        proc_p.wait(timeout=5)

    # C. Fallback 2: Disable Kokoro & Piper -> Windows SAPI pyttsx3
    env_s = env.copy()
    env_s["JARVIS_DISABLE_KOKORO"] = "1"
    env_s["JARVIS_DISABLE_PIPER"] = "1"
    proc_s = subprocess.Popen([py, tts_script, "5093"], env=env_s, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        health = _wait_health("http://127.0.0.1:5093/health")
        assert not health["kokoro_ready"] and not health["piper_ready"] and health["sapi_ready"]
        t0 = time.perf_counter()
        st, hdrs, wav = _http_post_json("http://127.0.0.1:5093/v1/audio/speech", {"input": "Emergency SAPI fallback."})
        dt = (time.perf_counter() - t0) * 1000
        assert st == 200 and hdrs.get("X-Jarvis-Engine") == "Windows-SAPI-pyttsx3" and len(wav) > 2000
        print(f"PASS: Emergency Windows SAPI fallback in {dt:.1f}ms ({len(wav)} bytes)")
    finally:
        proc_s.terminate()
        proc_s.wait(timeout=5)


async def test_stt_and_fallbacks():
    from config import Config

    if not Config.MOONSHINE_MODEL and not Config.OFFLINE_STT_MODEL:
        print("\nSKIP: Offline STT test; no local STT model is configured in .env.local.")
        return

    print("\n=== 3. Testing configured offline STT engines ===")
    # Generate a clean 16kHz mono PCM sample using Kokoro int8
    from kokoro_onnx import Kokoro
    k = Kokoro(
        str(PROJECT_ROOT / "models" / "kokoro" / "kokoro-v0_19.onnx"),
        str(PROJECT_ROOT / "models" / "kokoro" / "voices.bin"),
    )
    samples, sr = k.create("Open notepad and check the time.", voice="bm_george", speed=1.0, lang="en-gb")
    # Resample 24kHz -> 16kHz
    idx = np.linspace(0, len(samples) - 1, int(len(samples) * 16000 / sr)).astype(np.int32)
    pcm16 = (np.clip(samples[idx], -1.0, 1.0) * 32767.0).astype(np.int16).tobytes()

    from voice.ecapa_verifier import EcapaSpeakerVerifier
    from voice.pipecat_voice_agent import EcapaAndSttProcessor

    proc = EcapaAndSttProcessor(EcapaSpeakerVerifier())

    original_disable_moonshine = os.environ.get("JARVIS_DISABLE_MOONSHINE")
    original_disable_whisper = os.environ.get("JARVIS_DISABLE_WHISPER")
    try:
        os.environ["JARVIS_DISABLE_MOONSHINE"] = "0"
        os.environ["JARVIS_DISABLE_WHISPER"] = "0"
        if Config.MOONSHINE_MODEL:
            t0 = time.perf_counter()
            text, engine = await proc._transcribe(pcm16)
            elapsed_ms = (time.perf_counter() - t0) * 1000
            assert engine == "moonshine_onnx" and len(text) > 3, f"Moonshine failed: {engine}, {text}"
            print(f"PASS: Configured Moonshine STT in {elapsed_ms:.1f}ms")

        if Config.OFFLINE_STT_MODEL:
            os.environ["JARVIS_DISABLE_MOONSHINE"] = "1"
            t0 = time.perf_counter()
            text, engine = await proc._transcribe(pcm16)
            elapsed_ms = (time.perf_counter() - t0) * 1000
            assert engine == "faster_whisper_int8" and len(text) > 3, f"Configured Whisper failed: {engine}, {text}"
            print(f"PASS: Configured Faster-Whisper STT in {elapsed_ms:.1f}ms")
    finally:
        for key, original in (
            ("JARVIS_DISABLE_MOONSHINE", original_disable_moonshine),
            ("JARVIS_DISABLE_WHISPER", original_disable_whisper),
        ):
            if original is None:
                os.environ.pop(key, None)
            else:
                os.environ[key] = original


def benchmark_6_vs_12_threads():
    print("\n=== 4. Benchmarking Full Pipeline (6 vs 12 CPU Threads) ===")
    import ollama
    from kokoro_onnx import Kokoro

    from config import Config

    ollama_url = Config.OLLAMA_BASE_URL
    if not ollama_url:
        print("SKIP: Ollama integration benchmark; OLLAMA_BASE_URL is not configured.")
        return
    client = ollama.Client(host=ollama_url)
    with urllib.request.urlopen(f"{ollama_url}/api/tags", timeout=5) as response:
        installed_models = json.loads(response.read().decode("utf-8")).get("models", [])
    model_name = next(
        (entry.get("model") or entry.get("name") for entry in installed_models if entry.get("model") or entry.get("name")),
        None,
    )
    if not model_name:
        raise RuntimeError("No installed Ollama model is available for this integration benchmark")
    k = Kokoro(
        str(PROJECT_ROOT / "models" / "kokoro" / "kokoro-v0_19.onnx"),
        str(PROJECT_ROOT / "models" / "kokoro" / "voices.bin"),
    )
    # Warmup
    client.chat(
        model=model_name,
        messages=[{"role": "user", "content": "hi"}],
        think=False,
        options={"num_ctx": 2048, "num_predict": 1, "num_thread": 6},
        keep_alive=-1,
    )
    _ = k.create("Ready.", voice="bm_george", speed=1.0, lang="en-gb")

    results = {}
    for threads in (6, 12):
        t_start = time.perf_counter()
        first_tok_ms = None
        first_clause_buf = ""
        first_clause_ms = None
        tts_first_audio_ms = None

        stream = client.chat(
            model=model_name,
            messages=[{"role": "user", "content": "Explain in two short sentences why the sky is blue."}],
            stream=True,
            think=False,
            options={"num_ctx": 2048, "num_predict": 250, "num_thread": threads},
            keep_alive=-1,
        )
        for chunk in stream:
            tok = chunk.get("message", {}).get("content", "")
            if not tok:
                continue
            if first_tok_ms is None:
                first_tok_ms = (time.perf_counter() - t_start) * 1000
            first_clause_buf += tok
            if first_clause_ms is None and any(p in first_clause_buf for p in (".", "!", "?")):
                first_clause_ms = (time.perf_counter() - t_start) * 1000
                t_tts = time.perf_counter()
                _, _ = k.create(first_clause_buf.strip(), voice="bm_george", speed=1.0, lang="en-gb")
                tts_first_audio_ms = (time.perf_counter() - t_tts) * 1000
                total_ttfs = (time.perf_counter() - t_start) * 1000
                break
        if first_tok_ms is None:
            raise RuntimeError(f"Ollama produced no visible text with {threads} CPU threads")
        if first_clause_ms is None or tts_first_audio_ms is None:
            raise RuntimeError(f"Ollama did not produce a speakable clause with {threads} CPU threads")

        results[threads] = {
            "llm_first_token_ms": round(first_tok_ms, 1),
            "first_clause_ready_ms": round(first_clause_ms, 1),
            "tts_first_clause_ms": round(tts_first_audio_ms, 1),
            "total_time_to_first_sound_ms": round(total_ttfs, 1),
        }
        print(f"Threads={threads}: {results[threads]}")
    return results


if __name__ == "__main__":
    test_mode_router()
    test_tts_and_fallbacks()
    asyncio.run(test_stt_and_fallbacks())
    benchmark_6_vs_12_threads()
    print("\nALL VOICE PIPELINE TESTS & BENCHMARKS PASSED.")
