import logging
import wave
from pathlib import Path
from config import Config

logger = logging.getLogger("NAVI_PiperTTS")


class PiperTTSFallback:
    """
    Fully offline local neural TTS helper:
    1. Local Kokoro-82M Neural Service (http://127.0.0.1:5000)
    2. Direct Kokoro-ONNX int8 in-process synthesis
    3. Direct Piper Python API synthesis
    4. Emergency Windows SAPI5 via pyttsx3
    """

    def __init__(self, model_path: str = None):
        default_piper = Path(Config.BASE_DIR) / "models" / "piper" / "en_GB-alan-medium.onnx"
        self.model_path = Path(model_path or (default_piper if default_piper.exists() else Config.PIPER_MODEL_PATH))
        self.local_tts_url = "http://127.0.0.1:5000/v1/audio/speech"

    def synthesize_to_file(self, text: str, output_wav_path: str) -> bool:
        """Renders speech to a target WAV file with automatic offline fallback."""
        clean_text = (text or "").strip()
        if not clean_text:
            return False

        out_path = Path(output_wav_path)
        out_path.parent.mkdir(parents=True, exist_ok=True)

        # 1. Local Neural TTS Service on port 5000 (handles Kokoro int8 -> Piper -> SAPI)
        try:
            import requests
            from core.local_auth import get_local_auth_token

            resp = requests.post(
                self.local_tts_url,
                json={"input": clean_text, "speed": 1.0},
                headers={"Authorization": f"Bearer {get_local_auth_token()}"},
                timeout=8,
            )
            if resp.status_code == 200 and len(resp.content) > 100:
                with open(out_path, "wb") as f:
                    f.write(resp.content)
                logger.info(f"Synthesized speech via local Neural TTS service -> {out_path}")
                return True
        except Exception as e:
            logger.debug(f"Local Neural TTS service on port 5000 unreachable: {e}")

        # 2. Direct Kokoro-ONNX int8 in-process synthesis
        try:
            kokoro_model = Path(Config.BASE_DIR) / "models" / "kokoro" / "kokoro-v1.0.int8.onnx"
            kokoro_voices = Path(Config.BASE_DIR) / "models" / "kokoro" / "voices-v1.0.bin"
            if not kokoro_model.exists():
                kokoro_model = Path(Config.BASE_DIR) / "models" / "kokoro" / "kokoro-v0_19.onnx"
                kokoro_voices = Path(Config.BASE_DIR) / "models" / "kokoro" / "voices.bin"
            if kokoro_model.exists() and kokoro_voices.exists():
                from kokoro_onnx import Kokoro
                import soundfile as sf
                engine = Kokoro(str(kokoro_model), str(kokoro_voices))
                samples, sample_rate = engine.create(clean_text, voice="bm_george", speed=1.0, lang="en-gb")
                sf.write(str(out_path), samples, sample_rate, format="WAV", subtype="PCM_16")
                logger.info(f"Synthesized speech via in-process Kokoro ONNX -> {out_path}")
                return True
        except Exception as e:
            logger.warning(f"In-process Kokoro ONNX synthesis error: {e}")

        # 3. Direct Piper Python API synthesis
        if self.model_path.exists():
            try:
                from piper import PiperVoice
                pv = PiperVoice.load(str(self.model_path))
                with wave.open(str(out_path), "wb") as wf:
                    pv.synthesize_wav(clean_text, wf)
                if out_path.exists() and out_path.stat().st_size > 100:
                    logger.info(f"Synthesized speech via Piper Python API -> {out_path}")
                    return True
            except Exception as e:
                logger.warning(f"Piper Python API error: {e}")

        # 4. Emergency Windows SAPI5 via pyttsx3
        try:
            import pyttsx3
            engine = pyttsx3.init()
            engine.setProperty("rate", 185)
            engine.save_to_file(clean_text, str(out_path))
            engine.runAndWait()
            engine.stop()
            if out_path.exists() and out_path.stat().st_size > 100:
                logger.info(f"Synthesized speech via emergency pyttsx3 SAPI -> {out_path}")
                return True
        except Exception as e:
            logger.error(f"Emergency pyttsx3 SAPI error: {e}")

        logger.error(f"All offline TTS engines failed for text: '{clean_text[:40]}...'")
        return False
