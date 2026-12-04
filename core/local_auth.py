import hmac
import os
import secrets
from pathlib import Path
from typing import Iterable

ALLOWED_ORIGINS = frozenset({
    "http://tauri.localhost",
    "https://tauri.localhost",
    "tauri://localhost",
    "http://localhost:1420",
    "http://127.0.0.1:1420",
    "http://localhost:5173",
    "http://127.0.0.1:5173",
})

_TOKEN_FILE = Path(__file__).resolve().parent.parent / "data" / "cache" / ".local_token"
_CACHED_TOKEN: str | None = None


def get_local_auth_token() -> str:
    """Return the per-session/per-user local IPC auth token."""
    global _CACHED_TOKEN
    env_tok = os.environ.get("JARVIS_LOCAL_TOKEN", "").strip()
    if env_tok:
        _CACHED_TOKEN = env_tok
        return env_tok
    if _CACHED_TOKEN:
        return _CACHED_TOKEN
    try:
        if _TOKEN_FILE.exists():
            file_tok = _TOKEN_FILE.read_text(encoding="utf-8").strip()
            if len(file_tok) >= 32:
                _CACHED_TOKEN = file_tok
                os.environ["JARVIS_LOCAL_TOKEN"] = file_tok
                return file_tok
    except OSError:
        pass
    token = secrets.token_hex(32)
    try:
        _TOKEN_FILE.parent.mkdir(parents=True, exist_ok=True)
        _TOKEN_FILE.write_text(token, encoding="utf-8")
    except OSError:
        pass
    _CACHED_TOKEN = token
    os.environ["JARVIS_LOCAL_TOKEN"] = token
    return token


def is_allowed_origin(origin: str | None) -> bool:
    if not origin:
        return False
    return origin.rstrip("/") in ALLOWED_ORIGINS


def extract_token_from_headers_and_query(headers, query_token: str | None = None) -> str:
    auth_header = ""
    if headers is not None:
        auth_header = headers.get("Authorization") or headers.get("authorization") or ""
        if auth_header.lower().startswith("bearer "):
            return auth_header[7:].strip()
        x_tok = headers.get("X-Jarvis-Token") or headers.get("x-jarvis-token") or ""
        if x_tok.strip():
            return x_tok.strip()
    if query_token:
        return str(query_token).strip()
    return ""


def verify_token(provided: str | None) -> bool:
    expected = get_local_auth_token()
    if not provided or not expected:
        return False
    return hmac.compare_digest(provided.encode("utf-8"), expected.encode("utf-8"))


def build_aiohttp_security_middleware(public_paths: Iterable[str] = ("/health",)):
    from aiohttp import web

    public_set = frozenset(public_paths)

    @web.middleware
    async def security_middleware(request: web.Request, handler):
        origin = request.headers.get("Origin")
        if request.method == "OPTIONS":
            if origin and not is_allowed_origin(origin):
                return web.json_response({"ok": False, "error": "Origin not allowed"}, status=403)
            resp = web.Response(status=204)
        else:
            if request.path not in public_set:
                is_ws = request.headers.get("Upgrade", "").lower() == "websocket"
                provided = extract_token_from_headers_and_query(
                    request.headers,
                    request.query.get("token") if is_ws else None,
                )
                if not verify_token(provided):
                    resp = web.json_response({"ok": False, "error": "Unauthorized"}, status=401)
                    if origin and is_allowed_origin(origin):
                        resp.headers["Access-Control-Allow-Origin"] = origin
                        resp.headers["Vary"] = "Origin"
                    return resp
            resp = await handler(request)

        if origin and is_allowed_origin(origin):
            resp.headers["Access-Control-Allow-Origin"] = origin
            resp.headers["Vary"] = "Origin"
            resp.headers["Access-Control-Allow-Methods"] = "GET, POST, OPTIONS"
            resp.headers["Access-Control-Allow-Headers"] = "Content-Type, Authorization, X-Jarvis-Token"
        return resp

    return security_middleware
