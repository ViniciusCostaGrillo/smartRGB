use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid,
    HidD_GetPreparsedData, HidD_SetFeature, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS,
    HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::config::AppConfig;
use crate::protocol::{
    build_apply_sequence, build_argb_clear_tail_packets, build_config_request,
    build_direct_mode_enable, build_led_counts, parse_config_table, DeviceConfigInfo, ARGB_CH1,
    ARGB_CH2, CMD_PREFIX, PIDS_GIGABYTE, REPORT_SIZE, USAGE_GIGABYTE, VID_ITE,
};

pub struct HidController {
    handle: HANDLE,
    info: Option<DeviceConfigInfo>,
    last_led_counts: Option<(u16, u16)>,
}

impl Drop for HidController {
    fn drop(&mut self) {
        if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = INVALID_HANDLE_VALUE;
        }
    }
}

impl HidController {
    pub fn open() -> Result<Self, String> {
        unsafe {
            let mut hid_guid: GUID = zeroed();
            HidD_GetHidGuid(&mut hid_guid);

            let dev_info = SetupDiGetClassDevsW(
                &hid_guid,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if dev_info == INVALID_HANDLE_VALUE as isize {
                return Err(format!(
                    "SetupDiGetClassDevsW falhou (erro {})",
                    GetLastError()
                ));
            }

            let mut index: u32 = 0;
            let mut found_handle: Option<HANDLE> = None;

            loop {
                let mut if_data: SP_DEVICE_INTERFACE_DATA = zeroed();
                if_data.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;

                if SetupDiEnumDeviceInterfaces(dev_info, null(), &hid_guid, index, &mut if_data) == 0
                {
                    break;
                }
                index += 1;

                let mut required_size: u32 = 0;
                SetupDiGetDeviceInterfaceDetailW(
                    dev_info,
                    &if_data,
                    null_mut(),
                    0,
                    &mut required_size,
                    null_mut(),
                );
                if (required_size as usize) < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
                    continue;
                }

                // Back with Vec<u32> to guarantee 4-byte alignment for SP_DEVICE_INTERFACE_DETAIL_DATA_W
                let mut buf = vec![0u32; (required_size as usize + 3) / 4];
                let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

                if SetupDiGetDeviceInterfaceDetailW(
                    dev_info,
                    &if_data,
                    detail,
                    required_size,
                    null_mut(),
                    null_mut(),
                ) == 0
                {
                    continue;
                }

                let path_ptr = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
                let handle = CreateFileW(
                    path_ptr,
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                );
                if handle == INVALID_HANDLE_VALUE {
                    continue;
                }

                let mut attrs: HIDD_ATTRIBUTES = zeroed();
                attrs.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
                let matches_id = HidD_GetAttributes(handle, &mut attrs) != 0
                    && attrs.VendorID == VID_ITE
                    && PIDS_GIGABYTE.contains(&attrs.ProductID);

                if !matches_id {
                    CloseHandle(handle);
                    continue;
                }

                let mut preparsed: PHIDP_PREPARSED_DATA = 0;
                let mut matches_usage = false;
                if HidD_GetPreparsedData(handle, &mut preparsed) != 0 {
                    let mut caps: HIDP_CAPS = zeroed();
                    if HidP_GetCaps(preparsed, &mut caps) == HIDP_STATUS_SUCCESS
                        && caps.Usage == USAGE_GIGABYTE
                    {
                        matches_usage = true;
                    }
                    HidD_FreePreparsedData(preparsed);
                }

                if matches_usage {
                    found_handle = Some(handle);
                    break;
                } else {
                    CloseHandle(handle);
                }
            }

            SetupDiDestroyDeviceInfoList(dev_info);

            let Some(handle) = found_handle else {
                return Err("Controlador Gigabyte IT5701/IT5702 não encontrado".to_string());
            };

            let mut ctrl = Self {
                handle,
                info: None,
                last_led_counts: None,
            };

            // Read firmware/config table (best-effort)
            if ctrl.send_feature(&build_config_request()).is_ok() {
                if let Ok(resp) = ctrl.get_feature(CMD_PREFIX) {
                    ctrl.info = Some(parse_config_table(&resp));
                }
            }

            // Enable ARGB Direct Mode
            ctrl.send_feature(&build_direct_mode_enable())?;

            Ok(ctrl)
        }
    }

    pub fn device_info(&self) -> Option<&DeviceConfigInfo> {
        self.info.as_ref()
    }

    fn send_feature(&self, report: &[u8; REPORT_SIZE]) -> Result<(), String> {
        let mut buf = *report;
        let ok = unsafe {
            HidD_SetFeature(
                self.handle,
                buf.as_mut_ptr() as *mut c_void,
                REPORT_SIZE as u32,
            )
        };
        if ok == 0 {
            Err(format!("HidD_SetFeature falhou (erro {})", unsafe {
                GetLastError()
            }))
        } else {
            Ok(())
        }
    }

    fn get_feature(&self, report_id: u8) -> Result<[u8; REPORT_SIZE], String> {
        let mut buf = [0u8; REPORT_SIZE];
        buf[0] = report_id;
        let ok = unsafe {
            HidD_GetFeature(
                self.handle,
                buf.as_mut_ptr() as *mut c_void,
                REPORT_SIZE as u32,
            )
        };
        if ok == 0 {
            Err(format!("HidD_GetFeature falhou (erro {})", unsafe {
                GetLastError()
            }))
        } else {
            Ok(buf)
        }
    }

    pub fn set_led_counts(&mut self, ch1_leds: u16, ch2_leds: u16) -> Result<(), String> {
        self.send_feature(&build_led_counts(ch1_leds, ch2_leds))?;
        self.last_led_counts = Some((ch1_leds, ch2_leds));
        Ok(())
    }

    pub fn apply(&mut self, cfg: &AppConfig) -> Result<(), String> {
        let counts = (cfg.argb1_leds, cfg.argb2_leds);
        let prev = self.last_led_counts;
        if let Some((prev1, prev2)) = prev {
            for pkt in build_argb_clear_tail_packets(ARGB_CH1, counts.0, prev1) {
                self.send_feature(&pkt)?;
            }
            for pkt in build_argb_clear_tail_packets(ARGB_CH2, counts.1, prev2) {
                self.send_feature(&pkt)?;
            }
        }
        if prev != Some(counts) {
            self.set_led_counts(counts.0, counts.1)?;
        }
        for pkt in build_apply_sequence(cfg) {
            self.send_feature(&pkt)?;
        }
        Ok(())
    }
}
