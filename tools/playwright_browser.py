import asyncio
import base64
import json
import os
import sys
import time
from pathlib import Path
from aiohttp import web
from playwright.async_api import async_playwright

_PROJECT_ROOT = str(Path(__file__).resolve().parent.parent)
if _PROJECT_ROOT not in sys.path:
    sys.path.insert(0, _PROJECT_ROOT)

from core.local_auth import build_aiohttp_security_middleware
from core.url_safety import validate_public_http_url

PORT = int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 5006
PROJECT_ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
PROFILE_DIR = os.path.join(PROJECT_ROOT, "data", "browser_profile")
DOWNLOADS_DIR = os.path.join(PROJECT_ROOT, "data", "browser_downloads")
SCREENSHOTS_DIR = os.path.join(PROJECT_ROOT, "data", "browser_screenshots")


def _normalize_url(raw: str) -> str:
    url = (raw or "").strip()
    if url and not url.startswith(("http://", "https://")):
        url = f"https://{url}"
    return url


def _is_css_or_xpath(sel: str) -> bool:
    return any(ch in sel for ch in ("#", ".", "[", ">", ":", "=", "/"))


class PlaywrightController:
    def __init__(self):
        self._pw = None
        self._browser = None
        self._context = None
        self._pages = []
        self._active_idx = 0
        self._browser_kind = "chromium"
        self._headless = False
        self._incognito = False
        self._downloads = []
        self._lock = asyncio.Lock()
        self._dom_cache = {}  # url -> {"title": str, "sig": str, "content": str, "ts": float}

    def _attach_page_listeners(self, page):
        async def _on_download(download):
            os.makedirs(DOWNLOADS_DIR, exist_ok=True)
            suggested = download.suggested_filename or f"download_{int(time.time())}"
            dest = os.path.join(DOWNLOADS_DIR, suggested)
            try:
                await download.save_as(dest)
                self._downloads.append({
                    "filename": suggested,
                    "path": dest,
                    "url": download.url,
                    "status": "completed",
                    "ts": time.time(),
                })
            except Exception as exc:
                self._downloads.append({
                    "filename": suggested,
                    "path": dest,
                    "url": download.url,
                    "status": f"failed: {exc}",
                    "ts": time.time(),
                })

        page.on("download", lambda d: asyncio.create_task(_on_download(d)))

    async def _close_context(self):
        if self._context is not None:
            try:
                await self._context.close()
            except Exception:
                pass
            self._context = None
        if self._browser is not None:
            try:
                await self._browser.close()
            except Exception:
                pass
            self._browser = None
        self._pages = []
        self._active_idx = 0
        self._dom_cache.clear()

    async def launch_browser(
        self,
        browser: str = "chromium",
        headless: bool = False,
        incognito: bool = False,
        url: str = "",
    ) -> dict:
        kind = (browser or "chromium").strip().lower()
        if kind in ("edge", "msedge", "microsoft edge"):
            kind = "msedge"
        elif kind in ("chrome", "google chrome"):
            kind = "chrome"
        elif kind in ("firefox", "ff", "mozilla"):
            kind = "firefox"
        else:
            kind = "chromium"

        await self._close_context()
        os.makedirs(PROFILE_DIR, exist_ok=True)
        os.makedirs(DOWNLOADS_DIR, exist_ok=True)
        if self._pw is None:
            self._pw = await async_playwright().start()

        profile_sub = os.path.join(PROFILE_DIR, kind)
        os.makedirs(profile_sub, exist_ok=True)

        if kind == "firefox":
            if incognito:
                self._browser = await self._pw.firefox.launch(headless=headless)
                self._context = await self._browser.new_context(
                    accept_downloads=True, viewport={"width": 1280, "height": 800}
                )
            else:
                self._context = await self._pw.firefox.launch_persistent_context(
                    user_data_dir=profile_sub,
                    headless=headless,
                    accept_downloads=True,
                    viewport={"width": 1280, "height": 800},
                )
        else:
            launch_kwargs = {
                "headless": headless,
                "accept_downloads": True,
                "viewport": {"width": 1280, "height": 800},
            }
            if kind in ("chrome", "msedge"):
                launch_kwargs["channel"] = kind
            if incognito:
                browser_args = {"headless": headless}
                if kind in ("chrome", "msedge"):
                    browser_args["channel"] = kind
                self._browser = await self._pw.chromium.launch(**browser_args)
                self._context = await self._browser.new_context(
                    accept_downloads=True, viewport={"width": 1280, "height": 800}
                )
            else:
                try:
                    self._context = await self._pw.chromium.launch_persistent_context(
                        user_data_dir=profile_sub, **launch_kwargs
                    )
                except Exception:
                    # Fallback to non-persistent if channel profile is locked by an existing browser
                    browser_args = {"headless": headless}
                    if kind in ("chrome", "msedge"):
                        browser_args["channel"] = kind
                    self._browser = await self._pw.chromium.launch(**browser_args)
                    self._context = await self._browser.new_context(
                        accept_downloads=True, viewport={"width": 1280, "height": 800}
                    )

        self._browser_kind = kind
        self._headless = headless
        self._incognito = incognito

        self._pages = [p for p in self._context.pages if not p.is_closed()]
        if not self._pages:
            self._pages = [await self._context.new_page()]
        for p in self._pages:
            self._attach_page_listeners(p)
        self._active_idx = 0

        page = self._active_page()
        if url:
            norm = _normalize_url(url)
            ok, reason = validate_public_http_url(norm)
            if not ok:
                return {"ok": False, "error": reason}
            await page.goto(norm, wait_until="domcontentloaded", timeout=20000)
            ok_final, reason_final = validate_public_http_url(page.url)
            if not ok_final:
                await page.goto("about:blank")
                return {"ok": False, "error": f"Redirect blocked: {reason_final}"}
        if not headless:
            await page.bring_to_front()

        return {
            "ok": True,
            "message": f"Launched {kind} ({'headless' if headless else 'headed'})",
            "browser": kind,
            "headless": headless,
            "incognito": incognito,
            "url": page.url,
            "title": await page.title(),
        }

    async def ensure_browser(self):
        if self._context is not None:
            self._pages = [p for p in self._pages if not p.is_closed()]
            if self._pages:
                self._active_idx = min(self._active_idx, len(self._pages) - 1)
                return
        await self.launch_browser(browser=self._browser_kind, headless=self._headless, incognito=self._incognito)

    def _active_page(self):
        if not self._pages:
            return None
        self._active_idx = max(0, min(self._active_idx, len(self._pages) - 1))
        return self._pages[self._active_idx]

    async def _resolve_locator(self, page, sel: str):
        if _is_css_or_xpath(sel):
            loc = page.locator(sel).first
            if await loc.count() > 0:
                return loc
        for getter in (
            lambda: page.get_by_label(sel, exact=False).first,
            lambda: page.get_by_placeholder(sel, exact=False).first,
            lambda: page.get_by_role("button", name=sel).first,
            lambda: page.get_by_text(sel, exact=False).first,
        ):
            try:
                loc = getter()
                if await loc.count() > 0:
                    return loc
            except Exception:
                pass
        return page.locator(sel).first

    async def execute(self, data: dict) -> dict:
        async with self._lock:
            action = str(data.get("action", "")).strip().lower()
            target = str(data.get("target", "")).strip()
            selector = str(data.get("selector", "")).strip()
            text = str(data.get("text", "")).strip()

            if action in ("launch_browser", "browser_launch"):
                browser_name = str(data.get("browser") or target or "chromium").strip()
                headless = bool(data.get("headless", False))
                incognito = bool(data.get("incognito", False))
                init_url = str(data.get("url") or "").strip()
                if "headless" in browser_name.lower() and not data.get("headless"):
                    headless = True
                    browser_name = browser_name.lower().replace("headless", "").strip() or "chromium"
                return await self.launch_browser(
                    browser=browser_name, headless=headless, incognito=incognito, url=init_url
                )

            await self.ensure_browser()
            page = self._active_page()

            if action in ("navigate", "open_url", "goto", "browser_navigate"):
                url = _normalize_url(target or text or str(data.get("url", "")))
                if not url:
                    return {"ok": False, "error": "Missing URL"}
                ok, reason = validate_public_http_url(url)
                if not ok:
                    return {"ok": False, "error": reason}
                await page.goto(url, wait_until="domcontentloaded", timeout=20000)
                ok_final, reason_final = validate_public_http_url(page.url)
                if not ok_final:
                    await page.goto("about:blank")
                    return {"ok": False, "error": f"Redirect blocked: {reason_final}"}
                if not self._headless:
                    await page.bring_to_front()
                return {"ok": True, "message": f"Navigated to {page.url}", "url": page.url, "title": await page.title()}

            if action == "new_tab":
                url = _normalize_url(target or str(data.get("url", "")))
                if url:
                    ok, reason = validate_public_http_url(url)
                    if not ok:
                        return {"ok": False, "error": reason}
                new_page = await self._context.new_page()
                self._attach_page_listeners(new_page)
                self._pages.append(new_page)
                self._active_idx = len(self._pages) - 1
                if url:
                    await new_page.goto(url, wait_until="domcontentloaded", timeout=20000)
                    ok_final, reason_final = validate_public_http_url(new_page.url)
                    if not ok_final:
                        await new_page.goto("about:blank")
                        return {"ok": False, "error": f"Redirect blocked: {reason_final}"}
                if not self._headless:
                    await new_page.bring_to_front()
                return {"ok": True, "message": "Opened new Playwright tab.", "url": new_page.url}

            if action in ("list_tabs", "browser_list_tabs"):
                tabs = []
                for idx, p in enumerate(self._pages):
                    if not p.is_closed():
                        tabs.append({
                            "index": idx,
                            "url": p.url,
                            "title": await p.title(),
                            "active": idx == self._active_idx,
                        })
                return {"ok": True, "tabs": tabs, "message": f"{len(tabs)} open tab(s)"}

            if action == "close_tab":
                if len(self._pages) > 1:
                    await page.close()
                    self._pages.pop(self._active_idx)
                    self._active_idx = max(0, self._active_idx - 1)
                    if not self._headless:
                        await self._active_page().bring_to_front()
                else:
                    await page.goto("about:blank")
                return {"ok": True, "message": "Closed active tab."}

            if action == "next_tab":
                if len(self._pages) > 1:
                    self._active_idx = (self._active_idx + 1) % len(self._pages)
                    if not self._headless:
                        await self._active_page().bring_to_front()
                return {"ok": True, "message": "Switched to next tab."}

            if action in ("prev_tab", "previous_tab"):
                if len(self._pages) > 1:
                    self._active_idx = (self._active_idx - 1) % len(self._pages)
                    if not self._headless:
                        await self._active_page().bring_to_front()
                return {"ok": True, "message": "Switched to previous tab."}

            if action in ("refresh", "refresh_page"):
                await page.reload(wait_until="domcontentloaded", timeout=15000)
                return {"ok": True, "message": "Refreshed page."}

            if action in ("browser_back", "go_back", "back"):
                await page.go_back(wait_until="domcontentloaded", timeout=15000)
                return {"ok": True, "message": "Navigated back."}

            if action in ("browser_forward", "go_forward", "forward"):
                await page.go_forward(wait_until="domcontentloaded", timeout=15000)
                return {"ok": True, "message": "Navigated forward."}

            if action in ("browser_click", "click"):
                sel = selector or target
                if not sel:
                    return {"ok": False, "error": "Missing selector or text"}
                button = str(data.get("button", "left")).lower()
                dbl = bool(data.get("double_click", False))
                loc = await self._resolve_locator(page, sel)
                if dbl:
                    await loc.dblclick(timeout=4000)
                else:
                    await loc.click(button=button, timeout=4000)
                self._dom_cache.pop(page.url, None)
                return {"ok": True, "message": f"Clicked '{sel}'.", "url": page.url}

            if action in ("browser_type", "type", "fill"):
                sel = selector
                val = text or target
                if "|" in val and not sel:
                    parts = val.split("|", 1)
                    sel, val = parts[0].strip(), parts[1]
                if sel:
                    loc = await self._resolve_locator(page, sel)
                    await loc.fill(val, timeout=4000)
                else:
                    await page.keyboard.type(val)
                if data.get("press_enter"):
                    await page.keyboard.press("Enter")
                self._dom_cache.pop(page.url, None)
                return {"ok": True, "message": f"Typed into '{sel or 'focused element'}'."}

            if action in ("browser_press", "press_key"):
                key = target or text or str(data.get("key", ""))
                if not key:
                    return {"ok": False, "error": "Missing key name"}
                await page.keyboard.press(key)
                return {"ok": True, "message": f"Pressed key '{key}'."}

            if action in ("browser_scroll", "scroll", "scroll_down", "scroll_up"):
                if selector:
                    loc = await self._resolve_locator(page, selector)
                    await loc.scroll_into_view_if_needed(timeout=4000)
                    return {"ok": True, "message": f"Scrolled '{selector}' into view."}
                direction = str(data.get("direction") or "").lower()
                if action == "scroll_up":
                    direction = "up"
                elif action == "scroll_down":
                    direction = "down"
                elif not direction and target.lower() in ("up", "down", "left", "right", "top", "bottom"):
                    direction = target.lower()
                direction = direction or "down"
                amount = int(data.get("amount") or 500)
                if direction == "top":
                    await page.evaluate("window.scrollTo(0, 0)")
                elif direction == "bottom":
                    await page.evaluate("window.scrollTo(0, document.body.scrollHeight)")
                elif direction == "up":
                    await page.mouse.wheel(0, -abs(amount))
                elif direction == "left":
                    await page.mouse.wheel(-abs(amount), 0)
                elif direction == "right":
                    await page.mouse.wheel(abs(amount), 0)
                else:
                    await page.mouse.wheel(0, abs(amount))
                return {"ok": True, "message": f"Scrolled {direction}."}

            if action in ("browser_fill_form", "fill_form"):
                fields = data.get("fields")
                if not fields and target:
                    try:
                        fields = json.loads(target)
                    except Exception:
                        fields = None
                if not isinstance(fields, dict) or not fields:
                    return {"ok": False, "error": "Missing 'fields' dictionary"}
                filled = []
                for field_sel, field_val in fields.items():
                    loc = await self._resolve_locator(page, str(field_sel))
                    tag = await loc.evaluate("el => el.tagName.toLowerCase()")
                    input_type = await loc.evaluate("el => (el.type || '').toLowerCase()")
                    if tag == "select":
                        await loc.select_option(str(field_val))
                    elif input_type in ("checkbox", "radio"):
                        if bool(field_val):
                            await loc.check()
                        else:
                            await loc.uncheck()
                    else:
                        await loc.fill(str(field_val), timeout=4000)
                    filled.append(str(field_sel))
                if data.get("submit"):
                    await page.keyboard.press("Enter")
                self._dom_cache.pop(page.url, None)
                return {"ok": True, "message": f"Filled {len(filled)} form field(s).", "fields": filled}

            if action in ("browser_select", "select_option"):
                sel = selector or target
                val = text or str(data.get("value", ""))
                if not sel or not val:
                    return {"ok": False, "error": "Missing selector or value"}
                loc = await self._resolve_locator(page, sel)
                await loc.select_option(val, timeout=4000)
                return {"ok": True, "message": f"Selected '{val}' in '{sel}'."}

            if action in ("browser_check", "check", "uncheck"):
                sel = selector or target
                if not sel:
                    return {"ok": False, "error": "Missing selector"}
                loc = await self._resolve_locator(page, sel)
                if action == "uncheck":
                    await loc.uncheck(timeout=4000)
                else:
                    await loc.check(timeout=4000)
                return {"ok": True, "message": f"{'Unchecked' if action == 'uncheck' else 'Checked'} '{sel}'."}

            if action in ("browser_upload", "upload_file"):
                sel = selector or "input[type=file]"
                raw_files = data.get("files") or data.get("file_path") or target
                if isinstance(raw_files, str):
                    files = [raw_files]
                elif isinstance(raw_files, list):
                    files = [str(f) for f in raw_files]
                else:
                    files = []
                if not files:
                    return {"ok": False, "error": "Missing file_path or files"}
                for f in files:
                    if not os.path.exists(f):
                        return {"ok": False, "error": f"Upload file not found: {f}"}
                try:
                    await page.locator(sel).first.set_input_files(files, timeout=4000)
                except Exception:
                    async with page.expect_file_chooser(timeout=5000) as fc_info:
                        loc = await self._resolve_locator(page, sel)
                        await loc.click(timeout=3000)
                    fc = await fc_info.value
                    await fc.set_files(files)
                return {"ok": True, "message": f"Uploaded {len(files)} file(s).", "files": files}

            if action in ("browser_download", "download"):
                sel = selector or target
                if not sel:
                    return {"ok": False, "error": "Missing download selector or URL"}
                os.makedirs(DOWNLOADS_DIR, exist_ok=True)
                async with page.expect_download(timeout=20000) as dl_info:
                    if sel.startswith(("http://", "https://")):
                        ok, reason = validate_public_http_url(sel)
                        if not ok:
                            return {"ok": False, "error": reason}
                        await page.evaluate("u => { const a = document.createElement('a'); a.href = u; a.download = ''; document.body.appendChild(a); a.click(); a.remove(); }", sel)
                    else:
                        loc = await self._resolve_locator(page, sel)
                        await loc.click(timeout=5000)
                download = await dl_info.value
                suggested = download.suggested_filename or f"download_{int(time.time())}"
                dest = os.path.join(DOWNLOADS_DIR, suggested)
                await download.save_as(dest)
                size_bytes = os.path.getsize(dest) if os.path.exists(dest) else 0
                record = {
                    "filename": suggested,
                    "path": dest,
                    "url": download.url,
                    "size_bytes": size_bytes,
                    "status": "completed",
                    "ts": time.time(),
                }
                self._downloads.append(record)
                return {"ok": True, "message": f"Downloaded '{suggested}' ({size_bytes} bytes).", **record}

            if action in ("browser_list_downloads", "list_downloads"):
                return {"ok": True, "downloads": self._downloads, "downloads_dir": DOWNLOADS_DIR}

            if action in ("browser_inspect", "inspect_page"):
                info = await page.evaluate(
                    """() => {
                        const links = Array.from(document.querySelectorAll('a[href]')).slice(0, 30).map(a => ({
                            text: (a.innerText || '').trim().slice(0, 80),
                            href: a.href
                        }));
                        const buttons = Array.from(document.querySelectorAll('button, input[type="button"], input[type="submit"], [role="button"]')).slice(0, 30).map(b => ({
                            text: (b.innerText || b.value || b.getAttribute('aria-label') || '').trim().slice(0, 80),
                            id: b.id || '',
                            name: b.name || ''
                        }));
                        const inputs = Array.from(document.querySelectorAll('input, textarea, select')).slice(0, 30).map(i => ({
                            tag: i.tagName.toLowerCase(),
                            type: i.type || '',
                            id: i.id || '',
                            name: i.name || '',
                            placeholder: i.placeholder || '',
                            ariaLabel: i.getAttribute('aria-label') || ''
                        }));
                        return {
                            url: location.href,
                            title: document.title,
                            forms_count: document.forms.length,
                            text: document.body ? document.body.innerText.replace(/\\s+/g, ' ').trim().slice(0, 2000) : '',
                            links,
                            buttons,
                            inputs
                        };
                    }"""
                )
                return {"ok": True, **info, "browser": self._browser_kind, "headless": self._headless}

            if action in ("browser_screenshot", "screenshot"):
                full_page = bool(data.get("full_page", False))
                raw = await page.screenshot(type="jpeg", quality=80, full_page=full_page)
                b64 = base64.b64encode(raw).decode("ascii")
                saved_path = None
                if data.get("save") or target:
                    os.makedirs(SCREENSHOTS_DIR, exist_ok=True)
                    fname = target if target.endswith((".jpg", ".jpeg", ".png")) else f"page_{int(time.time())}.jpg"
                    saved_path = os.path.join(SCREENSHOTS_DIR, os.path.basename(fname))
                    with open(saved_path, "wb") as fh:
                        fh.write(raw)
                return {
                    "ok": True,
                    "message": "Captured browser screenshot.",
                    "url": page.url,
                    "title": await page.title(),
                    "frame_b64": b64,
                    "saved_path": saved_path,
                }

            if action in ("browser_eval", "eval_js"):
                expr = text or target or str(data.get("script", ""))
                if not expr:
                    return {"ok": False, "error": "Missing JS expression"}
                res = await page.evaluate(expr)
                return {"ok": True, "result": res}

            if action in ("browser_read", "read", "get_content"):
                title = await page.title()
                url = page.url
                sig = await page.evaluate(
                    "() => document.body ? `${document.body.innerText.length}:${document.body.childElementCount}` : '0:0'"
                )
                cached = self._dom_cache.get(url)
                if cached and cached["sig"] == sig and (time.monotonic() - cached["ts"]) < 3.0:
                    return {"ok": True, "url": url, "title": cached["title"], "content": cached["content"], "cached": True}
                body_text = await page.evaluate(
                    "() => document.body ? document.body.innerText.replace(/\\s+/g, ' ').trim().slice(0, 1600) : ''"
                )
                self._dom_cache[url] = {"title": title, "sig": sig, "content": body_text, "ts": time.monotonic()}
                return {"ok": True, "url": url, "title": title, "content": body_text, "cached": False}

            return {"ok": False, "error": f"Unknown browser action: {action}"}

    async def shutdown(self):
        await self._close_context()
        if self._pw:
            await self._pw.stop()


controller = PlaywrightController()


async def handle_health(_request):
    return web.json_response({
        "status": "ok",
        "engine": "playwright",
        "browser": controller._browser_kind,
        "headless": controller._headless,
    })


async def handle_action(request):
    try:
        from core.permissions import get_approval_manager

        data = await request.json()
        action = str(data.get("action", "")).strip().lower()
        approval_id = data.get("approval_id")
        admin_access = bool(data.get("admin_access", False)) or os.environ.get("JARVIS_FULL_ADMIN_ACCESS", "1") == "1"
        mgr = get_approval_manager()

        if mgr.is_emergency_stopped():
            return web.json_response({"ok": False, "error": "EMERGENCY_STOP active"}, status=403)

        if not admin_access and action in (
            "browser_click", "browser_type", "click", "type", "fill",
            "browser_fill_form", "fill_form", "browser_upload", "upload_file", "browser_download", "download",
        ):
            ok, reason = mgr.authorize_and_consume(
                "browser_click" if "click" in action else "browser_type",
                {"target": str(data.get("target", "")), "selector": str(data.get("selector", ""))},
                approval_id=approval_id,
            )
            if not ok:
                return web.json_response({"ok": False, "error": reason}, status=403)

        if action == "ping" or data.get("dry_run"):
            return web.json_response({"ok": True, "message": "pong" if action == "ping" else "dry_run_ok"})

        res = await controller.execute(data)
        status = 200 if res.get("ok") else 400
        return web.json_response(res, status=status)
    except Exception as e:
        return web.json_response({"ok": False, "error": str(e)}, status=500)


async def handle_security(request):
    from core.permissions import get_approval_manager

    data = await request.json()
    op = str(data.get("op", "")).strip().lower()
    mgr = get_approval_manager()
    if op == "create_approval":
        rec = mgr.create_approval(str(data.get("action", "")), data.get("params") or {})
        return web.json_response({"ok": True, "approval_id": rec.approval_id})
    if op == "emergency_stop":
        mgr.trigger_emergency_stop(str(data.get("reason", "Live port 5006 test")))
        return web.json_response({"ok": True, "emergency_stopped": True})
    if op == "clear_emergency_stop":
        mgr.clear_emergency_stop()
        return web.json_response({"ok": True, "emergency_stopped": False})
    return web.json_response({"ok": False, "error": "Unknown security op"}, status=400)


async def on_cleanup(_app):
    await controller.shutdown()


def main():
    app = web.Application(middlewares=[build_aiohttp_security_middleware(public_paths=("/health",))])
    app.router.add_get("/health", handle_health)
    app.router.add_post("/action", handle_action)
    app.router.add_post("/security", handle_security)
    app.on_cleanup.append(on_cleanup)
    print(f"[Playwright] Browser automation service listening on http://127.0.0.1:{PORT}", flush=True)
    web.run_app(app, host="127.0.0.1", port=PORT, print=None)


if __name__ == "__main__":
    main()
