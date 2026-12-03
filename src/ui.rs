use std::cell::RefCell;
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, FrameRect,
    InvalidateRect, RoundRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, StretchDIBits,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DT_CENTER, DT_LEFT, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, HBRUSH,
    HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
    VARIABLE_PITCH,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, GetWindowLongPtrW, GetWindowTextW, IsDialogMessageW, KillTimer,
    LoadCursorW, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, BM_GETCHECK, BM_SETCHECK,
    BN_CLICKED, BS_AUTOCHECKBOX, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
    CBN_SELCHANGE, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, EN_CHANGE, ES_AUTOHSCROLL,
    ES_CENTER, ES_NUMBER, GWLP_USERDATA, IDC_ARROW, MSG, PBT_APMRESUMEAUTOMATIC,
    PBT_APMRESUMESUSPEND, SW_HIDE, SW_RESTORE, SW_SHOW, WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE,
    WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETFONT, WM_TIMER, WNDCLASSW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::autostart;
use crate::color::{hsv_to_rgb, rgb_to_hsv, ColorOrder, Hsv, Rgb};
use crate::config::{AppConfig, MAX_LEDS_PER_CHANNEL};
use crate::hid::HidController;
use crate::tray::{
    create_color_icon, show_context_menu, TrayIcon, IDM_EXIT, IDM_OPEN, IDM_PRESET_BASE,
    IDM_TOGGLE_LEDS, WM_TRAYICON,
};

pub const WINDOW_CLASS: &str = "SmartRGBMainWindow";

const CLIENT_W: i32 = 380;
const CLIENT_H: i32 = 516;

// Control IDs
const IDC_SYNC_CHECK: usize = 101;
const IDC_HEX_EDIT: usize = 102;
const IDC_ARGB1_LEDS: usize = 103;
const IDC_ARGB2_LEDS: usize = 104;
const IDC_ORDER_COMBO: usize = 105;
const IDC_AUTOSTART_CHECK: usize = 106;

const TIMER_RESUME: usize = 1;
const DRAG_THROTTLE: Duration = Duration::from_millis(33);

// Colors (Win32 COLORREF = 0x00BBGGRR)
const COL_BG: COLORREF = 0x00201A1A;
const COL_SURFACE: COLORREF = 0x002E2726;
const COL_SURFACE_ACTIVE: COLORREF = 0x00443A38;
const COL_BORDER: COLORREF = 0x00453E3D;
const COL_TEXT: COLORREF = 0x00F2EEF0;
const COL_MUTED: COLORREF = 0x00A69A98;
const COL_ACCENT: COLORREF = 0x00DE9B00; // #009BDE
const COL_GREEN: COLORREF = 0x006CE044;
const COL_RED: COLORREF = 0x00584CE8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Argb1,
    Argb2,
    Zones12v,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    None,
    SvSquare,
    HueBar,
    Brightness,
}

struct Layout {
    dpi: i32,
    status_rect: RECT,
    reconnect_btn: RECT,
    tabs: [RECT; 3],
    sv_rect: RECT,
    hue_rect: RECT,
    preview_rect: RECT,
    power_btn: RECT,
    presets: [RECT; 8],
    bright_rect: RECT,
    bright_label: RECT,
    footer_labels: [RECT; 3],
}

impl Layout {
    fn new(dpi: i32) -> Self {
        let s = |v: i32| (v * dpi + 48) / 96;
        let r = |x: i32, y: i32, w: i32, h: i32| RECT {
            left: s(x),
            top: s(y),
            right: s(x + w),
            bottom: s(y + h),
        };

        let mut presets = [RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        }; 8];
        for i in 0..8 {
            presets[i] = r(16 + (i as i32) * 44, 344, 36, 28);
        }

        Self {
            dpi,
            status_rect: r(16, 12, 248, 28),
            reconnect_btn: r(272, 12, 92, 28),
            tabs: [r(16, 80, 110, 28), r(135, 80, 110, 28), r(254, 80, 110, 28)],
            sv_rect: r(16, 118, 306, 170),
            hue_rect: r(332, 118, 32, 170),
            preview_rect: r(16, 300, 36, 28),
            power_btn: r(240, 300, 124, 28),
            presets,
            bright_rect: r(16, 392, 294, 22),
            bright_label: r(316, 390, 48, 24),
            footer_labels: [r(16, 428, 56, 22), r(126, 428, 56, 22), r(238, 428, 52, 22)],
        }
    }

    fn scale(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }
}

struct AppState {
    hwnd: HWND,
    cfg: AppConfig,
    hid: Option<HidController>,
    status_text: String,
    connected: bool,
    active_tab: ActiveTab,
    hsv: Hsv,
    drag: DragTarget,
    last_hw_send: Instant,
    suppress_edit_events: bool,
    resume_retries_left: u8,
    tray: Option<TrayIcon>,
    layout: Layout,
    font_regular: HFONT,
    font_bold: HFONT,
    brush_bg: HBRUSH,
    brush_surface: HBRUSH,
    // Child handles
    h_sync: HWND,
    h_hex: HWND,
    h_argb1_leds: HWND,
    h_argb2_leds: HWND,
    h_order: HWND,
    h_autostart: HWND,
}

impl AppState {
    fn current_color(&self) -> Rgb {
        if self.cfg.synced {
            self.cfg.global_color
        } else {
            match self.active_tab {
                ActiveTab::Argb1 => self.cfg.argb1_color,
                ActiveTab::Argb2 => self.cfg.argb2_color,
                ActiveTab::Zones12v => self.cfg.zones_12v_color,
            }
        }
    }

    fn set_current_color(&mut self, c: Rgb) {
        if self.cfg.synced {
            self.cfg.global_color = c;
            self.cfg.argb1_color = c;
            self.cfg.argb2_color = c;
            self.cfg.zones_12v_color = c;
        } else {
            match self.active_tab {
                ActiveTab::Argb1 => self.cfg.argb1_color = c,
                ActiveTab::Argb2 => self.cfg.argb2_color = c,
                ActiveTab::Zones12v => self.cfg.zones_12v_color = c,
            }
        }
    }

    fn connect_hid(&mut self) {
        // Drop any stale pre-sleep/broken handle BEFORE enumerating/re-opening
        self.hid = None;
        match HidController::open() {
            Ok(ctrl) => {
                self.status_text = if let Some(info) = ctrl.device_info() {
                    format!("Conectado — IT5701 v{}", info.firmware)
                } else {
                    "Conectado — Gigabyte IT5701".to_string()
                };
                self.connected = true;
                self.hid = Some(ctrl);
            }
            Err(_) => {
                self.status_text = "Desconectado (feche o SignalRGB)".to_string();
                self.connected = false;
                self.hid = None;
            }
        }
    }

    fn apply_hardware(&mut self, force: bool) {
        let now = Instant::now();
        if !force && now.duration_since(self.last_hw_send) < DRAG_THROTTLE {
            return;
        }
        self.last_hw_send = now;

        if let Some(ref mut ctrl) = self.hid {
            if ctrl.apply(&self.cfg).is_err() {
                self.connected = false;
                self.status_text = "Erro HID — clique em Reconectar".to_string();
                self.hid = None;
            }
        }
    }

    fn prepare_hex_sync(&mut self) -> (HWND, Vec<u16>) {
        self.suppress_edit_events = true;
        (self.h_hex, to_wide(&self.current_color().to_hex()))
    }

    fn update_tray(&mut self) {
        let c = self.current_color();
        let on = self.cfg.leds_on;
        if let Some(ref mut tray) = self.tray {
            tray.update_color(c, on);
        }
    }

    fn commit_change(&mut self) {
        self.apply_hardware(true);
        let _ = self.cfg.save();
        self.update_tray();
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn handle_drag_point(&mut self, x: i32, y: i32) -> Option<(HWND, Vec<u16>)> {
        match self.drag {
            DragTarget::SvSquare => {
                let r = self.layout.sv_rect;
                let s = ((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0.0, 1.0);
                let v = 1.0
                    - ((y - r.top) as f32 / (r.bottom - r.top).max(1) as f32).clamp(0.0, 1.0);
                self.hsv.s = s;
                self.hsv.v = v;
                let rgb = hsv_to_rgb(self.hsv);
                self.cfg.leds_on = true;
                self.set_current_color(rgb);
                let hex = self.prepare_hex_sync();
                self.apply_hardware(false);
                unsafe {
                    InvalidateRect(self.hwnd, null(), 0);
                }
                Some(hex)
            }
            DragTarget::HueBar => {
                let r = self.layout.hue_rect;
                let t = ((y - r.top) as f32 / (r.bottom - r.top).max(1) as f32).clamp(0.0, 1.0);
                self.hsv.h = t * 359.9;
                let rgb = hsv_to_rgb(self.hsv);
                self.cfg.leds_on = true;
                self.set_current_color(rgb);
                let hex = self.prepare_hex_sync();
                self.apply_hardware(false);
                unsafe {
                    InvalidateRect(self.hwnd, null(), 0);
                }
                Some(hex)
            }
            DragTarget::Brightness => {
                let r = self.layout.bright_rect;
                let t = ((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0.0, 1.0);
                self.cfg.brightness = (t * 100.0).round() as u8;
                self.apply_hardware(false);
                unsafe {
                    InvalidateRect(self.hwnd, null(), 0);
                }
                None
            }
            DragTarget::None => None,
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        unsafe {
            if !self.font_regular.is_null() {
                DeleteObject(self.font_regular);
            }
            if !self.font_bold.is_null() {
                DeleteObject(self.font_bold);
            }
            if !self.brush_bg.is_null() {
                DeleteObject(self.brush_bg);
            }
            if !self.brush_surface.is_null() {
                DeleteObject(self.brush_surface);
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn get_window_text_string(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn pt_in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn paint_hsv_square(hdc: HDC, r: &RECT, hue: f32, sat: f32, val: f32) {
    let w = (r.right - r.left).max(1);
    let h = (r.bottom - r.top).max(1);
    let mut pixels = vec![0u32; (w * h) as usize];

    for py in 0..h {
        let v = 1.0 - (py as f32 / (h - 1).max(1) as f32);
        for px in 0..w {
            let s = px as f32 / (w - 1).max(1) as f32;
            let c = hsv_to_rgb(Hsv { h: hue, s, v });
            pixels[(py * w + px) as usize] =
                ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
        }
    }

    unsafe {
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        StretchDIBits(
            hdc,
            r.left,
            r.top,
            w,
            h,
            0,
            0,
            w,
            h,
            pixels.as_ptr() as *const _,
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );

        let border_brush = CreateSolidBrush(COL_BORDER);
        FrameRect(hdc, r, border_brush);
        DeleteObject(border_brush);

        // Selection ring
        let cx = r.left + (sat.clamp(0.0, 1.0) * (w - 1) as f32).round() as i32;
        let cy = r.top + ((1.0 - val.clamp(0.0, 1.0)) * (h - 1) as f32).round() as i32;
        let pen_black = CreatePen(PS_SOLID, 2, 0x00101010);
        let pen_white = CreatePen(PS_SOLID, 2, 0x00FFFFFF);
        let null_brush = windows_sys::Win32::Graphics::Gdi::GetStockObject(
            windows_sys::Win32::Graphics::Gdi::NULL_BRUSH,
        );
        let old_brush = SelectObject(hdc, null_brush);
        let old_pen = SelectObject(hdc, pen_black);
        Ellipse(hdc, cx - 7, cy - 7, cx + 7, cy + 7);
        SelectObject(hdc, pen_white);
        Ellipse(hdc, cx - 5, cy - 5, cx + 5, cy + 5);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen_black);
        DeleteObject(pen_white);
    }
}

fn paint_hue_bar(hdc: HDC, r: &RECT, hue: f32) {
    let w = (r.right - r.left).max(1);
    let h = (r.bottom - r.top).max(1);
    let mut pixels = vec![0u32; (w * h) as usize];

    for py in 0..h {
        let ch = (py as f32 / (h - 1).max(1) as f32) * 359.9;
        let c = hsv_to_rgb(Hsv {
            h: ch,
            s: 1.0,
            v: 1.0,
        });
        let bgra = ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
        for px in 0..w {
            pixels[(py * w + px) as usize] = bgra;
        }
    }

    unsafe {
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        StretchDIBits(
            hdc,
            r.left,
            r.top,
            w,
            h,
            0,
            0,
            w,
            h,
            pixels.as_ptr() as *const _,
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );

        let border_brush = CreateSolidBrush(COL_BORDER);
        FrameRect(hdc, r, border_brush);
        DeleteObject(border_brush);

        let cy = r.top + ((hue.clamp(0.0, 360.0) / 360.0) * (h - 1) as f32).round() as i32;
        let ind = RECT {
            left: r.left - 1,
            top: (cy - 3).max(r.top),
            right: r.right + 1,
            bottom: (cy + 3).min(r.bottom),
        };
        let white = CreateSolidBrush(0x00FFFFFF);
        FrameRect(hdc, &ind, white);
        DeleteObject(white);
    }
}

fn draw_button_box(
    hdc: HDC,
    r: &RECT,
    label: &str,
    bg: COLORREF,
    border: COLORREF,
    text_col: COLORREF,
    font: HFONT,
) {
    unsafe {
        let brush = CreateSolidBrush(bg);
        let pen = CreatePen(PS_SOLID, 1, border);
        let old_b = SelectObject(hdc, brush);
        let old_p = SelectObject(hdc, pen);
        RoundRect(hdc, r.left, r.top, r.right, r.bottom, 6, 6);
        SelectObject(hdc, old_p);
        SelectObject(hdc, old_b);
        DeleteObject(brush);
        DeleteObject(pen);

        let old_f = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, text_col);
        let w = to_wide(label);
        let mut rc = *r;
        DrawTextW(
            hdc,
            w.as_ptr(),
            -1,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old_f);
    }
}

fn paint_window(state: &AppState, hdc: HDC, client: &RECT) {
    unsafe {
        let w = (client.right - client.left).max(1);
        let h = (client.bottom - client.top).max(1);
        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bm = CreateCompatibleBitmap(hdc, w, h);
        let old_bm = SelectObject(mem_dc, mem_bm);

        FillRect(mem_dc, client, state.brush_bg);
        SetBkMode(mem_dc, TRANSPARENT as i32);

        // 1. Status bar + Reconnect button
        let sr = &state.layout.status_rect;
        let dot_col = if state.connected { COL_GREEN } else { COL_RED };
        let dot_brush = CreateSolidBrush(dot_col);
        let dot_pen = CreatePen(PS_SOLID, 1, dot_col);
        let old_b = SelectObject(mem_dc, dot_brush);
        let old_p = SelectObject(mem_dc, dot_pen);
        let cy = (sr.top + sr.bottom) / 2;
        let rad = state.layout.scale(4);
        Ellipse(
            mem_dc,
            sr.left + 2,
            cy - rad,
            sr.left + 2 + rad * 2,
            cy + rad,
        );
        SelectObject(mem_dc, old_p);
        SelectObject(mem_dc, old_b);
        DeleteObject(dot_brush);
        DeleteObject(dot_pen);

        let mut text_rc = RECT {
            left: sr.left + state.layout.scale(16),
            top: sr.top,
            right: sr.right,
            bottom: sr.bottom,
        };
        SelectObject(mem_dc, state.font_bold);
        SetTextColor(mem_dc, COL_TEXT);
        let st_w = to_wide(&state.status_text);
        DrawTextW(
            mem_dc,
            st_w.as_ptr(),
            -1,
            &mut text_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        draw_button_box(
            mem_dc,
            &state.layout.reconnect_btn,
            "Reconectar",
            COL_SURFACE,
            COL_BORDER,
            COL_TEXT,
            state.font_regular,
        );

        // 2. Header tabs (active highlight when not synced)
        let tab_labels = ["ARGB 1", "ARGB 2", "12V / Placa"];
        let tab_ids = [ActiveTab::Argb1, ActiveTab::Argb2, ActiveTab::Zones12v];
        for i in 0..3 {
            let is_selected = !state.cfg.synced && state.active_tab == tab_ids[i];
            let (bg, border, tc) = if state.cfg.synced {
                (COL_SURFACE, COL_BORDER, COL_MUTED)
            } else if is_selected {
                (COL_SURFACE_ACTIVE, COL_ACCENT, COL_TEXT)
            } else {
                (COL_SURFACE, COL_BORDER, COL_TEXT)
            };
            draw_button_box(
                mem_dc,
                &state.layout.tabs[i],
                tab_labels[i],
                bg,
                border,
                tc,
                if is_selected {
                    state.font_bold
                } else {
                    state.font_regular
                },
            );
        }

        // 3. HSV square + Hue bar
        paint_hsv_square(
            mem_dc,
            &state.layout.sv_rect,
            state.hsv.h,
            state.hsv.s,
            state.hsv.v,
        );
        paint_hue_bar(mem_dc, &state.layout.hue_rect, state.hsv.h);

        // 4. Preview swatch + Power toggle button
        let cur = if state.cfg.leds_on {
            state.current_color()
        } else {
            Rgb::BLACK
        };
        let sw_brush = CreateSolidBrush(cur.to_colorref());
        let sw_pen = CreatePen(PS_SOLID, 1, COL_BORDER);
        let old_b2 = SelectObject(mem_dc, sw_brush);
        let old_p2 = SelectObject(mem_dc, sw_pen);
        let pr = &state.layout.preview_rect;
        RoundRect(mem_dc, pr.left, pr.top, pr.right, pr.bottom, 6, 6);
        SelectObject(mem_dc, old_p2);
        SelectObject(mem_dc, old_b2);
        DeleteObject(sw_brush);
        DeleteObject(sw_pen);

        let (pwr_lbl, pwr_bg, pwr_border) = if state.cfg.leds_on {
            ("Desligar LEDs", COL_SURFACE, COL_BORDER)
        } else {
            ("Ligar LEDs", COL_SURFACE_ACTIVE, COL_ACCENT)
        };
        draw_button_box(
            mem_dc,
            &state.layout.power_btn,
            pwr_lbl,
            pwr_bg,
            pwr_border,
            COL_TEXT,
            state.font_bold,
        );

        // 5. 8 Preset swatches
        for i in 0..8 {
            let r = &state.layout.presets[i];
            let p_brush = CreateSolidBrush(state.cfg.presets[i].to_colorref());
            let p_pen = CreatePen(PS_SOLID, 1, COL_BORDER);
            let ob = SelectObject(mem_dc, p_brush);
            let op = SelectObject(mem_dc, p_pen);
            RoundRect(mem_dc, r.left, r.top, r.right, r.bottom, 6, 6);
            SelectObject(mem_dc, op);
            SelectObject(mem_dc, ob);
            DeleteObject(p_brush);
            DeleteObject(p_pen);
        }

        // 6. Brightness slider bar
        let br = &state.layout.bright_rect;
        let track_h = state.layout.scale(6);
        let mid_y = (br.top + br.bottom) / 2;
        let track_rc = RECT {
            left: br.left,
            top: mid_y - track_h / 2,
            right: br.right,
            bottom: mid_y + track_h / 2,
        };
        let track_brush = CreateSolidBrush(COL_SURFACE);
        let track_pen = CreatePen(PS_SOLID, 1, COL_BORDER);
        let ob = SelectObject(mem_dc, track_brush);
        let op = SelectObject(mem_dc, track_pen);
        RoundRect(
            mem_dc,
            track_rc.left,
            track_rc.top,
            track_rc.right,
            track_rc.bottom,
            4,
            4,
        );
        SelectObject(mem_dc, op);
        SelectObject(mem_dc, ob);
        DeleteObject(track_brush);
        DeleteObject(track_pen);

        let fill_x = br.left
            + ((state.cfg.brightness.min(100) as i32) * (br.right - br.left) / 100);
        let fill_brush = CreateSolidBrush(COL_ACCENT);
        let fill_pen = CreatePen(PS_SOLID, 1, COL_ACCENT);
        let ob = SelectObject(mem_dc, fill_brush);
        let op = SelectObject(mem_dc, fill_pen);
        if fill_x > br.left + 2 {
            RoundRect(
                mem_dc,
                track_rc.left,
                track_rc.top,
                fill_x,
                track_rc.bottom,
                4,
                4,
            );
        }
        let thumb_r = state.layout.scale(7);
        let thumb_brush = CreateSolidBrush(0x00FFFFFF);
        SelectObject(mem_dc, thumb_brush);
        Ellipse(
            mem_dc,
            fill_x - thumb_r,
            mid_y - thumb_r,
            fill_x + thumb_r,
            mid_y + thumb_r,
        );
        SelectObject(mem_dc, op);
        SelectObject(mem_dc, ob);
        DeleteObject(fill_brush);
        DeleteObject(fill_pen);
        DeleteObject(thumb_brush);

        SelectObject(mem_dc, state.font_bold);
        SetTextColor(mem_dc, COL_TEXT);
        let mut bl = state.layout.bright_label;
        let bl_txt = to_wide(&format!("{}%", state.cfg.brightness));
        DrawTextW(
            mem_dc,
            bl_txt.as_ptr(),
            -1,
            &mut bl,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // 7. Footer labels
        SelectObject(mem_dc, state.font_regular);
        SetTextColor(mem_dc, COL_MUTED);
        let flabels = ["ARGB 1:", "ARGB 2:", "Ordem:"];
        for i in 0..3 {
            let mut rc = state.layout.footer_labels[i];
            let wtxt = to_wide(flabels[i]);
            DrawTextW(
                mem_dc,
                wtxt.as_ptr(),
                -1,
                &mut rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bm);
        DeleteObject(mem_bm);
        DeleteDC(mem_dc);
    }
}

unsafe fn create_child_controls(state: &mut AppState) {
    let hwnd = state.hwnd;
    let hinst = GetModuleHandleW(null());
    let s = |v: i32| state.layout.scale(v);

    let cls_btn = to_wide("BUTTON");
    let cls_edit = to_wide("EDIT");
    let cls_combo = to_wide("COMBOBOX");

    let sync_txt = to_wide("Sincronizar todos os headers");
    state.h_sync = CreateWindowExW(
        0,
        cls_btn.as_ptr(),
        sync_txt.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        s(16),
        s(48),
        s(240),
        s(24),
        hwnd,
        IDC_SYNC_CHECK as _,
        hinst,
        null(),
    );
    SendMessageW(
        state.h_sync,
        BM_SETCHECK,
        if state.cfg.synced { 1 } else { 0 },
        0,
    );

    let hex_txt = to_wide(&state.current_color().to_hex());
    state.h_hex = CreateWindowExW(
        0,
        cls_edit.as_ptr(),
        hex_txt.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_CENTER as u32 | ES_AUTOHSCROLL as u32,
        s(60),
        s(302),
        s(108),
        s(24),
        hwnd,
        IDC_HEX_EDIT as _,
        hinst,
        null(),
    );

    let l1 = to_wide(&state.cfg.argb1_leds.to_string());
    state.h_argb1_leds = CreateWindowExW(
        0,
        cls_edit.as_ptr(),
        l1.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_CENTER as u32 | ES_NUMBER as u32,
        s(72),
        s(427),
        s(44),
        s(24),
        hwnd,
        IDC_ARGB1_LEDS as _,
        hinst,
        null(),
    );

    let l2 = to_wide(&state.cfg.argb2_leds.to_string());
    state.h_argb2_leds = CreateWindowExW(
        0,
        cls_edit.as_ptr(),
        l2.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_CENTER as u32 | ES_NUMBER as u32,
        s(182),
        s(427),
        s(44),
        s(24),
        hwnd,
        IDC_ARGB2_LEDS as _,
        hinst,
        null(),
    );

    state.h_order = CreateWindowExW(
        0,
        cls_combo.as_ptr(),
        null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST as u32,
        s(292),
        s(426),
        s(72),
        s(160),
        hwnd,
        IDC_ORDER_COMBO as _,
        hinst,
        null(),
    );
    let mut selected_idx = 0usize;
    for (i, order) in ColorOrder::ALL.iter().enumerate() {
        let w = to_wide(order.as_str());
        SendMessageW(state.h_order, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        if *order == state.cfg.argb_order {
            selected_idx = i;
        }
    }
    SendMessageW(state.h_order, CB_SETCURSEL, selected_idx, 0);

    let auto_txt = to_wide("Iniciar com o Windows (na bandeja)");
    state.h_autostart = CreateWindowExW(
        0,
        cls_btn.as_ptr(),
        auto_txt.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        s(16),
        s(468),
        s(280),
        s(24),
        hwnd,
        IDC_AUTOSTART_CHECK as _,
        hinst,
        null(),
    );
    SendMessageW(
        state.h_autostart,
        BM_SETCHECK,
        if autostart::is_enabled() { 1 } else { 0 },
        0,
    );

    for child in [
        state.h_sync,
        state.h_hex,
        state.h_argb1_leds,
        state.h_argb2_leds,
        state.h_order,
        state.h_autostart,
    ] {
        SendMessageW(child, WM_SETFONT, state.font_regular as WPARAM, 1);
    }
}

unsafe fn set_hex_text_safe(cell: &RefCell<AppState>, hex: Option<(HWND, Vec<u16>)>) {
    if let Some((h_edit, wide)) = hex {
        SetWindowTextW(h_edit, wide.as_ptr());
        cell.borrow_mut().suppress_edit_events = false;
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<AppState>;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let cell = &*ptr;

    match msg {
        WM_CREATE => {
            let need_retry = {
                let mut state = cell.borrow_mut();
                state.hwnd = hwnd;
                let dpi = GetDpiForWindow(hwnd) as i32;
                let dpi = if dpi > 0 { dpi } else { 96 };
                state.layout = Layout::new(dpi);

                let dark: i32 = 1;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    &dark as *const _ as *const _,
                    size_of::<i32>() as u32,
                );

                let face = to_wide("Segoe UI");
                state.font_regular = CreateFontW(
                    -state.layout.scale(14),
                    0,
                    0,
                    0,
                    FW_NORMAL as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32,
                    VARIABLE_PITCH as u32,
                    face.as_ptr(),
                );
                state.font_bold = CreateFontW(
                    -state.layout.scale(14),
                    0,
                    0,
                    0,
                    FW_SEMIBOLD as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32,
                    VARIABLE_PITCH as u32,
                    face.as_ptr(),
                );

                state.suppress_edit_events = true;
                create_child_controls(&mut state);
                state.suppress_edit_events = false;

                let cur = state.current_color();
                let on = state.cfg.leds_on;
                state.tray = Some(TrayIcon::new(hwnd, cur, on));

                // Apply initial saved color immediately on startup
                state.apply_hardware(true);
                if !state.connected {
                    state.resume_retries_left = 5;
                    true
                } else {
                    false
                }
            };
            if need_retry {
                SetTimer(hwnd, TIMER_RESUME, 1500, None);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client: RECT = zeroed();
            GetClientRect(hwnd, &mut client);
            {
                let state = cell.borrow();
                paint_window(&state, hdc, &client);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, COL_TEXT);
            SetBkColor(hdc, COL_BG);
            cell.borrow().brush_bg as LRESULT
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, COL_TEXT);
            SetBkColor(hdc, COL_SURFACE);
            cell.borrow().brush_surface as LRESULT
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;

            let (capture, hex_update) = {
                let mut state = cell.borrow_mut();
                if pt_in_rect(&state.layout.sv_rect, x, y) {
                    state.drag = DragTarget::SvSquare;
                    (true, state.handle_drag_point(x, y))
                } else if pt_in_rect(&state.layout.hue_rect, x, y) {
                    state.drag = DragTarget::HueBar;
                    (true, state.handle_drag_point(x, y))
                } else if pt_in_rect(&state.layout.bright_rect, x, y) {
                    state.drag = DragTarget::Brightness;
                    (true, state.handle_drag_point(x, y))
                } else if pt_in_rect(&state.layout.reconnect_btn, x, y) {
                    state.connect_hid();
                    state.apply_hardware(true);
                    InvalidateRect(hwnd, null(), 0);
                    (false, None)
                } else if pt_in_rect(&state.layout.power_btn, x, y) {
                    state.cfg.leds_on = !state.cfg.leds_on;
                    state.commit_change();
                    (false, None)
                } else {
                    let tab_ids = [ActiveTab::Argb1, ActiveTab::Argb2, ActiveTab::Zones12v];
                    let mut handled = false;
                    let mut hex_upd = None;
                    if !state.cfg.synced {
                        for i in 0..3 {
                            if pt_in_rect(&state.layout.tabs[i], x, y) {
                                state.active_tab = tab_ids[i];
                                state.hsv = rgb_to_hsv(state.current_color());
                                hex_upd = Some(state.prepare_hex_sync());
                                InvalidateRect(hwnd, null(), 0);
                                handled = true;
                                break;
                            }
                        }
                    }
                    if !handled {
                        for i in 0..8 {
                            if pt_in_rect(&state.layout.presets[i], x, y) {
                                let c = state.cfg.presets[i];
                                state.cfg.leds_on = true;
                                state.set_current_color(c);
                                state.hsv = rgb_to_hsv(c);
                                hex_upd = Some(state.prepare_hex_sync());
                                state.commit_change();
                                break;
                            }
                        }
                    }
                    (false, hex_upd)
                }
            };
            if capture {
                SetCapture(hwnd);
            }
            set_hex_text_safe(cell, hex_update);
            0
        }
        WM_RBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut state = cell.borrow_mut();
            for i in 0..8 {
                if pt_in_rect(&state.layout.presets[i], x, y) {
                    let cur = state.current_color();
                    state.cfg.presets[i] = cur;
                    let _ = state.cfg.save();
                    InvalidateRect(hwnd, null(), 0);
                    break;
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let hex_update = {
                let mut state = cell.borrow_mut();
                if state.drag != DragTarget::None {
                    let x = (lparam & 0xFFFF) as i16 as i32;
                    let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    state.handle_drag_point(x, y)
                } else {
                    None
                }
            };
            set_hex_text_safe(cell, hex_update);
            0
        }
        WM_LBUTTONUP => {
            let was_dragging = {
                let mut state = cell.borrow_mut();
                if state.drag != DragTarget::None {
                    state.drag = DragTarget::None;
                    state.commit_change();
                    true
                } else {
                    false
                }
            };
            if was_dragging {
                ReleaseCapture();
            }
            0
        }
        WM_CAPTURECHANGED => {
            let mut state = cell.borrow_mut();
            if state.drag != DragTarget::None {
                state.drag = DragTarget::None;
                state.commit_change();
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;

            enum PostAction {
                None,
                Hex(Option<(HWND, Vec<u16>)>),
                ShowWindow,
                Destroy,
                RevertAutostart(HWND, bool),
            }

            let action = {
                let Ok(mut state) = cell.try_borrow_mut() else {
                    return 0;
                };
                match id {
                    IDC_SYNC_CHECK if code == BN_CLICKED => {
                        let checked = SendMessageW(state.h_sync, BM_GETCHECK, 0, 0) != 0;
                        state.cfg.synced = checked;
                        if checked {
                            let c = state.cfg.global_color;
                            state.cfg.argb1_color = c;
                            state.cfg.argb2_color = c;
                            state.cfg.zones_12v_color = c;
                        }
                        state.hsv = rgb_to_hsv(state.current_color());
                        let hex = Some(state.prepare_hex_sync());
                        state.commit_change();
                        PostAction::Hex(hex)
                    }
                    IDC_HEX_EDIT if code == EN_CHANGE && !state.suppress_edit_events => {
                        let txt = get_window_text_string(state.h_hex);
                        if let Some(c) = Rgb::parse_hex(&txt) {
                            state.cfg.leds_on = true;
                            state.set_current_color(c);
                            state.hsv = rgb_to_hsv(c);
                            state.commit_change();
                        }
                        PostAction::None
                    }
                    IDC_ARGB1_LEDS if code == EN_CHANGE && !state.suppress_edit_events => {
                        let txt = get_window_text_string(state.h_argb1_leds);
                        if let Ok(n) = txt.trim().parse::<u32>() {
                            state.cfg.argb1_leds = n.min(MAX_LEDS_PER_CHANNEL as u32) as u16;
                            state.commit_change();
                        }
                        PostAction::None
                    }
                    IDC_ARGB2_LEDS if code == EN_CHANGE && !state.suppress_edit_events => {
                        let txt = get_window_text_string(state.h_argb2_leds);
                        if let Ok(n) = txt.trim().parse::<u32>() {
                            state.cfg.argb2_leds = n.min(MAX_LEDS_PER_CHANNEL as u32) as u16;
                            state.commit_change();
                        }
                        PostAction::None
                    }
                    IDC_ORDER_COMBO if code == CBN_SELCHANGE => {
                        let idx = SendMessageW(state.h_order, CB_GETCURSEL, 0, 0);
                        if idx >= 0 && (idx as usize) < ColorOrder::ALL.len() {
                            state.cfg.argb_order = ColorOrder::ALL[idx as usize];
                            state.commit_change();
                        }
                        PostAction::None
                    }
                    IDC_AUTOSTART_CHECK if code == BN_CLICKED => {
                        let checked = SendMessageW(state.h_autostart, BM_GETCHECK, 0, 0) != 0;
                        if autostart::set_enabled(checked).is_err() {
                            PostAction::RevertAutostart(state.h_autostart, !checked)
                        } else {
                            PostAction::None
                        }
                    }
                    IDM_OPEN => PostAction::ShowWindow,
                    IDM_TOGGLE_LEDS => {
                        state.cfg.leds_on = !state.cfg.leds_on;
                        state.commit_change();
                        PostAction::None
                    }
                    IDM_EXIT => {
                        let _ = state.cfg.save();
                        PostAction::Destroy
                    }
                    x if x >= IDM_PRESET_BASE && x < IDM_PRESET_BASE + 8 => {
                        let idx = x - IDM_PRESET_BASE;
                        let c = state.cfg.presets[idx];
                        state.cfg.leds_on = true;
                        state.set_current_color(c);
                        state.hsv = rgb_to_hsv(c);
                        let hex = Some(state.prepare_hex_sync());
                        state.commit_change();
                        PostAction::Hex(hex)
                    }
                    _ => PostAction::None,
                }
            };

            match action {
                PostAction::None => {}
                PostAction::Hex(hex) => set_hex_text_safe(cell, hex),
                PostAction::ShowWindow => {
                    ShowWindow(hwnd, SW_SHOW);
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
                PostAction::Destroy => {
                    DestroyWindow(hwnd);
                }
                PostAction::RevertAutostart(h_chk, prev) => {
                    SendMessageW(h_chk, BM_SETCHECK, if prev { 1 } else { 0 }, 0);
                }
            }
            0
        }
        WM_TRAYICON => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                ShowWindow(hwnd, SW_SHOW);
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            } else if ev == WM_RBUTTONUP {
                // Copy state fields and drop borrow BEFORE entering TrackPopupMenu modal loop!
                let (leds_on, presets) = {
                    let state = cell.borrow();
                    (state.cfg.leds_on, state.cfg.presets)
                };
                show_context_menu(hwnd, leds_on, &presets);
            }
            0
        }
        WM_POWERBROADCAST => {
            if wparam == PBT_APMRESUMEAUTOMATIC as WPARAM || wparam == PBT_APMRESUMESUSPEND as WPARAM
            {
                cell.borrow_mut().resume_retries_left = 5;
                SetTimer(hwnd, TIMER_RESUME, 1500, None);
            }
            1
        }
        WM_TIMER => {
            if wparam == TIMER_RESUME {
                let keep_retrying = {
                    let mut state = cell.borrow_mut();
                    state.connect_hid();
                    if state.connected {
                        state.apply_hardware(true);
                        state.resume_retries_left = 0;
                        false
                    } else if state.resume_retries_left > 1 {
                        state.resume_retries_left -= 1;
                        true
                    } else {
                        state.resume_retries_left = 0;
                        false
                    }
                };
                if !keep_retrying {
                    KillTimer(hwnd, TIMER_RESUME);
                }
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_CLOSE => {
            let _ = cell.borrow().cfg.save();
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_DESTROY => {
            cell.borrow_mut().tray = None;
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_app(start_minimized: bool) -> i32 {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let cls_name = to_wide(WINDOW_CLASS);

        let mut cfg = AppConfig::load();
        let initial_color = if cfg.synced {
            cfg.global_color
        } else {
            cfg.argb1_color
        };
        let app_icon = create_color_icon(initial_color, cfg.leds_on);

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: app_icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let mut app_state = AppState {
            hwnd: null_mut(),
            hsv: rgb_to_hsv(initial_color),
            cfg: {
                cfg.brightness = cfg.brightness.min(100);
                cfg
            },
            hid: None,
            status_text: String::new(),
            connected: false,
            active_tab: ActiveTab::Argb1,
            drag: DragTarget::None,
            last_hw_send: Instant::now() - DRAG_THROTTLE,
            suppress_edit_events: false,
            resume_retries_left: 0,
            tray: None,
            layout: Layout::new(96),
            font_regular: null_mut(),
            font_bold: null_mut(),
            brush_bg: CreateSolidBrush(COL_BG),
            brush_surface: CreateSolidBrush(COL_SURFACE),
            h_sync: null_mut(),
            h_hex: null_mut(),
            h_argb1_leds: null_mut(),
            h_argb2_leds: null_mut(),
            h_order: null_mut(),
            h_autostart: null_mut(),
        };
        app_state.connect_hid();
        let state_box = Box::new(RefCell::new(app_state));

        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: CLIENT_W,
            bottom: CLIENT_H,
        };
        AdjustWindowRectEx(&mut rect, style, 0, 0);

        let title = to_wide("SmartRGB — Gigabyte B760M AORUS");
        let state_ptr = Box::into_raw(state_box);

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *const _,
        );

        if hwnd.is_null() {
            drop(Box::from_raw(state_ptr));
            return 1;
        }

        // Re-adjust window size for actual monitor DPI using AdjustWindowRectExForDpi
        let dpi = GetDpiForWindow(hwnd);
        if dpi > 0 && dpi != 96 {
            let mut dpi_rect = RECT {
                left: 0,
                top: 0,
                right: (CLIENT_W * dpi as i32 + 48) / 96,
                bottom: (CLIENT_H * dpi as i32 + 48) / 96,
            };
            AdjustWindowRectExForDpi(&mut dpi_rect, style, 0, 0, dpi);
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                dpi_rect.right - dpi_rect.left,
                dpi_rect.bottom - dpi_rect.top,
                windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
            );
        }

        if !start_minimized {
            ShowWindow(hwnd, SW_SHOW);
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(state_ptr));
        msg.wParam as i32
    }
}
