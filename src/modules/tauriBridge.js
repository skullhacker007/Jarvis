let _cachedLocalToken = "";
let _pendingTokenPromise = null;

export function getTauriInvoke() {
  if (typeof window === "undefined") return null;
  if (window.__TAURI__?.core?.invoke) return window.__TAURI__.core.invoke;
  if (window.__TAURI_INTERNALS__?.invoke) return window.__TAURI_INTERNALS__.invoke;
  return null;
}

export function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export async function getLocalAuthToken() {
  if (_cachedLocalToken) return _cachedLocalToken;
  if (_pendingTokenPromise) return _pendingTokenPromise;

  const invokeFn = getTauriInvoke();
  if (!invokeFn) return "";

  _pendingTokenPromise = (async () => {
    try {
      const tok = await invokeFn("get_local_auth_token_cmd");
      if (typeof tok === "string" && tok.trim()) {
        _cachedLocalToken = tok.trim();
      }
    } catch {
      // Non-Tauri or test environment
    } finally {
      _pendingTokenPromise = null;
    }
    return _cachedLocalToken;
  })();

  return _pendingTokenPromise;
}

export async function authFetch(url, options = {}) {
  const token = await getLocalAuthToken();
  const headers = new Headers(options.headers || {});
  if (token && !headers.has("Authorization")) {
    headers.set("Authorization", `Bearer ${token}`);
  }
  return fetch(url, { ...options, headers });
}

export async function withWsAuth(wsUrl) {
  const token = await getLocalAuthToken();
  if (!token) return wsUrl;
  const sep = wsUrl.includes("?") ? "&" : "?";
  return `${wsUrl}${sep}token=${encodeURIComponent(token)}`;
}
