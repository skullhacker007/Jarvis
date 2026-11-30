import os
from pathlib import Path

# Load .env / .env.local file
BASE_DIR = Path(__file__).resolve().parent


def _read_local_env() -> dict[str, str]:
    values = {}
    env_file = BASE_DIR / ".env.local"
    if not env_file.exists():
        return values
    with open(env_file, "r", encoding="utf-8") as file:
        for raw_line in file:
            line = raw_line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, value = line.split("=", 1)
            values[key.strip()] = value.strip().strip("'\"")
    return values


LOCAL_ENV = _read_local_env()

try:
    from dotenv import load_dotenv
    load_dotenv(BASE_DIR / ".env.local")
    load_dotenv(BASE_DIR / ".env")
except ImportError:
    # Native lightweight fallback loader when python-dotenv is not installed
    for env_file in [BASE_DIR / ".env.local", BASE_DIR / ".env"]:
        if env_file.exists():
            try:
                with open(env_file, "r", encoding="utf-8") as f:
                    for line in f:
                        line = line.strip()
                        if line and not line.startswith("#") and "=" in line:
                            k, v = line.split("=", 1)
                            clean_k = k.strip()
                            clean_v = v.strip().strip("'\"")
                            os.environ.setdefault(clean_k, clean_v)
                            os.environ.setdefault(clean_k.upper(), clean_v)
            except Exception:
                pass

# Windows DPAPI Encrypted Vault Loader
def _load_dpapi_vault():
    if os.name != "nt":
        return
    for candidate in [BASE_DIR / "data" / "vault.enc", BASE_DIR / "src-tauri" / "data" / "vault.enc"]:
        if candidate.exists():
            try:
                import ctypes
                from ctypes import wintypes
                import json

                class DATA_BLOB(ctypes.Structure):
                    _fields_ = [("cbData", wintypes.DWORD), ("pbData", ctypes.POINTER(ctypes.c_char))]

                crypt32 = ctypes.windll.crypt32
                kernel32 = ctypes.windll.kernel32
                encrypted = candidate.read_bytes()
                in_blob = DATA_BLOB(len(encrypted), ctypes.cast(ctypes.create_string_buffer(encrypted), ctypes.POINTER(ctypes.c_char)))
                out_blob = DATA_BLOB()
                if crypt32.CryptUnprotectData(ctypes.byref(in_blob), None, None, None, None, 1, ctypes.byref(out_blob)):
                    decrypted = ctypes.string_at(out_blob.pbData, out_blob.cbData)
                    kernel32.LocalFree(out_blob.pbData)
                    secrets = json.loads(decrypted.decode("utf-8"))
                    for k, v in secrets.items():
                        os.environ.setdefault(k, str(v))
            except Exception:
                pass

_load_dpapi_vault()

class Config:
    # LiveKit
    LIVEKIT_URL = LOCAL_ENV.get("LIVEKIT_URL", "")
    LIVEKIT_API_KEY = LOCAL_ENV.get("LIVEKIT_API_KEY", LOCAL_ENV.get("LiveKit_API_KEY", ""))
    LIVEKIT_API_SECRET = LOCAL_ENV.get("LIVEKIT_API_SECRET", "")
    LIVEKIT_TOKEN = LOCAL_ENV.get("LIVEKIT_TOKEN", LOCAL_ENV.get("LiveKit_API_KEY", ""))

    # Cloud LLM provider settings are read from .env.local; model catalogs are discovered.
    ONEAI_API_KEY = LOCAL_ENV.get("ONEAI_API_KEY", "")
    ONEAI_BASE_URL = LOCAL_ENV.get("ONEAI_BASE_URL", "").rstrip("/")

    # Deepgram & Cartesia
    DEEPGRAM_API_KEY = LOCAL_ENV.get("DEEPGRAM_API_KEY", "")
    CARTESIA_API_KEY = LOCAL_ENV.get("CARTESIA_API_KEY", "")
    CARTESIA_VOICE_ID = LOCAL_ENV.get("CARTESIA_VOICE_ID", "")
    MOONSHINE_MODEL = LOCAL_ENV.get("MOONSHINE_MODEL", "").strip()
    OFFLINE_STT_MODEL = LOCAL_ENV.get("OFFLINE_STT_MODEL", "").strip()

    # Tavily Search
    TAVILY_API_KEY = LOCAL_ENV.get("TAVILY_API_KEY", "")

    # Optional PostgreSQL sync; no remote database is assumed.
    PG_HOST = LOCAL_ENV.get("PG_HOST", "")
    PG_PORT = int(LOCAL_ENV.get("PG_PORT", "5432"))
    PG_DATABASE = LOCAL_ENV.get("PG_DATABASE", "")
    PG_USER = LOCAL_ENV.get("PG_USER", "")
    PG_PASSWORD = LOCAL_ENV.get("PG_PASSWORD", "")

    # Offline Fallback / Local Primary
    OLLAMA_BASE_URL = LOCAL_ENV.get("OLLAMA_BASE_URL", "").rstrip("/")
    OLLAMA_EMBEDDING_MODEL = LOCAL_ENV.get("OLLAMA_EMBEDDING_MODEL", "")
    PIPER_MODEL_PATH = os.getenv("PIPER_MODEL_PATH", str(BASE_DIR / "models" / "piper" / "en_US-lessac-medium.onnx"))

    # Local Cache / Buffers
    CACHE_DIR = BASE_DIR / "data" / "cache"
    OFFLINE_QUEUE_FILE = CACHE_DIR / "offline_sync_queue.jsonl"

Config.CACHE_DIR.mkdir(parents=True, exist_ok=True)
