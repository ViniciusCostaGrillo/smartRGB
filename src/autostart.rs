use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "SmartRGB";

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn format_run_value(exe_path: &str) -> String {
    format!("\"{}\" --minimized", exe_path)
}

pub fn is_enabled() -> bool {
    unsafe {
        let subkey = to_wide(RUN_KEY_PATH);
        let name = to_wide(VALUE_NAME);
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let mut typ: u32 = 0;
        let mut size: u32 = 0;
        let exists = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            null(),
            &mut typ,
            null_mut(),
            &mut size,
        ) == ERROR_SUCCESS
            && size > 0;
        RegCloseKey(hkey);
        exists
    }
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    // Compute exe path BEFORE opening registry key so no HKEY can leak on error
    let val_wide = if enabled {
        let exe =
            std::env::current_exe().map_err(|e| format!("current_exe falhou: {}", e))?;
        Some(to_wide(&format_run_value(&exe.to_string_lossy())))
    } else {
        None
    };

    unsafe {
        let subkey = to_wide(RUN_KEY_PATH);
        let name = to_wide(VALUE_NAME);
        let mut hkey: HKEY = null_mut();
        let status = if enabled {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut hkey,
                null_mut(),
            )
        } else {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS {
            if !enabled && status == 2 {
                return Ok(());
            }
            return Err(format!("RegOpenKey/CreateKey falhou (erro {})", status));
        }

        let res = if let Some(val_wide) = val_wide {
            let byte_len = (val_wide.len() * 2) as u32;
            let st = RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                val_wide.as_ptr() as *const u8,
                byte_len,
            );
            if st == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW falhou (erro {})", st))
            }
        } else {
            let st = RegDeleteValueW(hkey, name.as_ptr());
            // ERROR_FILE_NOT_FOUND (2) is fine when already disabled
            if st == ERROR_SUCCESS || st == 2 {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW falhou (erro {})", st))
            }
        };

        RegCloseKey(hkey);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_run_value_quotes_spaces() {
        assert_eq!(
            format_run_value(r"C:\Program Files\SmartRGB\smartrgb.exe"),
            r#""C:\Program Files\SmartRGB\smartrgb.exe" --minimized"#
        );
    }
}
