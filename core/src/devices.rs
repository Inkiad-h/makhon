//! Mice known to Raw Input, with friendly names, so each can be turned on or off and tuned.

use windows_sys::Win32::Devices::HumanInterfaceDevice::HidD_GetProductString;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
    RIM_TYPEMOUSE,
};

use crate::win::{from_wide, wide};

#[derive(Clone, Debug)]
pub struct Device {
    pub handle: isize,
    /// Device path, lower case (stable id).
    pub id: String,
    pub name: String,
    pub wheel_seen: bool,
}

fn device_path(handle: isize) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        GetRawInputDeviceInfoW(handle as _, RIDI_DEVICENAME, std::ptr::null_mut(), &mut len);
        if len == 0 || len > 4096 {
            return None;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let r = GetRawInputDeviceInfoW(
            handle as _,
            RIDI_DEVICENAME,
            buf.as_mut_ptr().cast(),
            &mut len,
        );
        if r == u32::MAX {
            return None;
        }
        Some(from_wide(&buf))
    }
}

fn product_name(path: &str) -> Option<String> {
    unsafe {
        let p = wide(path);
        let h = CreateFileW(
            p.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return None;
        }
        let mut buf = [0u16; 256];
        let ok = HidD_GetProductString(h, buf.as_mut_ptr().cast(), (buf.len() * 2) as u32);
        CloseHandle(h);
        if !ok {
            return None;
        }
        let s = from_wide(&buf).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

/// "VID_046D&PID_C52B" -> "Mouse (046D:C52B)"
fn fallback_name(path: &str) -> String {
    let up = path.to_uppercase();
    let grab = |key: &str| {
        up.find(key)
            .map(|i| up[i + key.len()..].chars().take(4).collect::<String>())
    };
    match (grab("VID_"), grab("PID_")) {
        (Some(v), Some(p)) => format!("Mouse ({v}:{p})"),
        _ if up.contains("RDP_MOU") => "Remote Desktop mouse".into(),
        _ => "Mouse".into(),
    }
}

pub fn enumerate() -> Vec<Device> {
    unsafe {
        let mut count = 0u32;
        let size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size);
        if count == 0 {
            return Vec::new();
        }
        let mut list = vec![std::mem::zeroed::<RAWINPUTDEVICELIST>(); count as usize];
        let n = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size);
        if n == u32::MAX {
            return Vec::new();
        }
        list.truncate(n as usize);
        list.iter()
            .filter(|d| d.dwType == RIM_TYPEMOUSE)
            .filter_map(|d| {
                let handle = d.hDevice as isize;
                let path = device_path(handle)?;
                let name = product_name(&path).unwrap_or_else(|| fallback_name(&path));
                Some(Device {
                    handle,
                    id: path.to_lowercase(),
                    name,
                    wheel_seen: false,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::fallback_name;

    #[test]
    fn names_from_ids() {
        assert_eq!(
            fallback_name(r"\\?\HID#VID_046D&PID_C52B&MI_01#7&1"),
            "Mouse (046D:C52B)"
        );
        assert_eq!(
            fallback_name(r"\\?\Root#RDP_MOU#0000"),
            "Remote Desktop mouse"
        );
    }
}
