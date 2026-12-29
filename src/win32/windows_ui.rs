use super::clipboard;
use super::controls::{
    create_edit, create_owner_draw_button, draw_modern_button_item, draw_toggle_item, get_text,
    invalidate, set_text, to_wide,
};
use super::paint::{
    apply_fluent_chrome, center_window, load_app_icon, scale, set_window_icons, ButtonStyle,
    Canvas, Rgb, BG_CARD, BG_WINDOW, BORDER_CARD, TEXT_PRIMARY, TEXT_SECONDARY,
};
use super::{current_theme, with_state, AppState};
use crate::text::{process_text, ProcessOptions};
use std::cell::Cell;
use std::ptr;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, DrawTextW, EndPaint, SelectObject, SetBkColor, SetBkMode, SetTextColor, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, HFONT, PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetParent, LoadCursorW,
    MoveWindow, PostMessageW, RegisterClassW, SetWindowPos, ShowWindow, CW_USEDEFAULT,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW, WM_CLOSE,
    WM_COMMAND, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND,
    WM_KEYDOWN, WM_PAINT, WM_SIZE, WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN, WS_EX_TOPMOST,
    WS_OVERLAPPEDWINDOW, WS_SYSMENU,
};

const ID_POPUP_EDIT: isize = 2001;
const ID_POPUP_PIN: isize = 2002;
const ID_POPUP_COPY: isize = 2003;

const ID_MANUAL_LINES: isize = 2101;
const ID_MANUAL_SPACES: isize = 2102;
const ID_MANUAL_WIDTH: isize = 2103;
const ID_MANUAL_PIN: isize = 2104;

const ID_KEY_APPID: isize = 2201;
const ID_KEY_SECRET: isize = 2202;
const ID_KEY_SAVE: isize = 2203;
const ID_KEY_CANCEL: isize = 2204;

const ID_REMAIN_CN: isize = 2301;
const ID_REMAIN_EN: isize = 2302;
const ID_REMAIN_OK: isize = 2303;

const POPUP_CLASS: &str = "CopyPP_TranslatePopup";
const MANUAL_CLASS: &str = "CopyPP_ManualWindow";
const KEY_CLASS: &str = "CopyPP_KeyDialog";
const REMAIN_CLASS: &str = "CopyPP_RemainDialog";
const ESC_SUBCLASS_ID: usize = 2;

thread_local! {
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
    static LAST_POPUP: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static LAST_POPUP_EDIT: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static POPUP_BTN_PIN: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static POPUP_BTN_COPY: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static POPUP_PINNED: Cell<bool> = const { Cell::new(true) };

    static MANUAL_BTN_PIN: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static MANUAL_PINNED: Cell<bool> = const { Cell::new(false) };

    static KEY_EDIT_APPID: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static KEY_EDIT_SECRET: Cell<HWND> = const { Cell::new(ptr::null_mut()) };

    static REMAIN_CHK_CN: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static REMAIN_CHK_EN: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static REMAIN_CN_VAL: Cell<bool> = const { Cell::new(true) };
    static REMAIN_EN_VAL: Cell<bool> = const { Cell::new(true) };
}

fn ensure_classes_registered(inst: HINSTANCE) {
    if REGISTERED.with(|r| r.get()) {
        return;
    }
    register_class(inst, POPUP_CLASS, popup_wndproc);
    register_class(inst, MANUAL_CLASS, manual_wndproc);
    register_class(inst, KEY_CLASS, key_wndproc);
    register_class(inst, REMAIN_CLASS, remain_wndproc);
    REGISTERED.with(|r| r.set(true));
}

fn register_class(
    inst: HINSTANCE,
    name: &str,
    proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) {
    let cls = to_wide(name);
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: load_app_icon(inst, 32),
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: cls.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }
}

fn draw_text(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    font: HFONT,
    text: &str,
    color: Rgb,
    rc: RECT,
) {
    let wide = to_wide(text);
    let mut r = rc;
    unsafe {
        let old = SelectObject(hdc, font as _);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color.to_colorref());
        DrawTextW(
            hdc,
            wide.as_ptr(),
            -1,
            &mut r,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old);
    }
}

fn paint_card_window(hwnd: HWND, dpi: u32, pad_dp: i32, bottom_reserve_dp: i32) -> (RECT, i32, i32) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetClientRect(hwnd, &mut client);
    }
    let w = (client.right - client.left).max(1) as usize;
    let h = (client.bottom - client.top).max(1) as usize;
    let pad = scale(pad_dp, dpi);
    let bottom_res = scale(bottom_reserve_dp, dpi);
    let card_w = (w as i32 - pad * 2).max(1);
    let card_h = (h as i32 - pad - bottom_res).max(1);

    let mut canvas = Canvas::new(w, h, BG_WINDOW);
    canvas.fill_rounded_rect(
        pad as f32,
        pad as f32,
        card_w as f32,
        card_h as f32,
        scale(10, dpi) as f32,
        BG_CARD,
        Some((BORDER_CARD, 1.0)),
    );
    canvas.blit_to_hdc(hdc, 0, 0);
    unsafe {
        EndPaint(hwnd, &ps);
    }
    (client, w as i32, h as i32)
}

fn toggle_topmost(hwnd: HWND, pinned: &Cell<bool>, btn: HWND) {
    let next = !pinned.get();
    pinned.set(next);
    let after = if next { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    }
    invalidate(btn);
}

unsafe extern "system" fn edit_esc_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN && wparam as u16 == VK_ESCAPE {
        let parent = GetParent(hwnd);
        if !parent.is_null() {
            PostMessageW(parent, WM_CLOSE, 0, 0);
            return 0;
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

// --- Translate Result Popup ---

pub fn show_translate_popup(text: &str, reuse_single: bool) {
    let theme = current_theme();
    ensure_classes_registered(theme.inst);

    if reuse_single {
        let existing = LAST_POPUP.with(|c| c.get());
        let existing_edit = LAST_POPUP_EDIT.with(|c| c.get());
        if !existing.is_null() && !existing_edit.is_null() {
            set_text(existing_edit, text);
            unsafe {
                ShowWindow(existing, SW_SHOW);
            }
            return;
        }
    }

    let cls = to_wide(POPUP_CLASS);
    let title = to_wide("翻译结果");
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let ex_style = WS_EX_TOPMOST;
    let dpi = theme.dpi;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(480, dpi),
            scale(300, dpi),
            ptr::null_mut(),
            ptr::null_mut(),
            theme.inst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    apply_fluent_chrome(hwnd);
    set_window_icons(hwnd, theme.inst, dpi);
    center_window(hwnd, scale(480, dpi), scale(300, dpi), style, ex_style);
    POPUP_PINNED.with(|p| p.set(true));

    let edit = create_edit(
        hwnd,
        theme.inst,
        ID_POPUP_EDIT,
        text,
        scale(24, dpi),
        scale(24, dpi),
        scale(432, dpi),
        scale(206, dpi),
        true,
        true,
        theme.font_body,
    );
    unsafe {
        SetWindowSubclass(edit, Some(edit_esc_subclass_proc), ESC_SUBCLASS_ID, 0);
    }
    let btn_pin = create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_POPUP_PIN,
        "已置顶",
        scale(284, dpi),
        scale(254, dpi),
        scale(82, dpi),
        scale(30, dpi),
        theme.font_body,
    );
    let btn_copy = create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_POPUP_COPY,
        "复制结果",
        scale(376, dpi),
        scale(254, dpi),
        scale(90, dpi),
        scale(30, dpi),
        theme.font_body,
    );

    LAST_POPUP.with(|c| c.set(hwnd));
    LAST_POPUP_EDIT.with(|c| c.set(edit));
    POPUP_BTN_PIN.with(|c| c.set(btn_pin));
    POPUP_BTN_COPY.with(|c| c.set(btn_copy));

    layout_popup_children(hwnd, dpi);
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
}

fn layout_popup_children(hwnd: HWND, dpi: u32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetClientRect(hwnd, &mut rc);
    }
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);

    let pad = scale(14, dpi);
    let inner_pad = scale(10, dpi);
    let bar_h = scale(48, dpi);
    let btn_h = scale(30, dpi);
    let btn_copy_w = scale(90, dpi);
    let btn_pin_w = scale(82, dpi);
    let gap = scale(10, dpi);

    let edit_x = pad + inner_pad;
    let edit_y = pad + inner_pad;
    let edit_w = (w - (pad + inner_pad) * 2).max(40);
    let edit_h = (h - pad - bar_h - inner_pad * 2).max(40);

    let btn_y = h - bar_h + (bar_h - btn_h) / 2;
    let copy_x = w - pad - btn_copy_w;
    let pin_x = copy_x - gap - btn_pin_w;

    unsafe {
        let edit = LAST_POPUP_EDIT.with(|c| c.get());
        let btn_pin = POPUP_BTN_PIN.with(|c| c.get());
        let btn_copy = POPUP_BTN_COPY.with(|c| c.get());
        if !edit.is_null() {
            MoveWindow(edit, edit_x, edit_y, edit_w, edit_h, 1);
        }
        if !btn_pin.is_null() {
            MoveWindow(btn_pin, pin_x, btn_y, btn_pin_w, btn_h, 1);
        }
        if !btn_copy.is_null() {
            MoveWindow(btn_copy, copy_x, btn_y, btn_copy_w, btn_h, 1);
        }
    }
    invalidate(hwnd);
}

unsafe extern "system" fn popup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            let dpi = current_theme().dpi;
            layout_popup_children(hwnd, dpi);
            0
        }
        WM_PAINT => {
            let theme = current_theme();
            let dpi = theme.dpi;
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(hwnd, &mut client);
            let w = (client.right - client.left).max(1) as usize;
            let h = (client.bottom - client.top).max(1) as usize;
            let pad = scale(14, dpi);
            let bar_h = scale(48, dpi);
            let card_h = (h as i32 - pad - bar_h).max(1);

            let mut canvas = Canvas::new(w, h, BG_WINDOW);
            canvas.fill_rounded_rect(
                pad as f32,
                pad as f32,
                (w as i32 - pad * 2).max(1) as f32,
                card_h as f32,
                scale(10, dpi) as f32,
                BG_CARD,
                Some((BORDER_CARD, 1.0)),
            );
            canvas.blit_to_hdc(hdc, 0, 0);

            draw_text(
                hdc,
                theme.font_small,
                "按 Esc 关闭窗口",
                TEXT_SECONDARY,
                RECT {
                    left: pad,
                    top: h as i32 - bar_h,
                    right: (w as i32 / 2).max(pad + 60),
                    bottom: h as i32,
                },
            );
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            if lparam == 0 {
                return 0;
            }
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            let theme = current_theme();
            match dis.CtlID as isize {
                ID_POPUP_PIN => {
                    let pinned = POPUP_PINNED.with(|p| p.get());
                    let style = if pinned {
                        ButtonStyle::ActiveSecondary
                    } else {
                        ButtonStyle::Secondary
                    };
                    let label = if pinned { "已置顶" } else { "置顶" };
                    draw_modern_button_item(dis, label, style, BG_WINDOW, theme.font_body, theme.dpi);
                    1
                }
                ID_POPUP_COPY => {
                    draw_modern_button_item(
                        dis,
                        "复制结果",
                        ButtonStyle::Primary,
                        BG_WINDOW,
                        theme.font_body,
                        theme.dpi,
                    );
                    1
                }
                _ => 0,
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let hdc = wparam as windows_sys::Win32::Graphics::Gdi::HDC;
            SetBkColor(hdc, BG_CARD.to_colorref());
            SetTextColor(hdc, TEXT_PRIMARY.to_colorref());
            current_theme().brush_card as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xffff) as isize;
            match id {
                ID_POPUP_PIN => {
                    let btn = POPUP_BTN_PIN.with(|c| c.get());
                    POPUP_PINNED.with(|p| toggle_topmost(hwnd, p, btn));
                }
                ID_POPUP_COPY => {
                    let edit = LAST_POPUP_EDIT.with(|c| c.get());
                    if !edit.is_null() {
                        let content = get_text(edit);
                        clipboard::set_text(hwnd, &content);
                    }
                }
                _ => {}
            }
            0
        }
        WM_KEYDOWN => {
            if wparam as u16 == VK_ESCAPE {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            if LAST_POPUP.with(|c| c.get()) == hwnd {
                LAST_POPUP.with(|c| c.set(ptr::null_mut()));
                LAST_POPUP_EDIT.with(|c| c.set(ptr::null_mut()));
                POPUP_BTN_PIN.with(|c| c.set(ptr::null_mut()));
                POPUP_BTN_COPY.with(|c| c.set(ptr::null_mut()));
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// --- Manual Processing Window ---

pub fn show_manual_window() {
    let theme = current_theme();
    ensure_classes_registered(theme.inst);
    with_state(|s| {
        s.global_enabled = false;
        unsafe {
            ShowWindow(s.main_hwnd, SW_HIDE);
        }
    });

    let cls = to_wide(MANUAL_CLASS);
    let title = to_wide("Copy++ 手动处理");
    let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let dpi = theme.dpi;
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(380, dpi),
            scale(126, dpi),
            ptr::null_mut(),
            ptr::null_mut(),
            theme.inst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    apply_fluent_chrome(hwnd);
    set_window_icons(hwnd, theme.inst, dpi);
    center_window(hwnd, scale(380, dpi), scale(126, dpi), style, 0);
    MANUAL_PINNED.with(|p| p.set(false));

    create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_MANUAL_LINES,
        "合并换行",
        scale(28, dpi),
        scale(56, dpi),
        scale(82, dpi),
        scale(36, dpi),
        theme.font_body,
    );
    create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_MANUAL_SPACES,
        "去除空格",
        scale(118, dpi),
        scale(56, dpi),
        scale(82, dpi),
        scale(36, dpi),
        theme.font_body,
    );
    create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_MANUAL_WIDTH,
        "全角转半",
        scale(208, dpi),
        scale(56, dpi),
        scale(82, dpi),
        scale(36, dpi),
        theme.font_body,
    );
    let btn_pin = create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_MANUAL_PIN,
        "置顶",
        scale(298, dpi),
        scale(56, dpi),
        scale(54, dpi),
        scale(36, dpi),
        theme.font_body,
    );
    MANUAL_BTN_PIN.with(|c| c.set(btn_pin));

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn manual_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let theme = current_theme();
            let dpi = theme.dpi;
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(hwnd, &mut client);
            let w = (client.right - client.left).max(1) as usize;
            let h = (client.bottom - client.top).max(1) as usize;
            let pad = scale(14, dpi);

            let mut canvas = Canvas::new(w, h, BG_WINDOW);
            canvas.fill_rounded_rect(
                pad as f32,
                pad as f32,
                (w as i32 - pad * 2).max(1) as f32,
                (h as i32 - pad * 2).max(1) as f32,
                scale(10, dpi) as f32,
                BG_CARD,
                Some((BORDER_CARD, 1.0)),
            );
            canvas.blit_to_hdc(hdc, 0, 0);

            draw_text(
                hdc,
                theme.font_small,
                "点击按钮直接处理当前剪贴板文本",
                TEXT_SECONDARY,
                RECT {
                    left: scale(28, dpi),
                    top: scale(24, dpi),
                    right: scale(352, dpi),
                    bottom: scale(48, dpi),
                },
            );
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            if lparam == 0 {
                return 0;
            }
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            let theme = current_theme();
            match dis.CtlID as isize {
                ID_MANUAL_LINES => {
                    draw_modern_button_item(dis, "合并换行", ButtonStyle::Primary, BG_CARD, theme.font_body, theme.dpi);
                    1
                }
                ID_MANUAL_SPACES => {
                    draw_modern_button_item(dis, "去除空格", ButtonStyle::Secondary, BG_CARD, theme.font_body, theme.dpi);
                    1
                }
                ID_MANUAL_WIDTH => {
                    draw_modern_button_item(dis, "全角转半", ButtonStyle::Secondary, BG_CARD, theme.font_body, theme.dpi);
                    1
                }
                ID_MANUAL_PIN => {
                    let pinned = MANUAL_PINNED.with(|p| p.get());
                    let style = if pinned {
                        ButtonStyle::ActiveSecondary
                    } else {
                        ButtonStyle::Secondary
                    };
                    draw_modern_button_item(dis, "置顶", style, BG_CARD, theme.font_body, theme.dpi);
                    1
                }
                _ => 0,
            }
        }
        WM_COMMAND => {
            let id = (wparam & 0xffff) as isize;
            if id == ID_MANUAL_PIN {
                let btn = MANUAL_BTN_PIN.with(|c| c.get());
                MANUAL_PINNED.with(|p| toggle_topmost(hwnd, p, btn));
                return 0;
            }
            if let Some(input) = clipboard::get_text(hwnd) {
                let (remain_cn, remain_en) =
                    with_state(|s| (s.config.remain_chinese, s.config.remain_english));
                let opts = match id {
                    ID_MANUAL_LINES => ProcessOptions {
                        merge_lines: true,
                        remove_spaces: false,
                        full_to_half: false,
                        remain_chinese: remain_cn,
                        remain_english: remain_en,
                    },
                    ID_MANUAL_SPACES => ProcessOptions {
                        merge_lines: false,
                        remove_spaces: true,
                        full_to_half: false,
                        remain_chinese: remain_cn,
                        remain_english: remain_en,
                    },
                    ID_MANUAL_WIDTH => ProcessOptions {
                        merge_lines: false,
                        remove_spaces: false,
                        full_to_half: true,
                        remain_chinese: remain_cn,
                        remain_english: remain_en,
                    },
                    _ => return 0,
                };
                let processed = process_text(&input, opts);
                clipboard::set_text(hwnd, &processed);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            MANUAL_BTN_PIN.with(|c| c.set(ptr::null_mut()));
            with_state(|s: &mut AppState| {
                s.global_enabled = true;
                invalidate(s.main_hwnd);
                unsafe {
                    ShowWindow(s.main_hwnd, SW_SHOW);
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// --- Baidu Key Input Dialog ---

pub fn show_key_input_dialog() {
    let theme = current_theme();
    ensure_classes_registered(theme.inst);
    let (app_id, secret) =
        with_state(|s| (s.config.baidu_app_id.clone(), s.config.baidu_secret_key.clone()));

    let cls = to_wide(KEY_CLASS);
    let title = to_wide("百度翻译 Key 设置");
    let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let ex_style = WS_EX_TOPMOST;
    let dpi = theme.dpi;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(400, dpi),
            scale(188, dpi),
            ptr::null_mut(),
            ptr::null_mut(),
            theme.inst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    apply_fluent_chrome(hwnd);
    set_window_icons(hwnd, theme.inst, dpi);
    center_window(hwnd, scale(400, dpi), scale(188, dpi), style, ex_style);

    let e_id = create_edit(
        hwnd,
        theme.inst,
        ID_KEY_APPID,
        &app_id,
        scale(112, dpi),
        scale(36, dpi),
        scale(258, dpi),
        scale(28, dpi),
        false,
        false,
        theme.font_body,
    );
    let e_sec = create_edit(
        hwnd,
        theme.inst,
        ID_KEY_SECRET,
        &secret,
        scale(112, dpi),
        scale(78, dpi),
        scale(258, dpi),
        scale(28, dpi),
        false,
        false,
        theme.font_body,
    );
    create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_KEY_CANCEL,
        "取消",
        scale(194, dpi),
        scale(142, dpi),
        scale(82, dpi),
        scale(32, dpi),
        theme.font_body,
    );
    create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_KEY_SAVE,
        "保存并关闭",
        scale(286, dpi),
        scale(142, dpi),
        scale(100, dpi),
        scale(32, dpi),
        theme.font_body,
    );

    KEY_EDIT_APPID.with(|c| c.set(e_id));
    KEY_EDIT_SECRET.with(|c| c.set(e_sec));

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn key_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let theme = current_theme();
            let dpi = theme.dpi;
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(hwnd, &mut client);
            let w = (client.right - client.left).max(1) as usize;
            let h = (client.bottom - client.top).max(1) as usize;
            let pad = scale(14, dpi);
            let bottom_res = scale(58, dpi);

            let mut canvas = Canvas::new(w, h, BG_WINDOW);
            canvas.fill_rounded_rect(
                pad as f32,
                pad as f32,
                (w as i32 - pad * 2).max(1) as f32,
                (h as i32 - pad - bottom_res).max(1) as f32,
                scale(10, dpi) as f32,
                BG_CARD,
                Some((BORDER_CARD, 1.0)),
            );
            canvas.blit_to_hdc(hdc, 0, 0);

            draw_text(
                hdc,
                theme.font_body,
                "AppID",
                TEXT_PRIMARY,
                RECT {
                    left: scale(30, dpi),
                    top: scale(36, dpi),
                    right: scale(106, dpi),
                    bottom: scale(64, dpi),
                },
            );
            draw_text(
                hdc,
                theme.font_body,
                "SecretKey",
                TEXT_PRIMARY,
                RECT {
                    left: scale(30, dpi),
                    top: scale(78, dpi),
                    right: scale(106, dpi),
                    bottom: scale(106, dpi),
                },
            );
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            if lparam == 0 {
                return 0;
            }
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            let theme = current_theme();
            match dis.CtlID as isize {
                ID_KEY_CANCEL => {
                    draw_modern_button_item(dis, "取消", ButtonStyle::Secondary, BG_WINDOW, theme.font_body, theme.dpi);
                    1
                }
                ID_KEY_SAVE => {
                    draw_modern_button_item(dis, "保存并关闭", ButtonStyle::Primary, BG_WINDOW, theme.font_body, theme.dpi);
                    1
                }
                _ => 0,
            }
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as windows_sys::Win32::Graphics::Gdi::HDC;
            SetBkColor(hdc, BG_CARD.to_colorref());
            SetTextColor(hdc, TEXT_PRIMARY.to_colorref());
            current_theme().brush_card as LRESULT
        }
        WM_COMMAND => {
            match (wparam & 0xffff) as isize {
                ID_KEY_SAVE => {
                    let app_id = get_text(KEY_EDIT_APPID.with(|c| c.get()));
                    let secret = get_text(KEY_EDIT_SECRET.with(|c| c.get()));
                    with_state(|s| {
                        s.config.baidu_app_id = app_id.trim().to_owned();
                        s.config.baidu_secret_key = secret.trim().to_owned();
                        let _ = s.config.save();
                    });
                    DestroyWindow(hwnd);
                }
                ID_KEY_CANCEL => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// --- Remain Original Newlines Dialog ---

pub fn show_remain_original_dialog() {
    let theme = current_theme();
    ensure_classes_registered(theme.inst);
    let (cn, en) = with_state(|s| (s.config.remain_chinese, s.config.remain_english));
    REMAIN_CN_VAL.with(|v| v.set(cn));
    REMAIN_EN_VAL.with(|v| v.set(en));

    let cls = to_wide(REMAIN_CLASS);
    let title = to_wide("保留原有换行设置");
    let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let ex_style = WS_EX_TOPMOST;
    let dpi = theme.dpi;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(324, dpi),
            scale(168, dpi),
            ptr::null_mut(),
            ptr::null_mut(),
            theme.inst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    apply_fluent_chrome(hwnd);
    set_window_icons(hwnd, theme.inst, dpi);
    center_window(hwnd, scale(324, dpi), scale(168, dpi), style, ex_style);

    let c_cn = create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_REMAIN_CN,
        "中文句号（。）后保留换行",
        scale(30, dpi),
        scale(32, dpi),
        scale(264, dpi),
        scale(28, dpi),
        theme.font_body,
    );
    let c_en = create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_REMAIN_EN,
        "英文句号（.）后保留换行",
        scale(30, dpi),
        scale(68, dpi),
        scale(264, dpi),
        scale(28, dpi),
        theme.font_body,
    );
    create_owner_draw_button(
        hwnd,
        theme.inst,
        ID_REMAIN_OK,
        "确定",
        scale(226, dpi),
        scale(122, dpi),
        scale(84, dpi),
        scale(32, dpi),
        theme.font_body,
    );

    REMAIN_CHK_CN.with(|c| c.set(c_cn));
    REMAIN_CHK_EN.with(|c| c.set(c_en));

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn remain_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let theme = current_theme();
            paint_card_window(hwnd, theme.dpi, 14, 58);
            0
        }
        WM_DRAWITEM => {
            if lparam == 0 {
                return 0;
            }
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            let theme = current_theme();
            match dis.CtlID as isize {
                ID_REMAIN_CN => {
                    let on = REMAIN_CN_VAL.with(|v| v.get());
                    draw_toggle_item(
                        dis,
                        "中文句号（。）后保留换行",
                        on,
                        BG_CARD,
                        theme.font_body,
                        theme.dpi,
                        true,
                    );
                    1
                }
                ID_REMAIN_EN => {
                    let on = REMAIN_EN_VAL.with(|v| v.get());
                    draw_toggle_item(
                        dis,
                        "英文句号（.）后保留换行",
                        on,
                        BG_CARD,
                        theme.font_body,
                        theme.dpi,
                        true,
                    );
                    1
                }
                ID_REMAIN_OK => {
                    draw_modern_button_item(dis, "确定", ButtonStyle::Primary, BG_WINDOW, theme.font_body, theme.dpi);
                    1
                }
                _ => 0,
            }
        }
        WM_COMMAND => {
            match (wparam & 0xffff) as isize {
                ID_REMAIN_CN => {
                    REMAIN_CN_VAL.with(|v| v.set(!v.get()));
                    invalidate(REMAIN_CHK_CN.with(|c| c.get()));
                }
                ID_REMAIN_EN => {
                    REMAIN_EN_VAL.with(|v| v.set(!v.get()));
                    invalidate(REMAIN_CHK_EN.with(|c| c.get()));
                }
                ID_REMAIN_OK => {
                    let cn = REMAIN_CN_VAL.with(|v| v.get());
                    let en = REMAIN_EN_VAL.with(|v| v.get());
                    with_state(|s| {
                        s.config.remain_chinese = cn;
                        s.config.remain_english = en;
                        let _ = s.config.save();
                    });
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
