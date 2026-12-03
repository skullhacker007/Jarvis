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
    BASE_DIR = BASE_DIR

    # Primary Cloud AI Model Provider (Groq)
    GROQ_API_KEY = LOCAL_ENV.get("GROQ_API_KEY", os.getenv("GROQ_API_KEY", ""))
    GROQ_BASE_URL = LOCAL_ENV.get(
        "GROQ_BASE_URL",
        os.getenv("GROQ_BASE_URL", "https://api.groq.com/openai/v1"),
    ).rstrip("/")
    FREEMODEL_API_KEY = LOCAL_ENV.get("FREEMODEL_API_KEY", os.getenv("FREEMODEL_API_KEY", ""))
    FREEMODEL_BASE_URL = LOCAL_ENV.get(
        "FREEMODEL_BASE_URL",
        os.getenv("FREEMODEL_BASE_URL", "https://freemodel.in/v1"),
    ).rstrip("/")
    EXPLABS_API_KEY = LOCAL_ENV.get("EXPLABS_API_KEY", os.getenv("EXPLABS_API_KEY", ""))
    EXPLABS_BASE_URL = LOCAL_ENV.get(
        "EXPLABS_BASE_URL",
        os.getenv("EXPLABS_BASE_URL", ""),
    ).rstrip("/")
    COARENA_API_KEY = LOCAL_ENV.get("COARENA_API_KEY", os.getenv("COARENA_API_KEY", ""))
    COARENA_BASE_URL = LOCAL_ENV.get(
        "COARENA_BASE_URL",
        os.getenv("COARENA_BASE_URL", ""),
    ).rstrip("/")

    # Tavily Search
    TAVILY_API_KEY = LOCAL_ENV.get("TAVILY_API_KEY", os.getenv("TAVILY_API_KEY", ""))

    # Google Sheets (optional until explicitly configured)
    GOOGLE_SHEETS_CREDENTIALS_FILE = LOCAL_ENV.get(
        "GOOGLE_SHEETS_CREDENTIALS_FILE",
        os.getenv("GOOGLE_SHEETS_CREDENTIALS_FILE", ""),
    )
    GOOGLE_SHEET_ID = LOCAL_ENV.get("GOOGLE_SHEET_ID", os.getenv("GOOGLE_SHEET_ID", ""))
    GOOGLE_SHEETS_TEST_ID = LOCAL_ENV.get(
        "GOOGLE_SHEETS_TEST_ID",
        os.getenv("GOOGLE_SHEETS_TEST_ID", ""),
    )

    # Deepgram STT & Cartesia TTS
    DEEPGRAM_API_KEY = LOCAL_ENV.get("DEEPGRAM_API_KEY", os.getenv("DEEPGRAM_API_KEY", ""))
    CARTESIA_API_KEY = LOCAL_ENV.get("CARTESIA_API_KEY", os.getenv("CARTESIA_API_KEY", ""))
    CARTESIA_VOICE_ID = LOCAL_ENV.get("CARTESIA_VOICE_ID", os.getenv("CARTESIA_VOICE_ID", ""))

    # Optional PostgreSQL sync; no remote database is assumed.
    PG_HOST = LOCAL_ENV.get("PG_HOST", "")
    PG_PORT = int(LOCAL_ENV.get("PG_PORT", "5432"))
    PG_DATABASE = LOCAL_ENV.get("PG_DATABASE", "")
    PG_USER = LOCAL_ENV.get("PG_USER", "")
    PG_PASSWORD = LOCAL_ENV.get("PG_PASSWORD", "")

    # Optional local model services
    OLLAMA_BASE_URL = LOCAL_ENV.get(
        "OLLAMA_BASE_URL",
        os.getenv("OLLAMA_BASE_URL", ""),
    ).rstrip("/")
    MOONSHINE_MODEL = LOCAL_ENV.get("MOONSHINE_MODEL", os.getenv("MOONSHINE_MODEL", ""))
    OFFLINE_STT_MODEL = LOCAL_ENV.get("OFFLINE_STT_MODEL", os.getenv("OFFLINE_STT_MODEL", ""))
    PIPER_MODEL_PATH = Path(
        LOCAL_ENV.get(
            "PIPER_MODEL_PATH",
            os.getenv(
                "PIPER_MODEL_PATH",
                str(BASE_DIR / "models" / "piper" / "en_GB-alan-medium.onnx"),
            ),
        )
    )

    # Local Cache / Buffers
    CACHE_DIR = BASE_DIR / "data" / "cache"
    OFFLINE_QUEUE_FILE = CACHE_DIR / "offline_sync_queue.jsonl"

Config.CACHE_DIR.mkdir(parents=True, exist_ok=True)
