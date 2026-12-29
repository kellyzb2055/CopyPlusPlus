use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_SYSKEYDOWN,
};

pub const WM_APP_DOUBLE_COPY: u32 = WM_APP + 20;

const VK_C: u32 = 0x43;
const DOUBLE_COPY_WINDOW_MS: u64 = 550;

static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_COPY_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && (wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN) {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        if info.vkCode == VK_C && (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 {
            let now = now_ms();
            let prev = LAST_COPY_MS.swap(now, Ordering::Relaxed);
            if prev > 0 && now.saturating_sub(prev) <= DOUBLE_COPY_WINDOW_MS {
                // Reset so triple-press doesn't double-fire immediately.
                LAST_COPY_MS.store(0, Ordering::Relaxed);
                let hwnd = TARGET_HWND.load(Ordering::Relaxed) as HWND;
                if !hwnd.is_null() {
                    PostMessageW(hwnd, WM_APP_DOUBLE_COPY, 0, 0);
                }
            }
        }
    }
    CallNextHookEx(
        HOOK_HANDLE.load(Ordering::Relaxed) as HHOOK,
        code,
        wparam,
        lparam,
    )
}

pub fn install(hwnd: HWND) -> bool {
    TARGET_HWND.store(hwnd as isize, Ordering::Relaxed);
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), std::ptr::null_mut(), 0) };
    if hook.is_null() {
        return false;
    }
    HOOK_HANDLE.store(hook as isize, Ordering::Relaxed);
    true
}

pub fn uninstall() {
    let hook = HOOK_HANDLE.swap(0, Ordering::Relaxed) as HHOOK;
    if !hook.is_null() {
        unsafe {
            UnhookWindowsHookEx(hook);
        }
    }
}
