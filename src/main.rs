#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod color;
mod config;
mod hid;
mod protocol;
mod tray;
mod ui;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--probe") {
        match hid::HidController::open() {
            Ok(ctrl) => {
                if let Some(info) = ctrl.device_info() {
                    println!("Connected: {} (fw {})", info.description, info.firmware);
                } else {
                    println!("Connected: Gigabyte IT5701/IT5702 (no config table)");
                }
            }
            Err(e) => {
                eprintln!("Probe error: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let mutex_name = to_wide("Global\\SmartRGB_SingleInstance_Mutex");
        let mutex = CreateMutexW(null(), 0, mutex_name.as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let cls = to_wide(ui::WINDOW_CLASS);
            let existing = FindWindowW(cls.as_ptr(), null());
            if !existing.is_null() {
                ShowWindow(existing, SW_SHOW);
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            CloseHandle(mutex);
            return;
        }

        let start_minimized = args.iter().any(|a| a == "--minimized");
        let exit_code = ui::run_app(start_minimized);

        if !mutex.is_null() {
            CloseHandle(mutex);
        }
        if exit_code != 0 {
            std::process::exit(exit_code);
        }
    }
}
