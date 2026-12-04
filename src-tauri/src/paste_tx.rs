//! Windows receipt-sequenced delayed-render clipboard paste.
//!
//! Snapshots the user's current clipboard (all formats including bitmaps),
//! publishes the text as a delayed-render `CF_UNICODETEXT` promise owned by a
//! hidden message-only window (`HWND_MESSAGE`), injects `Ctrl+V`, waits for the
//! target application's `WM_RENDERFORMAT` read receipt + a short quiet period,
//! and then restores the original clipboard (guarded by
//! `GetClipboardSequenceNumber` so newer user copies are never overwritten).

use std::sync::{
    mpsc::{self, Sender},
    Arc, Mutex, Once,
};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows::core::{w, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{
    GlobalFree, SetLastError, ERROR_SUCCESS, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT,
    WPARAM,
};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
#[cfg(windows)]
use windows::Win32::System::Ole::{
    CF_BITMAP, CF_DSPBITMAP, CF_DSPENHMETAFILE, CF_DSPMETAFILEPICT, CF_DSPTEXT, CF_ENHMETAFILE,
    CF_OWNERDISPLAY, CF_PALETTE, CF_UNICODETEXT,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CopyImage, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, KillTimer, PostQuitMessage, RegisterClassW, SetTimer, SetWindowLongPtrW,
    GDI_IMAGE_TYPE, GWLP_USERDATA, HWND_MESSAGE, IMAGE_FLAGS, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WM_TIMER, WNDCLASSW,
};

const QUIET_PERIOD: Duration = Duration::from_millis(200);
const RESTORE_TIMEOUT: Duration = Duration::from_secs(8);
const FAILED_INJECTION_TIMEOUT: Duration = Duration::from_millis(500);
const TIMER_ID: usize = 1;
const TIMER_INTERVAL_MS: u32 = 25;
const MAX_FORMAT_BYTES: usize = 64 * 1024 * 1024;

#[cfg(windows)]
const CLASS_NAME: PCWSTR = w!("JarvisPasteTxWindow");
#[cfg(windows)]
const IMAGE_BITMAP_TYPE: GDI_IMAGE_TYPE = GDI_IMAGE_TYPE(0);
#[cfg(windows)]
const LR_CREATEDIBSECTION_FLAG: IMAGE_FLAGS = IMAGE_FLAGS(0x2000);

#[derive(Debug)]
struct TxState {
    published_at: Instant,
    injected_at: Option<Instant>,
    injection_failed: bool,
    receipts: Vec<Instant>,
    ownership_lost: bool,
    cancelled: bool,
}

impl TxState {
    fn new() -> Self {
        Self {
            published_at: Instant::now(),
            injected_at: None,
            injection_failed: false,
            receipts: Vec::new(),
            ownership_lost: false,
            cancelled: false,
        }
    }

    fn record_receipt(&mut self, at: Instant) {
        self.receipts.push(at);
    }

    fn last_receipt_after_injection(&self) -> Option<Instant> {
        let injected = self.injected_at?;
        self.receipts.iter().copied().rev().find(|t| *t >= injected)
    }

    #[cfg(test)]
    fn any_receipt_after_injection(&self) -> bool {
        self.last_receipt_after_injection().is_some()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum WaitDecision {
    KeepWaiting,
    Finish,
}

fn evaluate(state: &TxState, now: Instant) -> WaitDecision {
    if state.ownership_lost || state.cancelled {
        return WaitDecision::Finish;
    }
    if let Some(last) = state.last_receipt_after_injection() {
        if now.duration_since(last) >= QUIET_PERIOD {
            return WaitDecision::Finish;
        }
    }
    let deadline = if state.injection_failed {
        FAILED_INJECTION_TIMEOUT
    } else {
        RESTORE_TIMEOUT
    };
    if now.duration_since(state.published_at) >= deadline {
        return WaitDecision::Finish;
    }
    WaitDecision::KeepWaiting
}

#[cfg(windows)]
struct SavedFormat {
    format: u32,
    data: Vec<u8>,
}

#[cfg(windows)]
struct WinTxShared {
    state: Mutex<TxState>,
    text: String,
    snapshot: Mutex<Vec<SavedFormat>>,
    saved_bitmap: Mutex<Option<usize>>,
    sequence: Mutex<u32>,
}

#[cfg(windows)]
static PENDING: Mutex<Option<Arc<WinTxShared>>> = Mutex::new(None);

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
unsafe fn shared_ptr(hwnd: HWND) -> *const WinTxShared {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WinTxShared }
}

#[cfg(windows)]
unsafe fn render_text(shared: &WinTxShared) {
    unsafe {
        let wide_text = wide(&shared.text);
        let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, wide_text.len() * 2) else {
            return;
        };
        let ptr = GlobalLock(hg) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(hg);
            return;
        }
        std::ptr::copy_nonoverlapping(wide_text.as_ptr(), ptr, wide_text.len());
        let _ = GlobalUnlock(hg);
        if SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hg.0)).is_err() {
            let _ = GlobalFree(hg);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn paste_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let shared = shared_ptr(hwnd);
        match msg {
            WM_RENDERFORMAT => {
                if !shared.is_null() {
                    let shared = &*shared;
                    if let Ok(mut st) = shared.state.lock() {
                        st.record_receipt(Instant::now());
                    }
                    if wparam.0 as u32 == CF_UNICODETEXT.0 as u32 {
                        render_text(shared);
                    }
                }
                LRESULT(0)
            }
            WM_RENDERALLFORMATS => {
                if !shared.is_null() {
                    let shared = &*shared;
                    if OpenClipboard(hwnd).is_ok() {
                        if GetClipboardOwner()
                            .map(|owner| owner == hwnd)
                            .unwrap_or(false)
                        {
                            render_text(shared);
                        }
                        let _ = CloseClipboard();
                    }
                }
                LRESULT(0)
            }
            WM_DESTROYCLIPBOARD => {
                if !shared.is_null() {
                    if let Ok(mut st) = (&*shared).state.lock() {
                        st.ownership_lost = true;
                    }
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if !shared.is_null() {
                    on_timer(hwnd, &*shared);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(windows)]
fn ensure_window_class(hinstance: HINSTANCE) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(paste_wnd_proc),
            hInstance: hinstance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&wc);
        }
    });
}

#[cfg(windows)]
unsafe fn open_clipboard_with_retry(hwnd: HWND) -> Result<(), String> {
    unsafe {
        for _ in 0..6 {
            if OpenClipboard(hwnd).is_ok() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err("Could not open Windows clipboard".to_string())
    }
}

#[cfg(windows)]
unsafe fn restore_snapshot(shared: &WinTxShared) {
    unsafe {
        if open_clipboard_with_retry(HWND::default()).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(formats) = shared.snapshot.lock() {
            for saved in formats.iter() {
                if saved.data.is_empty() {
                    continue;
                }
                let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, saved.data.len()) else {
                    continue;
                };
                let ptr = GlobalLock(hg) as *mut u8;
                if ptr.is_null() {
                    let _ = GlobalFree(hg);
                    continue;
                }
                std::ptr::copy_nonoverlapping(saved.data.as_ptr(), ptr, saved.data.len());
                let _ = GlobalUnlock(hg);
                if SetClipboardData(saved.format, HANDLE(hg.0)).is_err() {
                    let _ = GlobalFree(hg);
                }
            }
        }
        if let Ok(mut bitmap) = shared.saved_bitmap.lock() {
            if let Some(raw) = bitmap.take() {
                let _ = SetClipboardData(CF_BITMAP.0 as u32, HANDLE(raw as *mut _));
            }
        }
        let _ = CloseClipboard();
    }
}

#[cfg(windows)]
fn flush_pending() {
    let previous = PENDING.lock().ok().and_then(|mut slot| slot.take());
    let Some(previous) = previous else {
        return;
    };
    if let Ok(mut st) = previous.state.lock() {
        st.cancelled = true;
    }
    let sequence = *previous.sequence.lock().unwrap();
    let still_ours = unsafe { GetClipboardSequenceNumber() } == sequence;
    if still_ours {
        unsafe { restore_snapshot(&previous) };
    }
}

#[cfg(windows)]
unsafe fn snapshot_clipboard(hwnd: HWND, shared: &WinTxShared) -> Result<(), String> {
    unsafe {
        open_clipboard_with_retry(hwnd)?;
        let mut formats = Vec::new();
        let mut format = 0u32;
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            if format == CF_BITMAP.0 as u32 {
                if let Ok(handle) = GetClipboardData(CF_BITMAP.0 as u32) {
                    if let Ok(copy) =
                        CopyImage(handle, IMAGE_BITMAP_TYPE, 0, 0, LR_CREATEDIBSECTION_FLAG)
                    {
                        if let Ok(mut slot) = shared.saved_bitmap.lock() {
                            *slot = Some(copy.0 as usize);
                        }
                    }
                }
                continue;
            }
            if format == CF_ENHMETAFILE.0 as u32
                || format == CF_DSPENHMETAFILE.0 as u32
                || format == CF_DSPBITMAP.0 as u32
                || format == CF_DSPMETAFILEPICT.0 as u32
                || format == CF_DSPTEXT.0 as u32
                || format == CF_OWNERDISPLAY.0 as u32
                || format == CF_PALETTE.0 as u32
            {
                continue;
            }
            if let Ok(handle) = GetClipboardData(format) {
                let hg = HGLOBAL(handle.0);
                let size = GlobalSize(hg);
                if size == 0 || size > MAX_FORMAT_BYTES {
                    continue;
                }
                let ptr = GlobalLock(hg) as *const u8;
                if ptr.is_null() {
                    continue;
                }
                let data = std::slice::from_raw_parts(ptr, size).to_vec();
                let _ = GlobalUnlock(hg);
                formats.push(SavedFormat { format, data });
            }
        }
        let _ = CloseClipboard();
        if let Ok(mut slot) = shared.snapshot.lock() {
            *slot = formats;
        }
        Ok(())
    }
}

#[cfg(windows)]
unsafe fn publish(hwnd: HWND) -> Result<u32, String> {
    unsafe {
        open_clipboard_with_retry(hwnd)?;
        let res = publish_formats();
        let closed = CloseClipboard();
        res?;
        closed.map_err(|e| format!("CloseClipboard failed: {e}"))?;
        Ok(GetClipboardSequenceNumber())
    }
}

#[cfg(windows)]
unsafe fn publish_formats() -> Result<(), String> {
    unsafe {
        EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;

        for (name, value) in [
            ("ExcludeClipboardContentFromMonitorProcessing", 1u32),
            ("CanIncludeInClipboardHistory", 0u32),
            ("CanUploadToCloudClipboard", 0u32),
        ] {
            let name_wide = wide(name);
            let format = RegisterClipboardFormatW(PCWSTR(name_wide.as_ptr()));
            if format == 0 {
                continue;
            }
            if let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<u32>()) {
                let ptr = GlobalLock(hg) as *mut u32;
                if !ptr.is_null() {
                    *ptr = value;
                    let _ = GlobalUnlock(hg);
                    if SetClipboardData(format, HANDLE(hg.0)).is_err() {
                        let _ = GlobalFree(hg);
                    }
                } else {
                    let _ = GlobalFree(hg);
                }
            }
        }

        SetLastError(ERROR_SUCCESS);
        if let Err(e) = SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE::default()) {
            if e.code().is_err() {
                return Err(format!("SetClipboardData failed: {e}"));
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn on_timer(_hwnd: HWND, shared: &WinTxShared) {
    let now = Instant::now();
    let finish = {
        let mut st = match shared.state.lock() {
            Ok(st) => st,
            Err(_) => return,
        };
        if st.cancelled {
            true
        } else {
            match evaluate(&st, now) {
                WaitDecision::KeepWaiting => false,
                WaitDecision::Finish => {
                    st.cancelled = true;
                    true
                }
            }
        }
    };
    if !finish {
        return;
    }

    let ownership_lost = shared
        .state
        .lock()
        .map(|st| st.ownership_lost)
        .unwrap_or(false);
    let sequence = *shared.sequence.lock().unwrap();
    let still_ours = !ownership_lost && unsafe { GetClipboardSequenceNumber() } == sequence;
    if still_ours {
        unsafe { restore_snapshot(shared) };
    }

    if let Ok(mut slot) = PENDING.lock() {
        let is_us = slot
            .as_ref()
            .map(|pending| Arc::as_ptr(pending) as *const WinTxShared == shared as *const _)
            .unwrap_or(false);
        if is_us {
            *slot = None;
        }
    }

    unsafe {
        PostQuitMessage(0);
    }
}

#[cfg(windows)]
unsafe fn destroy_window_and_shared(hwnd: HWND) {
    unsafe {
        let ptr = shared_ptr(hwnd);
        let _ = DestroyWindow(hwnd);
        if !ptr.is_null() {
            drop(Arc::from_raw(ptr));
        }
    }
}

#[cfg(windows)]
fn pump_thread(shared: Arc<WinTxShared>, ready: Sender<Result<(), String>>) {
    unsafe {
        flush_pending();

        let hinstance = match GetModuleHandleW(PCWSTR::null()) {
            Ok(hmodule) => HINSTANCE(hmodule.0),
            Err(e) => {
                let _ = ready.send(Err(format!("GetModuleHandle failed: {e}")));
                return;
            }
        };
        ensure_window_class(hinstance);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            w!("JarvisPasteTx"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            hinstance,
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(e) => {
                let _ = ready.send(Err(format!("CreateWindowExW failed: {e}")));
                return;
            }
        };

        let raw_shared = Arc::into_raw(Arc::clone(&shared));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_shared as isize);

        if let Err(e) = snapshot_clipboard(hwnd, &shared) {
            destroy_window_and_shared(hwnd);
            let _ = ready.send(Err(e));
            return;
        }

        match publish(hwnd) {
            Ok(seq) => {
                *shared.sequence.lock().unwrap() = seq;
            }
            Err(e) => {
                restore_snapshot(&shared);
                destroy_window_and_shared(hwnd);
                let _ = ready.send(Err(e));
                return;
            }
        }

        if let Ok(mut slot) = PENDING.lock() {
            *slot = Some(Arc::clone(&shared));
        }

        SetTimer(hwnd, TIMER_ID, TIMER_INTERVAL_MS, None);
        let _ = ready.send(Ok(()));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }

        let _ = KillTimer(hwnd, TIMER_ID);
        destroy_window_and_shared(hwnd);
    }
}

/// Publishes `text` via delayed-render clipboard, runs `inject_paste` (e.g. Ctrl+V),
/// and restores the user's previous clipboard once the target app finishes reading.
#[cfg(windows)]
pub fn reliable_paste_text(text: &str, inject_paste: fn()) -> Result<(), String> {
    let shared = Arc::new(WinTxShared {
        state: Mutex::new(TxState::new()),
        text: text.to_string(),
        snapshot: Mutex::new(Vec::new()),
        saved_bitmap: Mutex::new(None),
        sequence: Mutex::new(0),
    });

    let (ready_tx, ready_rx) = mpsc::channel();
    let thread_shared = Arc::clone(&shared);
    thread::Builder::new()
        .name("jarvis-paste-tx".to_string())
        .spawn(move || pump_thread(thread_shared, ready_tx))
        .map_err(|e| format!("Failed to spawn paste thread: {e}"))?;

    ready_rx
        .recv()
        .map_err(|_| "Paste worker exited before publishing".to_string())??;

    if let Ok(mut st) = shared.state.lock() {
        st.injected_at = Some(Instant::now());
    }
    inject_paste();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_after_publish(published_ago: Duration) -> TxState {
        let mut s = TxState::new();
        s.published_at = Instant::now() - published_ago;
        s
    }

    #[test]
    fn keeps_waiting_without_receipt_within_timeout() {
        let s = state_after_publish(Duration::from_millis(100));
        assert_eq!(evaluate(&s, Instant::now()), WaitDecision::KeepWaiting);
    }

    #[test]
    fn finishes_after_quiet_period_once_read() {
        let mut s = state_after_publish(Duration::from_millis(300));
        s.injected_at = Some(Instant::now() - Duration::from_millis(250));
        s.record_receipt(Instant::now() - QUIET_PERIOD);
        assert!(s.any_receipt_after_injection());
        assert_eq!(evaluate(&s, Instant::now()), WaitDecision::Finish);
    }

    #[test]
    fn ignores_eager_read_before_injection() {
        let mut s = state_after_publish(Duration::from_millis(300));
        s.record_receipt(Instant::now() - Duration::from_millis(250));
        s.injected_at = Some(Instant::now() - Duration::from_millis(50));
        assert!(!s.any_receipt_after_injection());
        assert_eq!(evaluate(&s, Instant::now()), WaitDecision::KeepWaiting);
    }

    #[test]
    fn finishes_on_ownership_lost() {
        let mut s = state_after_publish(Duration::from_millis(50));
        s.ownership_lost = true;
        assert_eq!(evaluate(&s, Instant::now()), WaitDecision::Finish);
    }
}
