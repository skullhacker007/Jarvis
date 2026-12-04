import ipaddress
import socket
from urllib.parse import urlparse


def _is_unsafe_ip(ip_obj) -> bool:
    return bool(
        ip_obj.is_loopback
        or ip_obj.is_private
        or ip_obj.is_link_local
        or ip_obj.is_multicast
        or ip_obj.is_reserved
        or ip_obj.is_unspecified
    )


def validate_public_http_url(url: str) -> tuple[bool, str]:
    """Validate that a URL uses http(s) and does not resolve to local/private networks."""
    raw = (url or "").strip()
    if not raw:
        return False, "Empty URL"
    parsed = urlparse(raw)
    if parsed.scheme.lower() not in ("http", "https"):
        return False, "Unsupported URL scheme"
    host = (parsed.hostname or "").strip().lower()
    if not host:
        return False, "Missing hostname"
    if host in ("localhost", "localhost.localdomain") or host.endswith((".local", ".internal")):
        return False, "Local/internal hostnames are blocked"
    try:
        ip_obj = ipaddress.ip_address(host)
        if _is_unsafe_ip(ip_obj):
            return False, "Private or loopback IP addresses are blocked"
        return True, ""
    except ValueError:
        pass

    try:
        infos = socket.getaddrinfo(host, None)
    except socket.gaierror:
        return False, "Hostname resolution failed"

    for info in infos:
        addr = info[4][0].split("%", 1)[0]
        try:
            ip_obj = ipaddress.ip_address(addr)
            if _is_unsafe_ip(ip_obj):
                return False, "Hostname resolves to a private or loopback IP"
        except ValueError:
            continue
    return True, ""
