import ipaddress
import socket
from urllib.parse import urlparse

_CGNAT_NET = ipaddress.ip_network("100.64.0.0/10")


def _is_unsafe_ip(ip_obj) -> bool:
    if isinstance(ip_obj, ipaddress.IPv6Address) and ip_obj.ipv4_mapped is not None:
        ip_obj = ip_obj.ipv4_mapped
    if isinstance(ip_obj, ipaddress.IPv4Address) and ip_obj in _CGNAT_NET:
        return True
    return bool(
        ip_obj.is_loopback
        or ip_obj.is_private
        or ip_obj.is_link_local
        or ip_obj.is_multicast
        or ip_obj.is_reserved
        or ip_obj.is_unspecified
    )


def resolve_and_pin_public_url(url: str) -> tuple[bool, str, list[str]]:
    """Validate URL and return resolved public IPs to guard against SSRF and DNS rebinding."""
    raw = (url or "").strip()
    if not raw:
        return False, "Empty URL", []
    parsed = urlparse(raw)
    if parsed.scheme.lower() not in ("http", "https"):
        return False, "Unsupported URL scheme", []
    if parsed.username or parsed.password:
        return False, "URL credentials are not allowed", []
    host = (parsed.hostname or "").strip().lower()
    if not host:
        return False, "Missing hostname", []
    if host in ("localhost", "localhost.localdomain") or host.endswith((".local", ".internal")):
        return False, "Local/internal hostnames are blocked", []
    try:
        ip_obj = ipaddress.ip_address(host)
        if _is_unsafe_ip(ip_obj):
            return False, "Private or loopback IP addresses are blocked", []
        return True, "", [str(ip_obj)]
    except ValueError:
        pass

    try:
        infos = socket.getaddrinfo(host, None)
    except socket.gaierror:
        return False, "Hostname resolution failed", []

    pinned: list[str] = []
    for info in infos:
        addr = info[4][0].split("%", 1)[0]
        try:
            ip_obj = ipaddress.ip_address(addr)
            if _is_unsafe_ip(ip_obj):
                return False, "Hostname resolves to a private or loopback IP", []
            if addr not in pinned:
                pinned.append(addr)
        except ValueError:
            continue
    if not pinned:
        return False, "No valid public IP addresses resolved", []
    return True, "", pinned


def validate_public_http_url(url: str) -> tuple[bool, str]:
    """Validate that a URL uses http(s) and does not resolve to local/private networks."""
    ok, reason, _ = resolve_and_pin_public_url(url)
    return ok, reason
