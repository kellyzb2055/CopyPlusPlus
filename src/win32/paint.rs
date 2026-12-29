use std::ptr;
use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetDeviceCaps,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC,
    LOGPIXELSX, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, GetSystemMetrics, LoadIconW, LoadImageW, SendMessageW, SetWindowPos, HICON,
    ICON_BIG, ICON_SMALL, IDI_APPLICATION, IMAGE_ICON, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOZORDER, WM_SETICON,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Win32 COLORREF byte layout: 0x00BBGGRR.
    #[inline]
    pub const fn to_colorref(self) -> COLORREF {
        (self.0 as u32) | ((self.1 as u32) << 8) | ((self.2 as u32) << 16)
    }

    /// 32-bit DIB little-endian BGRA pixel layout: [B, G, R, A].
    #[inline]
    pub const fn to_bgra(self) -> u32 {
        (self.2 as u32) | ((self.1 as u32) << 8) | ((self.0 as u32) << 16) | 0xFF00_0000
    }
}

// --- Fluent Light Palette ---
pub const BG_WINDOW: Rgb = Rgb(0xF3, 0xF6, 0xFA);
pub const BG_CARD: Rgb = Rgb(0xFF, 0xFF, 0xFF);
pub const BORDER_CARD: Rgb = Rgb(0xE2, 0xE8, 0xF0);
pub const DIVIDER: Rgb = Rgb(0xF1, 0xF5, 0xF9);

pub const TEXT_PRIMARY: Rgb = Rgb(0x0F, 0x17, 0x2A);
pub const TEXT_SECONDARY: Rgb = Rgb(0x64, 0x74, 0x8B);
pub const TEXT_DISABLED: Rgb = Rgb(0x94, 0xA3, 0xB8);

pub const ACCENT: Rgb = Rgb(0x25, 0x63, 0xEB);
pub const ACCENT_HOVER: Rgb = Rgb(0x1D, 0x4E, 0xD8);
pub const ACCENT_PRESSED: Rgb = Rgb(0x1E, 0x40, 0xAF);
pub const ACCENT_SOFT_BG: Rgb = Rgb(0xEF, 0xF6, 0xFF);
pub const ACCENT_SOFT_BORDER: Rgb = Rgb(0xBF, 0xDB, 0xFE);

pub const SUCCESS_GREEN: Rgb = Rgb(0x10, 0xB9, 0x81);
pub const SUCCESS_SOFT_BG: Rgb = Rgb(0xEC, 0xFD, 0xF5);
pub const SUCCESS_SOFT_BORDER: Rgb = Rgb(0xA7, 0xF3, 0xD0);
pub const SUCCESS_TEXT: Rgb = Rgb(0x04, 0x78, 0x57);

pub const PAUSED_GRAY: Rgb = Rgb(0x94, 0xA3, 0xB8);
pub const PAUSED_SOFT_BG: Rgb = Rgb(0xF1, 0xF5, 0xF9);
pub const PAUSED_SOFT_BORDER: Rgb = Rgb(0xCB, 0xD5, 0xE1);

pub const BTN_SEC_BG: Rgb = Rgb(0xFF, 0xFF, 0xFF);
pub const BTN_SEC_HOVER: Rgb = Rgb(0xF1, 0xF5, 0xF9);
pub const BTN_SEC_PRESSED: Rgb = Rgb(0xE2, 0xE8, 0xF0);
pub const BTN_SEC_BORDER: Rgb = Rgb(0xCB, 0xD5, 0xE1);

pub const TOGGLE_OFF: Rgb = Rgb(0xCB, 0xD5, 0xE1);
pub const TOGGLE_OFF_HOVER: Rgb = Rgb(0x94, 0xA3, 0xB8);
pub const TOGGLE_DISABLED: Rgb = Rgb(0xE2, 0xE8, 0xF0);
pub const TOGGLE_ON_DISABLED: Rgb = Rgb(0x93, 0xC5, 0xFD);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    ActiveSecondary,
}

impl ButtonStyle {
    pub fn text_color(self, disabled: bool) -> Rgb {
        if disabled {
            return TEXT_DISABLED;
        }
        match self {
            ButtonStyle::Primary => Rgb(0xFF, 0xFF, 0xFF),
            ButtonStyle::Secondary => TEXT_PRIMARY,
            ButtonStyle::ActiveSecondary => ACCENT,
        }
    }
}

/// Software anti-aliased BGRA32 canvas for crisp rounded cards, pills, and toggles.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: usize, height: usize, bg: Rgb) -> Self {
        Self {
            width,
            height,
            pixels: vec![bg.to_bgra(); width.saturating_mul(height)],
        }
    }

    #[inline]
    fn blend_px(&mut self, x: usize, y: usize, color: Rgb, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let idx = y * self.width + x;
        if alpha >= 0.999 {
            self.pixels[idx] = color.to_bgra();
            return;
        }
        let dst = self.pixels[idx];
        let db = (dst & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let dr = ((dst >> 16) & 0xFF) as f32;
        let inv = 1.0 - alpha;
        let r = (color.0 as f32 * alpha + dr * inv).round().clamp(0.0, 255.0) as u32;
        let g = (color.1 as f32 * alpha + dg * inv).round().clamp(0.0, 255.0) as u32;
        let b = (color.2 as f32 * alpha + db * inv).round().clamp(0.0, 255.0) as u32;
        self.pixels[idx] = b | (g << 8) | (r << 16) | 0xFF00_0000;
    }

    /// Anti-aliased rounded rectangle using analytical rounded-box SDF.
    pub fn fill_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Rgb,
        border: Option<(Rgb, f32)>,
    ) {
        if w <= 0.0 || h <= 0.0 || self.width == 0 || self.height == 0 {
            return;
        }
        let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
        let hx = w * 0.5;
        let hy = h * 0.5;
        let cx = x + hx;
        let cy = y + hy;

        let x0 = (x - 1.5).floor().max(0.0) as usize;
        let y0 = (y - 1.5).floor().max(0.0) as usize;
        let x1 = (x + w + 1.5).ceil().min(self.width as f32) as usize;
        let y1 = (y + h + 1.5).ceil().min(self.height as f32) as usize;

        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy).abs() - (hy - r);
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - (hx - r);
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                let outer_cov = (0.5 - dist).clamp(0.0, 1.0);
                if outer_cov <= 0.0 {
                    continue;
                }
                if let Some((bcol, bw)) = border {
                    let inner_cov = (0.5 - (dist + bw)).clamp(0.0, 1.0);
                    self.blend_px(px, py, bcol, outer_cov);
                    if inner_cov > 0.0 {
                        self.blend_px(px, py, fill, inner_cov);
                    }
                } else {
                    self.blend_px(px, py, fill, outer_cov);
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb) {
        self.fill_circle_alpha(cx, cy, radius, color, 1.0);
    }

    pub fn fill_circle_alpha(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb, alpha: f32) {
        if radius <= 0.0 || alpha <= 0.0 || self.width == 0 || self.height == 0 {
            return;
        }
        let x0 = (cx - radius - 1.5).floor().max(0.0) as usize;
        let y0 = (cy - radius - 1.5).floor().max(0.0) as usize;
        let x1 = (cx + radius + 1.5).ceil().min(self.width as f32) as usize;
        let y1 = (cy + radius + 1.5).ceil().min(self.height as f32) as usize;

        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let dist = dx.hypot(dy) - radius;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, color, cov * alpha);
                }
            }
        }
    }

    pub fn fill_hline(&mut self, x: usize, y: usize, w: usize, color: Rgb) {
        if y >= self.height || x >= self.width {
            return;
        }
        let end = x.saturating_add(w).min(self.width);
        let px = color.to_bgra();
        let row_start = y * self.width;
        for i in x..end {
            self.pixels[row_start + i] = px;
        }
    }

    pub fn draw_toggle_switch(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        on: bool,
        hovered: bool,
        disabled: bool,
    ) {
        let radius = h * 0.5;
        let (track_fill, border) = if disabled {
            if on {
                (TOGGLE_ON_DISABLED, None)
            } else {
                (TOGGLE_DISABLED, Some((BTN_SEC_BORDER, 1.0)))
            }
        } else if on {
            (if hovered { ACCENT_HOVER } else { ACCENT }, None)
        } else {
            (
                if hovered { TOGGLE_OFF_HOVER } else { TOGGLE_OFF },
                Some((if hovered { TEXT_SECONDARY } else { TOGGLE_OFF }, 0.8)),
            )
        };

        self.fill_rounded_rect(x, y, w, h, radius, track_fill, border);

        let pad = (h * 0.14).max(2.0);
        let knob_r = (h * 0.5 - pad).max(2.0);
        let knob_cx = if on { x + w - pad - knob_r } else { x + pad + knob_r };
        let knob_cy = y + h * 0.5;

        if !disabled {
            self.fill_circle_alpha(knob_cx, knob_cy + 0.8, knob_r + 0.4, Rgb(0x0F, 0x17, 0x2A), 0.18);
        }
        let knob_color = if disabled {
            Rgb(0xF8, 0xFA, 0xFC)
        } else {
            Rgb(0xFF, 0xFF, 0xFF)
        };
        self.fill_circle(knob_cx, knob_cy, knob_r, knob_color);
    }

    pub fn draw_button_bg(
        &mut self,
        w: f32,
        h: f32,
        radius: f32,
        style: ButtonStyle,
        hovered: bool,
        pressed: bool,
        disabled: bool,
    ) {
        let (fill, border) = if disabled {
            (Rgb(0xF1, 0xF5, 0xF9), Some((BORDER_CARD, 1.0)))
        } else {
            match style {
                ButtonStyle::Primary => {
                    let c = if pressed {
                        ACCENT_PRESSED
                    } else if hovered {
                        ACCENT_HOVER
                    } else {
                        ACCENT
                    };
                    (c, None)
                }
                ButtonStyle::Secondary => {
                    let c = if pressed {
                        BTN_SEC_PRESSED
                    } else if hovered {
                        BTN_SEC_HOVER
                    } else {
                        BTN_SEC_BG
                    };
                    (c, Some((BTN_SEC_BORDER, 1.0)))
                }
                ButtonStyle::ActiveSecondary => {
                    let c = if pressed {
                        Rgb(0xDB, 0xEA, 0xFE)
                    } else if hovered {
                        Rgb(0xE0, 0xF2, 0xFE)
                    } else {
                        ACCENT_SOFT_BG
                    };
                    (c, Some((ACCENT_SOFT_BORDER, 1.0)))
                }
            }
        };
        self.fill_rounded_rect(0.5, 0.5, w - 1.0, h - 1.0, radius, fill, border);
    }

    /// Blits the canvas to `hdc` using a top-down 32-bit DIB section (zero GDI leaks).
    pub fn blit_to_hdc(&self, hdc: HDC, x: i32, y: i32) {
        if self.width == 0 || self.height == 0 || hdc.is_null() {
            return;
        }
        unsafe {
            let mem_dc = CreateCompatibleDC(hdc);
            if mem_dc.is_null() {
                return;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.width as i32,
                    biHeight: -(self.height as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed(); 1],
            };
            let mut bits: *mut core::ffi::c_void = ptr::null_mut();
            let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if !dib.is_null() && !bits.is_null() {
                ptr::copy_nonoverlapping(
                    self.pixels.as_ptr(),
                    bits as *mut u32,
                    self.pixels.len(),
                );
                let old = SelectObject(mem_dc, dib as _);
                BitBlt(
                    hdc,
                    x,
                    y,
                    self.width as i32,
                    self.height as i32,
                    mem_dc,
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(mem_dc, old);
                DeleteObject(dib as _);
            } else if !dib.is_null() {
                DeleteObject(dib as _);
            }
            DeleteDC(mem_dc);
        }
    }
}

// --- DPI, Chrome, Icon & Window Positioning Helpers ---

pub fn get_window_dpi(hwnd: HWND) -> u32 {
    type GetDpiForWindowFn = unsafe extern "system" fn(HWND) -> u32;
    unsafe {
        let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if !user32.is_null() {
            if let Some(proc) = GetProcAddress(user32, b"GetDpiForWindow\0".as_ptr()) {
                let f: GetDpiForWindowFn = std::mem::transmute(proc);
                let dpi = f(hwnd);
                if dpi > 0 {
                    return dpi;
                }
            }
        }
        let hdc = GetDC(hwnd);
        if !hdc.is_null() {
            let dpi = GetDeviceCaps(hdc, LOGPIXELSX as i32);
            ReleaseDC(hwnd, hdc);
            if dpi > 0 {
                return dpi as u32;
            }
        }
    }
    96
}

#[inline]
pub fn scale(dp: i32, dpi: u32) -> i32 {
    (dp * dpi as i32 + 48) / 96
}

/// Applies Windows 11 rounded corners and matching Fluent title bar colors (graceful no-op on Win10).
pub fn apply_fluent_chrome(hwnd: HWND) {
    unsafe {
        let caption: COLORREF = BG_WINDOW.to_colorref();
        let text: COLORREF = TEXT_PRIMARY.to_colorref();
        let corner: i32 = DWMWCP_ROUND;

        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            &caption as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR as u32,
            &text as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Loads embedded icon resource ID 1 at the requested pixel size, falling back to system default.
pub fn load_app_icon(inst: HINSTANCE, size: i32) -> HICON {
    unsafe {
        let handle = LoadImageW(inst, 1usize as *const u16, IMAGE_ICON, size, size, 0);
        if !handle.is_null() {
            return handle as HICON;
        }
        LoadIconW(ptr::null_mut(), IDI_APPLICATION)
    }
}

pub fn set_window_icons(hwnd: HWND, inst: HINSTANCE, dpi: u32) {
    let big = load_app_icon(inst, scale(32, dpi));
    let small = load_app_icon(inst, scale(16, dpi));
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small as isize);
    }
}

/// Sizes `hwnd` so its client area matches `client_w × client_h` and centers it on the primary screen.
pub fn center_window(hwnd: HWND, client_w: i32, client_h: i32, style: u32, ex_style: u32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    unsafe {
        AdjustWindowRectEx(&mut rc, style, 0, ex_style);
        let win_w = rc.right - rc.left;
        let win_h = rc.bottom - rc.top;
        let scr_w = GetSystemMetrics(SM_CXSCREEN);
        let scr_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((scr_w - win_w) / 2).max(0);
        let y = ((scr_h - win_h) / 2).max(0);
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            x,
            y,
            win_w,
            win_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_byte_order_conversions() {
        let c = Rgb(0x12, 0x34, 0x56);
        assert_eq!(c.to_colorref(), 0x0056_3412);
        assert_eq!(c.to_bgra(), 0xFF12_3456);
    }
}
