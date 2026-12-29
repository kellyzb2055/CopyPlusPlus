use super::paint::{scale, ButtonStyle, Canvas, Rgb, TEXT_DISABLED, TEXT_PRIMARY};
use std::cell::Cell;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, DrawTextW, InvalidateRect, SelectObject, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, HFONT, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, DRAWITEMSTRUCT, ICC_STANDARD_CLASSES, ICC_WIN95_CLASSES,
    INITCOMMONCONTROLSEX, ODS_DISABLED, ODS_SELECTED, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, IsWindowEnabled, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, SendMessageW, SetCursor,
    SetWindowTextW, BS_OWNERDRAW, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CB_ADDSTRING, CB_GETCURSEL,
    CB_SETCURSEL, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, IDC_HAND, WM_MOUSEMOVE,
    WM_SETCURSOR, WM_SETFONT, WS_BORDER, WS_CHILD, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

const HOVER_SUBCLASS_ID: usize = 1;

thread_local! {
    static HOVERED_HWND: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
}

pub fn init_common_controls() {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_STANDARD_CLASSES | ICC_WIN95_CLASSES,
    };
    unsafe {
        InitCommonControlsEx(&icc);
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn create_ui_font(height: i32, bold: bool) -> HFONT {
    let face = to_wide("Microsoft YaHei UI");
    let weight = if bold { FW_BOLD } else { FW_NORMAL };
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            FF_DONTCARE as u32,
            face.as_ptr(),
        )
    }
}

pub fn set_font(hwnd: HWND, font: HFONT) {
    if !font.is_null() {
        unsafe {
            SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
        }
    }
}

pub fn get_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn set_text(hwnd: HWND, text: &str) {
    let w = to_wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

pub fn get_combo_index(hwnd: HWND) -> usize {
    unsafe {
        let idx = SendMessageW(hwnd, CB_GETCURSEL, 0, 0);
        if idx < 0 { 0 } else { idx as usize }
    }
}

pub fn set_combo_index(hwnd: HWND, index: usize) {
    unsafe {
        SendMessageW(hwnd, CB_SETCURSEL, index as WPARAM, 0);
    }
}

pub fn set_enabled(hwnd: HWND, enabled: bool) {
    unsafe {
        EnableWindow(hwnd, if enabled { 1 } else { 0 });
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

unsafe extern "system" fn hover_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            if IsWindowEnabled(hwnd) != 0 {
                let prev = HOVERED_HWND.with(|h| h.get());
                if prev != hwnd {
                    HOVERED_HWND.with(|h| h.set(hwnd));
                    if !prev.is_null() {
                        InvalidateRect(prev, ptr::null(), 0);
                    }
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
        }
        WM_MOUSELEAVE => {
            let prev = HOVERED_HWND.with(|h| h.get());
            if prev == hwnd {
                HOVERED_HWND.with(|h| h.set(ptr::null_mut()));
                InvalidateRect(hwnd, ptr::null(), 0);
            }
        }
        WM_SETCURSOR => {
            if IsWindowEnabled(hwnd) != 0 {
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_HAND));
                return 1;
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[allow(clippy::too_many_arguments)]
pub fn create_owner_draw_button(
    parent: HWND,
    inst: HINSTANCE,
    id: isize,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    font: HFONT,
) -> HWND {
    let cls = to_wide("BUTTON");
    let txt = to_wide(text);
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
            x,
            y,
            w,
            h,
            parent,
            id as _,
            inst,
            ptr::null(),
        )
    };
    set_font(hwnd, font);
    unsafe {
        SetWindowSubclass(hwnd, Some(hover_subclass_proc), HOVER_SUBCLASS_ID, 0);
    }
    hwnd
}

pub fn draw_toggle_item(
    dis: &DRAWITEMSTRUCT,
    label: &str,
    on: bool,
    surface_bg: Rgb,
    font: HFONT,
    dpi: u32,
    pill_on_right: bool,
) {
    let w = (dis.rcItem.right - dis.rcItem.left).max(1);
    let h = (dis.rcItem.bottom - dis.rcItem.top).max(1);
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let hovered = !disabled && HOVERED_HWND.with(|c| c.get() == dis.hwndItem);

    let pill_w = scale(36, dpi).min(w - scale(8, dpi)).max(24) as f32;
    let pill_h = scale(20, dpi).min(h - scale(4, dpi)).max(14) as f32;
    let pill_y = (h as f32 - pill_h) * 0.5;
    let gap = scale(8, dpi);

    let pill_x = if pill_on_right {
        (w as f32 - pill_w - 1.0).max(0.0)
    } else {
        1.0
    };

    let mut canvas = Canvas::new(w as usize, h as usize, surface_bg);
    canvas.draw_toggle_switch(pill_x, pill_y, pill_w, pill_h, on, hovered, disabled);
    canvas.blit_to_hdc(dis.hDC, dis.rcItem.left, dis.rcItem.top);

    let mut text_rc = if pill_on_right {
        RECT {
            left: dis.rcItem.left,
            top: dis.rcItem.top,
            right: (dis.rcItem.right - pill_w as i32 - gap).max(dis.rcItem.left),
            bottom: dis.rcItem.bottom,
        }
    } else {
        RECT {
            left: (dis.rcItem.left + pill_w as i32 + gap).min(dis.rcItem.right),
            top: dis.rcItem.top,
            right: dis.rcItem.right,
            bottom: dis.rcItem.bottom,
        }
    };

    let wide = to_wide(label);
    let text_color = if disabled { TEXT_DISABLED } else { TEXT_PRIMARY };
    unsafe {
        let old_font = SelectObject(dis.hDC, font as _);
        SetBkMode(dis.hDC, TRANSPARENT as i32);
        SetTextColor(dis.hDC, text_color.to_colorref());
        let format = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
        DrawTextW(dis.hDC, wide.as_ptr(), -1, &mut text_rc, format);
        SelectObject(dis.hDC, old_font);
    }
}

pub fn draw_modern_button_item(
    dis: &DRAWITEMSTRUCT,
    label: &str,
    style: ButtonStyle,
    surface_bg: Rgb,
    font: HFONT,
    dpi: u32,
) {
    let w = (dis.rcItem.right - dis.rcItem.left).max(1);
    let h = (dis.rcItem.bottom - dis.rcItem.top).max(1);
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let pressed = !disabled && (dis.itemState & ODS_SELECTED) != 0;
    let hovered = !disabled && HOVERED_HWND.with(|c| c.get() == dis.hwndItem);

    let radius = scale(6, dpi) as f32;
    let mut canvas = Canvas::new(w as usize, h as usize, surface_bg);
    canvas.draw_button_bg(w as f32, h as f32, radius, style, hovered, pressed, disabled);
    canvas.blit_to_hdc(dis.hDC, dis.rcItem.left, dis.rcItem.top);

    let mut text_rc = dis.rcItem;
    let wide = to_wide(label);
    unsafe {
        let old_font = SelectObject(dis.hDC, font as _);
        SetBkMode(dis.hDC, TRANSPARENT as i32);
        SetTextColor(dis.hDC, style.text_color(disabled).to_colorref());
        DrawTextW(
            dis.hDC,
            wide.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        SelectObject(dis.hDC, old_font);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_combobox(
    parent: HWND,
    inst: HINSTANCE,
    id: isize,
    items: &[&str],
    selected: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    font: HFONT,
) -> HWND {
    let cls = to_wide("COMBOBOX");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            ptr::null(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | CBS_DROPDOWNLIST as u32
                | CBS_HASSTRINGS as u32,
            x,
            y,
            w,
            h,
            parent,
            id as _,
            inst,
            ptr::null(),
        )
    };
    set_font(hwnd, font);
    for item in items {
        let wide = to_wide(item);
        unsafe {
            SendMessageW(hwnd, CB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
        }
    }
    set_combo_index(hwnd, selected);
    hwnd
}

#[allow(clippy::too_many_arguments)]
pub fn create_edit(
    parent: HWND,
    inst: HINSTANCE,
    id: isize,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    multiline: bool,
    readonly: bool,
    font: HFONT,
) -> HWND {
    let cls = to_wide("EDIT");
    let txt = to_wide(text);
    let mut style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER;
    if multiline {
        style |= WS_VSCROLL | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32;
    } else {
        style |= ES_AUTOHSCROLL as u32;
    }
    if readonly {
        style |= ES_READONLY as u32;
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            txt.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            parent,
            id as _,
            inst,
            ptr::null(),
        )
    };
    set_font(hwnd, font);
    hwnd
}
