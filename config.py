import logging
import os
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent
_logger = logging.getLogger("NAVI_Config")


def _parse_env_file(env_file: Path) -> dict[str, str]:
    values: dict[str, str] = {}
    if not env_file.exists():
        return values
    try:
        with open(env_file, "r", encoding="utf-8") as file:
            for raw_line in file:
                line = raw_line.strip()
                if not line or line.startswith("#") or "=" not in line:
                    continue
                key, value = line.split("=", 1)
                clean_k = key.strip()
                clean_v = value.strip().strip("'\"")
                values[clean_k] = clean_v
    except OSError as exc:
        _logger.debug("Failed to read env file %s: %s", env_file, exc)
    return values


def _load_dpapi_vault() -> dict[str, str]:
    vault_values: dict[str, str] = {}
    if os.name != "nt":
        return vault_values
    for candidate in [BASE_DIR / "data" / "vault.enc", BASE_DIR / "src-tauri" / "data" / "vault.enc"]:
        if not candidate.exists():
            continue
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
                if isinstance(secrets, dict):
                    for k, v in secrets.items():
                        sval = str(v)
                        vault_values[k] = sval
                        os.environ.setdefault(k, sval)
                break
        except Exception as exc:
            _logger.debug("Failed to decrypt DPAPI vault %s: %s", candidate, exc)
    return vault_values


# Load DPAPI vault first so encrypted secrets take precedence over plaintext .env files
VAULT_ENV = _load_dpapi_vault()

LOCAL_ENV: dict[str, str] = {}
for _env_path in (BASE_DIR / ".env.local", BASE_DIR / ".env"):
    for _k, _v in _parse_env_file(_env_path).items():
        LOCAL_ENV.setdefault(_k, _v)
        os.environ.setdefault(_k, _v)
        os.environ.setdefault(_k.upper(), _v)


def _cfg(key: str, default: str = "") -> str:
    return VAULT_ENV.get(key) or os.getenv(key) or LOCAL_ENV.get(key) or default


def _discover_piper_model() -> Path:
    configured = _cfg("PIPER_MODEL_PATH", "")
    if configured:
        return Path(configured)
    piper_dir = BASE_DIR / "models" / "piper"
    if piper_dir.is_dir():
        found = sorted(piper_dir.glob("*.onnx"))
        if found:
            return found[0]
    return piper_dir / "model.onnx"


class Config:
    BASE_DIR = BASE_DIR

    # Primary Cloud AI Model Provider (Groq)
    GROQ_API_KEY = _cfg("GROQ_API_KEY")
    GROQ_BASE_URL = _cfg("GROQ_BASE_URL", "https://api.groq.com/openai/v1").rstrip("/")
    GOOGLE_API_KEY = _cfg("GOOGLE_API_KEY")
    GOOGLE_BASE_URL = _cfg("GOOGLE_BASE_URL", "https://generativelanguage.googleapis.com/v1beta/openai").rstrip("/")
    FREEMODEL_API_KEY = _cfg("FREEMODEL_API_KEY")
    FREEMODEL_BASE_URL = _cfg("FREEMODEL_BASE_URL", "https://freemodel.in/v1").rstrip("/")
    EXPLABS_API_KEY = _cfg("EXPLABS_API_KEY")
    EXPLABS_BASE_URL = _cfg("EXPLABS_BASE_URL").rstrip("/")
    COARENA_API_KEY = _cfg("COARENA_API_KEY")
    COARENA_BASE_URL = _cfg("COARENA_BASE_URL").rstrip("/")

    # Tavily Search
    TAVILY_API_KEY = _cfg("TAVILY_API_KEY")

    # Google Sheets (optional until explicitly configured)
    GOOGLE_SHEETS_CREDENTIALS_FILE = _cfg("GOOGLE_SHEETS_CREDENTIALS_FILE")
    GOOGLE_SHEET_ID = _cfg("GOOGLE_SHEET_ID")
    GOOGLE_SHEETS_TEST_ID = _cfg("GOOGLE_SHEETS_TEST_ID")

    # Deepgram STT & Cartesia TTS
    DEEPGRAM_API_KEY = _cfg("DEEPGRAM_API_KEY")
    CARTESIA_API_KEY = _cfg("CARTESIA_API_KEY")
    CARTESIA_VOICE_ID = _cfg("CARTESIA_VOICE_ID")

    # Optional PostgreSQL sync; no remote database is assumed.
    PG_HOST = _cfg("PG_HOST")
    PG_PORT = int(_cfg("PG_PORT", "5432") or "5432")
    PG_DATABASE = _cfg("PG_DATABASE")
    PG_USER = _cfg("PG_USER")
    PG_PASSWORD = _cfg("PG_PASSWORD")

    # Local-first AI defaults (cloud providers off by default, manual fallback)
    LOCAL_FIRST_MODE = _cfg("JARVIS_LOCAL_FIRST", "true").lower() in ("1", "true", "yes")
    ALLOW_CLOUD_FALLBACK = _cfg("JARVIS_ALLOW_CLOUD_FALLBACK", "false").lower() in ("1", "true", "yes")
    ENABLE_DEEPGRAM = _cfg("JARVIS_ENABLE_DEEPGRAM", "false").lower() in ("1", "true", "yes")
    ENABLE_CARTESIA = _cfg("JARVIS_ENABLE_CARTESIA", "false").lower() in ("1", "true", "yes")
    DEFAULT_LOCAL_LLM = _cfg("JARVIS_DEFAULT_LOCAL_LLM", "llama3.2:3b")
    DEFAULT_LOCAL_STT = _cfg("JARVIS_DEFAULT_LOCAL_STT", "base.en")
    DEFAULT_LOCAL_TTS = _cfg("JARVIS_DEFAULT_LOCAL_TTS", "piper")

    # Optional / legacy subsystems disabled by default (Phase 6)
    ENABLE_SPECULATIVE = _cfg("JARVIS_ENABLE_SPECULATIVE", "false").lower() in ("1", "true", "yes")
    ENABLE_PGVECTOR = _cfg("JARVIS_ENABLE_PGVECTOR", "false").lower() in ("1", "true", "yes")
    ENABLE_LLAMAINDEX = _cfg("JARVIS_ENABLE_LLAMAINDEX", "false").lower() in ("1", "true", "yes")
    ENABLE_MEDIAPIPE = _cfg("JARVIS_ENABLE_MEDIAPIPE", "false").lower() in ("1", "true", "yes")
    ENABLE_EXPLABS_COARENA = _cfg("JARVIS_ENABLE_EXPLABS_COARENA", "false").lower() in ("1", "true", "yes")

    # Optional local model services
    OLLAMA_BASE_URL = (_cfg("OLLAMA_BASE_URL") or "http://127.0.0.1:11434").rstrip("/")
    MOONSHINE_MODEL = _cfg("MOONSHINE_MODEL")
    OFFLINE_STT_MODEL = _cfg("OFFLINE_STT_MODEL")
    PIPER_MODEL_PATH = _discover_piper_model()

    # Local Cache / Buffers
    CACHE_DIR = BASE_DIR / "data" / "cache"
    OFFLINE_QUEUE_FILE = CACHE_DIR / "offline_sync_queue.jsonl"

Config.CACHE_DIR.mkdir(parents=True, exist_ok=True)
