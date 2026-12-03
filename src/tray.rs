use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_SEPARATOR, MF_STRING,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
};

use crate::color::Rgb;

pub const WM_TRAYICON: u32 = WM_APP + 1;
pub const IDM_OPEN: usize = 900;
pub const IDM_TOGGLE_LEDS: usize = 901;
pub const IDM_EXIT: usize = 902;
pub const IDM_PRESET_BASE: usize = 1000;

const TRAY_UID: u32 = 1;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn create_color_icon(color: Rgb, leds_on: bool) -> HICON {
    let display = if leds_on {
        color
    } else {
        Rgb::new(0x55, 0x55, 0x5C)
    };

    const SIZE: i32 = 16;
    unsafe {
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = SIZE;
        bmi.bmiHeader.biHeight = -SIZE; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut std::ffi::c_void = null_mut();
        let hbm_color = CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !hbm_color.is_null() && !bits.is_null() {
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (SIZE * SIZE) as usize);
            let center = 7.5f32;
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let dx = x as f32 - center;
                    let dy = y as f32 - center;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let pixel = if dist <= 6.2 {
                        // BGRA
                        (0xFFu32 << 24)
                            | ((display.r as u32) << 16)
                            | ((display.g as u32) << 8)
                            | (display.b as u32)
                    } else if dist <= 7.4 {
                        // Crisp dark ring
                        0xFF202026u32
                    } else {
                        0x00000000u32
                    };
                    pixels[(y * SIZE + x) as usize] = pixel;
                }
            }
        }

        let mask_bytes = [0u8; 32];
        let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, mask_bytes.as_ptr() as *const _);

        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&info);

        if !hbm_color.is_null() {
            DeleteObject(hbm_color);
        }
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }

        icon
    }
}

pub struct TrayIcon {
    hwnd: HWND,
    icon: HICON,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, color: Rgb, leds_on: bool) -> Self {
        let icon = create_color_icon(color, leds_on);
        let nid = Self::make_nid(hwnd, icon, color, leds_on);
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &nid);
        }
        Self { hwnd, icon }
    }

    pub fn update_color(&mut self, color: Rgb, leds_on: bool) {
        let new_icon = create_color_icon(color, leds_on);
        let nid = Self::make_nid(self.hwnd, new_icon, color, leds_on);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
            }
        }
        self.icon = new_icon;
    }

    fn make_nid(hwnd: HWND, icon: HICON, color: Rgb, leds_on: bool) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = icon;

        let tip = if leds_on {
            format!("SmartRGB — {}", color.to_hex())
        } else {
            "SmartRGB — Desligado".to_string()
        };
        let wide = to_wide(&tip);
        let len = wide.len().min(nid.szTip.len());
        nid.szTip[..len].copy_from_slice(&wide[..len]);
        nid
    }
}

pub fn show_context_menu(hwnd: HWND, leds_on: bool, presets: &[Rgb; 8]) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }

        let open_lbl = to_wide("Abrir SmartRGB");
        AppendMenuW(menu, MF_STRING, IDM_OPEN, open_lbl.as_ptr());

        let toggle_lbl = to_wide(if leds_on {
            "Desligar LEDs"
        } else {
            "Ligar LEDs"
        });
        AppendMenuW(menu, MF_STRING, IDM_TOGGLE_LEDS, toggle_lbl.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, null());

        let preset_names = [
            "Preset 1", "Preset 2", "Preset 3", "Preset 4", "Preset 5", "Preset 6",
        ];
        for (i, label) in preset_names.iter().enumerate() {
            let text = to_wide(&format!("{} ({})", label, presets[i].to_hex()));
            AppendMenuW(menu, MF_STRING, IDM_PRESET_BASE + i, text.as_ptr());
        }

        AppendMenuW(menu, MF_SEPARATOR, 0, null());

        let exit_lbl = to_wide("Sair");
        AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_lbl.as_ptr());

        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = zeroed();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_UID;
            Shell_NotifyIconW(NIM_DELETE, &nid);
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
            }
        }
    }
}
