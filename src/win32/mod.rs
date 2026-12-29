mod autostart;
mod clipboard;
mod controls;
mod hook;
mod paint;
mod tray;
mod windows_ui;

use crate::config::{AppConfig, ENGINES, LANGUAGES_FROM, LANGUAGES_TO};
use crate::text::{process_text, ProcessOptions};
use crate::translate::{baidu_translate, deepl_url, google_translate};
use controls::{
    create_combobox, create_owner_draw_button, create_ui_font, draw_modern_button_item,
    draw_toggle_item, get_combo_index, init_common_controls, invalidate, set_enabled, to_wide,
};
use hook::WM_APP_DOUBLE_COPY;
use paint::{
    apply_fluent_chrome, center_window, get_window_dpi, load_app_icon, scale, set_window_icons,
    ButtonStyle, Canvas, Rgb, BG_CARD, BG_WINDOW, BORDER_CARD, DIVIDER, PAUSED_GRAY,
    PAUSED_SOFT_BG, PAUSED_SOFT_BORDER, SUCCESS_GREEN, SUCCESS_SOFT_BG, SUCCESS_SOFT_BORDER,
    SUCCESS_TEXT, TEXT_PRIMARY, TEXT_SECONDARY,
};
use std::cell::RefCell;
use std::ptr;
use std::thread;
use std::time::Duration;
use tray::{
    add_tray_icon, load_tray_icon, remove_tray_icon, show_balloon, show_context_menu,
    ID_TRAY_DISABLE, ID_TRAY_ENABLE, ID_TRAY_EXIT, ID_TRAY_SHOW, WM_TRAYICON,
};
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, SelectObject, SetBkColor,
    SetBkMode, SetTextColor, DT_CENTER, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HFONT,
    PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, ShowWindow,
    TranslateMessage, CBN_SELCHANGE, CW_USEDEFAULT, IDC_ARROW, MSG, SW_HIDE, SW_SHOW, WM_APP,
    WM_CLOSE, WM_COMMAND, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM,
    WM_ERASEBKGND, WM_LBUTTONUP, WM_PAINT, WM_RBUTTONUP, WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN,
    WS_MINIMIZEBOX, WS_SYSMENU,
};

const DT_RIGHT: u32 = 2;
const WM_APP_TRANS_DONE: u32 = WM_APP + 30;

// Control IDs for the main window.
const ID_CHK_SHORTCUT: isize = 101;
const ID_BTN_MANUAL: isize = 102;
const ID_CHK_MERGE: isize = 103;
const ID_CHK_SPACE: isize = 104;
const ID_CHK_WIDTH: isize = 105;
const ID_CHK_TRANS: isize = 106;
const ID_CHK_MANY: isize = 107;
const ID_CHK_AUTOSTART: isize = 108;
const ID_CHK_POPUP: isize = 109;
const ID_CHK_COPY_ORIG: isize = 110;
const ID_CMB_FROM: isize = 111;
const ID_CMB_TO: isize = 112;
const ID_CMB_ENGINE: isize = 113;
const ID_BTN_KEY: isize = 114;
const ID_BTN_REMAIN: isize = 115;

const MAIN_CLASS: &str = "CopyPP_MainWindow";
const MAIN_CLIENT_W: i32 = 480;
const MAIN_CLIENT_H: i32 = 394;

pub struct AppState {
    pub inst: HINSTANCE,
    pub main_hwnd: HWND,
    pub dpi: u32,
    pub font_title: HFONT,
    pub font_section: HFONT,
    pub font_body: HFONT,
    pub font_small: HFONT,
    pub brush_bg: HBRUSH,
    pub brush_card: HBRUSH,
    pub config: AppConfig,
    pub global_enabled: bool,
    pub chk_shortcut: HWND,
    pub chk_merge: HWND,
    pub chk_space: HWND,
    pub chk_width: HWND,
    pub chk_trans: HWND,
    pub chk_many: HWND,
    pub chk_autostart: HWND,
    pub chk_popup: HWND,
    pub chk_copy_orig: HWND,
    pub cmb_from: HWND,
    pub cmb_to: HWND,
    pub cmb_engine: HWND,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            inst: ptr::null_mut(),
            main_hwnd: ptr::null_mut(),
            dpi: 96,
            font_title: ptr::null_mut(),
            font_section: ptr::null_mut(),
            font_body: ptr::null_mut(),
            font_small: ptr::null_mut(),
            brush_bg: ptr::null_mut(),
            brush_card: ptr::null_mut(),
            config: AppConfig::default(),
            global_enabled: true,
            chk_shortcut: ptr::null_mut(),
            chk_merge: ptr::null_mut(),
            chk_space: ptr::null_mut(),
            chk_width: ptr::null_mut(),
            chk_trans: ptr::null_mut(),
            chk_many: ptr::null_mut(),
            chk_autostart: ptr::null_mut(),
            chk_popup: ptr::null_mut(),
            chk_copy_orig: ptr::null_mut(),
            cmb_from: ptr::null_mut(),
            cmb_to: ptr::null_mut(),
            cmb_engine: ptr::null_mut(),
        }
    }
}

thread_local! {
    static STATE: RefCell<AppState> = RefCell::new(AppState::default());
}

pub fn with_state<R>(f: impl FnOnce(&mut AppState) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

#[derive(Clone, Copy)]
pub struct UiTheme {
    pub inst: HINSTANCE,
    pub dpi: u32,
    pub font_body: HFONT,
    pub font_small: HFONT,
    pub brush_card: HBRUSH,
}

pub fn current_theme() -> UiTheme {
    with_state(|s| UiTheme {
        inst: s.inst,
        dpi: s.dpi,
        font_body: s.font_body,
        font_small: s.font_small,
        brush_card: s.brush_card,
    })
}

struct TransResultPayload {
    text: String,
    copy_to_clipboard: bool,
    show_popup: bool,
    reuse_single: bool,
}

fn open_url(url: &str) {
    let op = to_wide("open");
    let u = to_wide(url);
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            u.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOW,
        );
    }
}

fn sync_combos_from_ui(s: &mut AppState) {
    if !s.cmb_from.is_null() {
        s.config.from_index = get_combo_index(s.cmb_from);
    }
    if !s.cmb_to.is_null() {
        s.config.to_index = get_combo_index(s.cmb_to);
    }
    if !s.cmb_engine.is_null() {
        s.config.engine_index = get_combo_index(s.cmb_engine);
    }
}

fn update_translate_controls_enabled(s: &AppState) {
    let on = s.config.translate;
    set_enabled(s.cmb_engine, on);
    set_enabled(s.cmb_from, on);
    set_enabled(s.cmb_to, on);
    set_enabled(s.chk_popup, on);
    set_enabled(s.chk_many, on);
    set_enabled(s.chk_copy_orig, on);
}

fn draw_text_in_rect(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    font: HFONT,
    text: &str,
    color: Rgb,
    rc: RECT,
    flags: u32,
) {
    let wide = to_wide(text);
    let mut r = rc;
    unsafe {
        let old = SelectObject(hdc, font as _);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color.to_colorref());
        DrawTextW(hdc, wide.as_ptr(), -1, &mut r, flags);
        SelectObject(hdc, old);
    }
}

fn paint_main_window(hwnd: HWND) {
    let (dpi, global_enabled, font_title, font_section, font_small) = with_state(|s| {
        (
            s.dpi,
            s.global_enabled,
            s.font_title,
            s.font_section,
            s.font_small,
        )
    });

    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }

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

    let mut canvas = Canvas::new(w, h, BG_WINDOW);
    let r_card = scale(10, dpi) as f32;

    // Header status badge pill.
    let badge_x = scale(98, dpi) as f32;
    let badge_y = scale(17, dpi) as f32;
    let badge_w = scale(74, dpi) as f32;
    let badge_h = scale(24, dpi) as f32;
    let (badge_bg, badge_border, dot_color, badge_fg, badge_text) = if global_enabled {
        (
            SUCCESS_SOFT_BG,
            SUCCESS_SOFT_BORDER,
            SUCCESS_GREEN,
            SUCCESS_TEXT,
            "运行中",
        )
    } else {
        (
            PAUSED_SOFT_BG,
            PAUSED_SOFT_BORDER,
            PAUSED_GRAY,
            TEXT_SECONDARY,
            "已暂停",
        )
    };
    canvas.fill_rounded_rect(
        badge_x,
        badge_y,
        badge_w,
        badge_h,
        badge_h * 0.5,
        badge_bg,
        Some((badge_border, 1.0)),
    );
    canvas.fill_circle(
        badge_x + scale(13, dpi) as f32,
        badge_y + badge_h * 0.5,
        scale(3, dpi).max(3) as f32,
        dot_color,
    );

    // Card 1: 文本处理
    canvas.fill_rounded_rect(
        scale(16, dpi) as f32,
        scale(58, dpi) as f32,
        scale(448, dpi) as f32,
        scale(126, dpi) as f32,
        r_card,
        BG_CARD,
        Some((BORDER_CARD, 1.0)),
    );
    canvas.fill_hline(
        scale(32, dpi) as usize,
        scale(98, dpi) as usize,
        scale(416, dpi) as usize,
        DIVIDER,
    );

    // Card 2: 自动翻译
    canvas.fill_rounded_rect(
        scale(16, dpi) as f32,
        scale(196, dpi) as f32,
        scale(448, dpi) as f32,
        scale(140, dpi) as f32,
        r_card,
        BG_CARD,
        Some((BORDER_CARD, 1.0)),
    );
    canvas.fill_hline(
        scale(32, dpi) as usize,
        scale(236, dpi) as usize,
        scale(416, dpi) as usize,
        DIVIDER,
    );

    canvas.blit_to_hdc(hdc, 0, 0);

    // Header title + status badge text.
    draw_text_in_rect(
        hdc,
        font_title,
        "Copy++",
        TEXT_PRIMARY,
        RECT {
            left: scale(16, dpi),
            top: scale(12, dpi),
            right: scale(96, dpi),
            bottom: scale(44, dpi),
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text_in_rect(
        hdc,
        font_small,
        badge_text,
        badge_fg,
        RECT {
            left: scale(118, dpi),
            top: scale(17, dpi),
            right: scale(170, dpi),
            bottom: scale(41, dpi),
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // Section titles.
    draw_text_in_rect(
        hdc,
        font_section,
        "文本处理",
        TEXT_SECONDARY,
        RECT {
            left: scale(32, dpi),
            top: scale(64, dpi),
            right: scale(200, dpi),
            bottom: scale(92, dpi),
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text_in_rect(
        hdc,
        font_section,
        "自动翻译",
        TEXT_SECONDARY,
        RECT {
            left: scale(32, dpi),
            top: scale(202, dpi),
            right: scale(200, dpi),
            bottom: scale(230, dpi),
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // Translate combo labels (drawn directly onto card background).
    draw_text_in_rect(
        hdc,
        font_small,
        "引擎",
        TEXT_SECONDARY,
        RECT {
            left: scale(32, dpi),
            top: scale(248, dpi),
            right: scale(64, dpi),
            bottom: scale(272, dpi),
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text_in_rect(
        hdc,
        font_small,
        "从",
        TEXT_SECONDARY,
        RECT {
            left: scale(180, dpi),
            top: scale(248, dpi),
            right: scale(200, dpi),
            bottom: scale(272, dpi),
        },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text_in_rect(
        hdc,
        font_small,
        "→",
        TEXT_SECONDARY,
        RECT {
            left: scale(314, dpi),
            top: scale(248, dpi),
            right: scale(336, dpi),
            bottom: scale(272, dpi),
        },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    // Bottom-right hint text (never clipped).
    draw_text_in_rect(
        hdc,
        font_small,
        "关闭窗口最小化至托盘",
        TEXT_SECONDARY,
        RECT {
            left: scale(268, dpi),
            top: scale(350, dpi),
            right: scale(464, dpi),
            bottom: scale(378, dpi),
        },
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );

    unsafe {
        EndPaint(hwnd, &ps);
    }
}

fn handle_double_copy() {
    let (hwnd, enabled, cfg) = with_state(|s| {
        sync_combos_from_ui(s);
        (
            s.main_hwnd,
            s.global_enabled && s.config.shortcut_enabled,
            s.config.clone(),
        )
    });
    if !enabled {
        return;
    }

    // Brief delay so the source application finishes writing to clipboard.
    thread::sleep(Duration::from_millis(180));

    let Some(raw_text) = clipboard::get_text(hwnd) else {
        return;
    };

    let processed = process_text(
        &raw_text,
        ProcessOptions {
            merge_lines: cfg.merge_lines,
            remove_spaces: cfg.remove_spaces,
            full_to_half: cfg.full_to_half,
            remain_chinese: cfg.remain_chinese,
            remain_english: cfg.remain_english,
        },
    );

    if !cfg.translate {
        clipboard::set_text(hwnd, &processed);
        return;
    }

    // DeepL opens browser directly.
    if cfg.engine_index == 2 {
        let url = deepl_url(&processed, cfg.from_lang_name(), cfg.to_lang_name());
        open_url(&url);
        clipboard::set_text(hwnd, &processed);
        return;
    }

    // Keep original (cleaned) text immediately if requested.
    if cfg.copy_original {
        clipboard::set_text(hwnd, &processed);
    }

    let target_hwnd = hwnd as isize;
    let from = cfg.from_lang_name();
    let to = cfg.to_lang_name();
    let engine = cfg.engine_index;
    let app_id = cfg.baidu_app_id;
    let secret = cfg.baidu_secret_key;
    let copy_to_clipboard = !cfg.copy_original;
    let show_popup = cfg.show_popup;
    let reuse_single = !cfg.many_popups;

    // Run HTTP request on a background thread so the Win32 UI never freezes.
    thread::spawn(move || {
        let translated = match engine {
            0 => google_translate(&processed, from, to),
            1 => baidu_translate(&processed, from, to, &app_id, &secret),
            _ => Ok(processed.clone()),
        };

        let result_text = match translated {
            Ok(t) => t,
            Err(err) => err,
        };

        let payload = Box::new(TransResultPayload {
            text: result_text,
            copy_to_clipboard,
            show_popup,
            reuse_single,
        });
        unsafe {
            PostMessageW(
                target_hwnd as HWND,
                WM_APP_TRANS_DONE,
                0,
                Box::into_raw(payload) as LPARAM,
            );
        }
    });
}

fn handle_draw_item(dis: &DRAWITEMSTRUCT) -> bool {
    let (dpi, font_body, cfg) = with_state(|s| (s.dpi, s.font_body, s.config.clone()));
    match dis.CtlID as isize {
        ID_BTN_MANUAL => draw_modern_button_item(dis, "手动处理", ButtonStyle::Primary, BG_WINDOW, font_body, dpi),
        ID_BTN_REMAIN => draw_modern_button_item(dis, "保留换行设置", ButtonStyle::Secondary, BG_CARD, font_body, dpi),
        ID_BTN_KEY => draw_modern_button_item(dis, "百度 Key 设置", ButtonStyle::Secondary, BG_WINDOW, font_body, dpi),
        ID_CHK_SHORTCUT => draw_toggle_item(dis, "Ctrl+C+C 触发", cfg.shortcut_enabled, BG_CARD, font_body, dpi, true),
        ID_CHK_MERGE => draw_toggle_item(dis, "合并换行", cfg.merge_lines, BG_CARD, font_body, dpi, false),
        ID_CHK_SPACE => draw_toggle_item(dis, "去除空格", cfg.remove_spaces, BG_CARD, font_body, dpi, false),
        ID_CHK_WIDTH => draw_toggle_item(dis, "全角转半角", cfg.full_to_half, BG_CARD, font_body, dpi, false),
        ID_CHK_TRANS => draw_toggle_item(dis, "开启翻译", cfg.translate, BG_CARD, font_body, dpi, true),
        ID_CHK_POPUP => draw_toggle_item(dis, "翻译弹窗", cfg.show_popup, BG_CARD, font_body, dpi, false),
        ID_CHK_MANY => draw_toggle_item(dis, "多个弹窗", cfg.many_popups, BG_CARD, font_body, dpi, false),
        ID_CHK_COPY_ORIG => draw_toggle_item(dis, "复制原文", cfg.copy_original, BG_CARD, font_body, dpi, false),
        ID_CHK_AUTOSTART => draw_toggle_item(dis, "开机启动", cfg.auto_start, BG_WINDOW, font_body, dpi, false),
        _ => return false,
    }
    true
}

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_main_window(hwnd);
            0
        }
        WM_DRAWITEM => {
            if lparam != 0 && handle_draw_item(&*(lparam as *const DRAWITEMSTRUCT)) {
                1
            } else {
                0
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as windows_sys::Win32::Graphics::Gdi::HDC;
            SetBkColor(hdc, BG_CARD.to_colorref());
            SetTextColor(hdc, TEXT_PRIMARY.to_colorref());
            with_state(|s| s.brush_card as LRESULT)
        }
        WM_APP_DOUBLE_COPY => {
            handle_double_copy();
            0
        }
        WM_APP_TRANS_DONE => {
            if lparam != 0 {
                let payload = Box::from_raw(lparam as *mut TransResultPayload);
                if payload.copy_to_clipboard {
                    clipboard::set_text(hwnd, &payload.text);
                }
                if payload.show_popup {
                    windows_ui::show_translate_popup(&payload.text, payload.reuse_single);
                }
            }
            0
        }
        WM_TRAYICON => {
            match lparam as u32 {
                WM_LBUTTONUP => {
                    ShowWindow(hwnd, SW_SHOW);
                    SetForegroundWindow(hwnd);
                }
                WM_RBUTTONUP => {
                    let enabled = with_state(|s| s.global_enabled);
                    show_context_menu(hwnd, enabled);
                }
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xffff) as usize;
            let code = ((wparam >> 16) & 0xffff) as u32;

            match id {
                ID_TRAY_SHOW => {
                    ShowWindow(hwnd, SW_SHOW);
                    SetForegroundWindow(hwnd);
                    return 0;
                }
                ID_TRAY_ENABLE => {
                    with_state(|s| s.global_enabled = true);
                    invalidate(hwnd);
                    return 0;
                }
                ID_TRAY_DISABLE => {
                    with_state(|s| s.global_enabled = false);
                    invalidate(hwnd);
                    return 0;
                }
                ID_TRAY_EXIT => {
                    with_state(|s| {
                        sync_combos_from_ui(s);
                        let _ = s.config.save();
                    });
                    DestroyWindow(hwnd);
                    return 0;
                }
                _ => {}
            }

            match id as isize {
                ID_BTN_MANUAL => windows_ui::show_manual_window(),
                ID_BTN_KEY => windows_ui::show_key_input_dialog(),
                ID_BTN_REMAIN => windows_ui::show_remain_original_dialog(),
                ID_CHK_SHORTCUT => with_state(|s| {
                    s.config.shortcut_enabled = !s.config.shortcut_enabled;
                    invalidate(s.chk_shortcut);
                    let _ = s.config.save();
                }),
                ID_CHK_MERGE => with_state(|s| {
                    s.config.merge_lines = !s.config.merge_lines;
                    invalidate(s.chk_merge);
                    let _ = s.config.save();
                }),
                ID_CHK_SPACE => with_state(|s| {
                    s.config.remove_spaces = !s.config.remove_spaces;
                    invalidate(s.chk_space);
                    let _ = s.config.save();
                }),
                ID_CHK_WIDTH => with_state(|s| {
                    s.config.full_to_half = !s.config.full_to_half;
                    invalidate(s.chk_width);
                    let _ = s.config.save();
                }),
                ID_CHK_TRANS => with_state(|s| {
                    s.config.translate = !s.config.translate;
                    invalidate(s.chk_trans);
                    update_translate_controls_enabled(s);
                    let _ = s.config.save();
                }),
                ID_CHK_POPUP => with_state(|s| {
                    s.config.show_popup = !s.config.show_popup;
                    invalidate(s.chk_popup);
                    let _ = s.config.save();
                }),
                ID_CHK_MANY => with_state(|s| {
                    s.config.many_popups = !s.config.many_popups;
                    invalidate(s.chk_many);
                    let _ = s.config.save();
                }),
                ID_CHK_COPY_ORIG => with_state(|s| {
                    s.config.copy_original = !s.config.copy_original;
                    invalidate(s.chk_copy_orig);
                    let _ = s.config.save();
                }),
                ID_CHK_AUTOSTART => with_state(|s| {
                    s.config.auto_start = !s.config.auto_start;
                    invalidate(s.chk_autostart);
                    autostart::set_autostart(s.config.auto_start);
                    let _ = s.config.save();
                }),
                ID_CMB_FROM | ID_CMB_TO | ID_CMB_ENGINE if code == CBN_SELCHANGE => {
                    with_state(|s| {
                        sync_combos_from_ui(s);
                        let _ = s.config.save();
                    });
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            show_balloon(hwnd, "Copy++", "已最小化至系统托盘，右键图标可退出");
            0
        }
        WM_DESTROY => {
            hook::uninstall();
            remove_tray_icon(hwnd);
            with_state(|s| {
                sync_combos_from_ui(s);
                let _ = s.config.save();
                for f in [
                    &mut s.font_title,
                    &mut s.font_section,
                    &mut s.font_body,
                    &mut s.font_small,
                ] {
                    if !f.is_null() {
                        DeleteObject(*f as _);
                        *f = ptr::null_mut();
                    }
                }
                for b in [&mut s.brush_bg, &mut s.brush_card] {
                    if !b.is_null() {
                        DeleteObject(*b as _);
                        *b = ptr::null_mut();
                    }
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() {
    init_common_controls();

    let is_autostart = std::env::args().any(|a| a.eq_ignore_ascii_case("/AutoStart"));
    let cfg = AppConfig::load();

    let inst = unsafe { GetModuleHandleW(ptr::null()) };
    let cls_icon = load_app_icon(inst, 32);
    let tray_icon = load_tray_icon(inst);
    let cls = to_wide(MAIN_CLASS);

    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(main_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: cls_icon,
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: cls.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let title = to_wide("Copy++");
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            MAIN_CLIENT_W,
            MAIN_CLIENT_H,
            ptr::null_mut(),
            ptr::null_mut(),
            inst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    let dpi = get_window_dpi(hwnd);
    apply_fluent_chrome(hwnd);
    set_window_icons(hwnd, inst, dpi);
    center_window(hwnd, scale(MAIN_CLIENT_W, dpi), scale(MAIN_CLIENT_H, dpi), style, 0);

    let font_title = create_ui_font(-scale(18, dpi), true);
    let font_section = create_ui_font(-scale(13, dpi), true);
    let font_body = create_ui_font(-scale(14, dpi), false);
    let font_small = create_ui_font(-scale(12, dpi), false);
    let brush_bg = unsafe { CreateSolidBrush(BG_WINDOW.to_colorref()) };
    let brush_card = unsafe { CreateSolidBrush(BG_CARD.to_colorref()) };

    // Header primary action button.
    create_owner_draw_button(
        hwnd,
        inst,
        ID_BTN_MANUAL,
        "手动处理",
        scale(368, dpi),
        scale(13, dpi),
        scale(96, dpi),
        scale(32, dpi),
        font_body,
    );

    // Card 1: 文本处理 controls.
    let chk_shortcut = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_SHORTCUT,
        "Ctrl+C+C 触发",
        scale(292, dpi),
        scale(66, dpi),
        scale(156, dpi),
        scale(26, dpi),
        font_body,
    );
    let chk_merge = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_MERGE,
        "合并换行",
        scale(32, dpi),
        scale(108, dpi),
        scale(180, dpi),
        scale(28, dpi),
        font_body,
    );
    let chk_space = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_SPACE,
        "去除空格",
        scale(240, dpi),
        scale(108, dpi),
        scale(180, dpi),
        scale(28, dpi),
        font_body,
    );
    let chk_width = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_WIDTH,
        "全角转半角",
        scale(32, dpi),
        scale(144, dpi),
        scale(180, dpi),
        scale(28, dpi),
        font_body,
    );
    create_owner_draw_button(
        hwnd,
        inst,
        ID_BTN_REMAIN,
        "保留换行设置",
        scale(240, dpi),
        scale(144, dpi),
        scale(122, dpi),
        scale(28, dpi),
        font_body,
    );

    // Card 2: 自动翻译 controls.
    let chk_trans = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_TRANS,
        "开启翻译",
        scale(328, dpi),
        scale(204, dpi),
        scale(120, dpi),
        scale(26, dpi),
        font_body,
    );
    let cmb_engine = create_combobox(
        hwnd,
        inst,
        ID_CMB_ENGINE,
        ENGINES,
        cfg.engine_index,
        scale(66, dpi),
        scale(248, dpi),
        scale(104, dpi),
        scale(160, dpi),
        font_body,
    );
    let cmb_from = create_combobox(
        hwnd,
        inst,
        ID_CMB_FROM,
        LANGUAGES_FROM,
        cfg.from_index,
        scale(202, dpi),
        scale(248, dpi),
        scale(108, dpi),
        scale(220, dpi),
        font_body,
    );
    let cmb_to = create_combobox(
        hwnd,
        inst,
        ID_CMB_TO,
        LANGUAGES_TO,
        cfg.to_index,
        scale(338, dpi),
        scale(248, dpi),
        scale(110, dpi),
        scale(220, dpi),
        font_body,
    );
    let chk_popup = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_POPUP,
        "翻译弹窗",
        scale(32, dpi),
        scale(292, dpi),
        scale(128, dpi),
        scale(28, dpi),
        font_body,
    );
    let chk_many = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_MANY,
        "多个弹窗",
        scale(176, dpi),
        scale(292, dpi),
        scale(128, dpi),
        scale(28, dpi),
        font_body,
    );
    let chk_copy_orig = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_COPY_ORIG,
        "复制原文",
        scale(320, dpi),
        scale(292, dpi),
        scale(128, dpi),
        scale(28, dpi),
        font_body,
    );

    // Bottom utility bar.
    let chk_autostart = create_owner_draw_button(
        hwnd,
        inst,
        ID_CHK_AUTOSTART,
        "开机启动",
        scale(16, dpi),
        scale(350, dpi),
        scale(114, dpi),
        scale(28, dpi),
        font_body,
    );
    create_owner_draw_button(
        hwnd,
        inst,
        ID_BTN_KEY,
        "百度 Key 设置",
        scale(142, dpi),
        scale(350, dpi),
        scale(118, dpi),
        scale(28, dpi),
        font_body,
    );

    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.inst = inst;
        st.main_hwnd = hwnd;
        st.dpi = dpi;
        st.font_title = font_title;
        st.font_section = font_section;
        st.font_body = font_body;
        st.font_small = font_small;
        st.brush_bg = brush_bg;
        st.brush_card = brush_card;
        st.config = cfg;
        st.global_enabled = true;
        st.chk_shortcut = chk_shortcut;
        st.chk_merge = chk_merge;
        st.chk_space = chk_space;
        st.chk_width = chk_width;
        st.chk_trans = chk_trans;
        st.chk_many = chk_many;
        st.chk_autostart = chk_autostart;
        st.chk_popup = chk_popup;
        st.chk_copy_orig = chk_copy_orig;
        st.cmb_from = cmb_from;
        st.cmb_to = cmb_to;
        st.cmb_engine = cmb_engine;
        update_translate_controls_enabled(&st);
    });

    add_tray_icon(hwnd, tray_icon);
    hook::install(hwnd);

    if !is_autostart {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
        }
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
