//! PlayStation pads (DualShock 4, DualSense), read straight from their HID reports, by cable or by Bluetooth, as
//! the engine reads them in the title: each comes in as an Xbox pad (cross is A, circle B, square X, triangle Y,
//! options the menu button). A thread looks for them every two seconds, by the devices' paths alone (Sony's vendor
//! id in them: no other device is opened), and one thread per pad waits for its reports.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidP_GetCaps,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile};
use windows_sys::Win32::UI::Input::XboxController::*;

/// Which pad: the buttons are the same, the reports are laid out apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    DualShock4,
    DualSense,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::DualShock4 => "DualShock 4",
            Kind::DualSense => "DualSense",
        }
    }
}

/// Sony's products by id: the DualShock 4 (both models and the wireless adapter), the DualSense and the Edge.
const PRODUCTS: [(u16, Kind); 5] = [
    (0x05c4, Kind::DualShock4),
    (0x09cc, Kind::DualShock4),
    (0x0ba0, Kind::DualShock4),
    (0x0ce6, Kind::DualSense),
    (0x0df2, Kind::DualSense),
];

/// A pad: what its last report said, whether it came by Bluetooth, whether its thread still reads it.
struct Pad {
    path: Vec<u16>,
    kind: Kind,
    bluetooth: bool,
    state: Mutex<Option<XINPUT_GAMEPAD>>,
    alive: AtomicBool,
}

static PADS: Mutex<Vec<Arc<Pad>>> = Mutex::new(Vec::new());

/// The PlayStation pads connected (in the order they came): their kind, whether by Bluetooth, and their last state
/// as an Xbox pad (`None` while nothing came yet).
pub fn pads() -> Vec<(Kind, bool, Option<XINPUT_GAMEPAD>)> {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new().name("ps-look".into()).spawn(look);
    });
    let pads = PADS.lock().unwrap_or_else(PoisonError::into_inner);
    pads.iter()
        .filter(|p| p.alive.load(Relaxed))
        .map(|p| (p.kind, p.bluetooth, *p.state.lock().unwrap_or_else(PoisonError::into_inner)))
        .collect()
}

/// Sony's pad a device path names (USB paths say `vid_054c&pid_0ce6`, Bluetooth ones `vid&0002054c_pid&0ce6`).
fn kind_of(path: &str) -> Option<Kind> {
    let path = path.to_ascii_lowercase();
    if !(path.contains("vid_054c") || path.contains("vid&0002054c")) {
        return None;
    }
    let at = path.find("pid_").or_else(|| path.find("pid&"))? + 4;
    let id = u16::from_str_radix(path.get(at..at + 4)?, 16).ok()?;
    PRODUCTS.iter().find(|(p, _)| *p == id).map(|(_, k)| *k)
}

fn look() {
    loop {
        for (path, kind) in paths().into_iter().filter_map(|p| kind_of(&String::from_utf16_lossy(&p)).map(|k| (p, k))) {
            let known = PADS.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|p| p.path == path && p.alive.load(Relaxed));
            if known {
                continue;
            }
            let Some(device) = Device::open(&path, kind) else { continue };
            let pad = Arc::new(Pad { path, kind, bluetooth: device.bluetooth, state: Mutex::new(None), alive: AtomicBool::new(true) });
            let reader = Arc::clone(&pad);
            if std::thread::Builder::new().name("ps-pad".into()).spawn(move || read(&reader, device)).is_ok() {
                PADS.lock().unwrap_or_else(PoisonError::into_inner).push(pad);
            }
        }
        PADS.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| p.alive.load(Relaxed));
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// The paths of the HID devices present, each without its ending zero.
fn paths() -> Vec<Vec<u16>> {
    let mut guid = windows_sys::core::GUID::from_u128(0);
    // SAFETY: room for the GUID.
    unsafe { HidD_GetHidGuid(&mut guid) };
    let mut len = 0u32;
    // SAFETY: the length's room and the GUID; no device id.
    let got = unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &guid, std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) };
    if got != CR_SUCCESS || len <= 1 {
        return Vec::new();
    }
    let mut list = vec![0u16; len as usize];
    // SAFETY: a buffer of the length asked; a device that came in between makes it fail, and the next look tries again.
    let got = unsafe {
        CM_Get_Device_Interface_ListW(&guid, std::ptr::null(), list.as_mut_ptr(), len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT)
    };
    if got != CR_SUCCESS {
        return Vec::new();
    }
    list.split(|&c| c == 0).filter(|p| !p.is_empty()).map(<[u16]>::to_vec).collect()
}

/// An open pad and its input report's length.
struct Device {
    handle: HANDLE,
    bluetooth: bool,
    input: usize,
}

// SAFETY: the handle is only used by the one thread the device is moved to.
unsafe impl Send for Device {}

impl Device {
    fn open(path: &[u16], kind: Kind) -> Option<Self> {
        let mut name = path.to_vec();
        name.push(0);
        // SAFETY: a path ending in zero; nothing else is passed.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        let mut device = Self { handle, bluetooth: false, input: 0 };
        let mut data = 0isize;
        // SAFETY: an open handle and room for the data.
        if !unsafe { HidD_GetPreparsedData(handle, &mut data) } {
            return None;
        }
        // SAFETY: plain structure.
        let mut caps: HIDP_CAPS = unsafe { std::mem::zeroed() };
        // SAFETY: the data asked above, freed right after.
        let got = unsafe { HidP_GetCaps(data, &mut caps) };
        // SAFETY: as above.
        unsafe { HidD_FreePreparsedData(data) };
        if got != HIDP_STATUS_SUCCESS {
            return None;
        }
        device.input = usize::from(caps.InputReportByteLength);
        // By cable both send 64 bytes; by Bluetooth more.
        device.bluetooth = device.input != 64;
        if device.bluetooth {
            // By Bluetooth a pad sends short reports until its calibration (a feature report) is asked for once.
            let mut feature = vec![0u8; usize::from(caps.FeatureReportByteLength).max(64)];
            feature[0] = if kind == Kind::DualShock4 { 0x02 } else { 0x05 };
            // SAFETY: an open handle and a buffer of the length passed.
            unsafe { HidD_GetFeature(handle, feature.as_mut_ptr().cast(), feature.len() as u32) };
        }
        Some(device)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: ours, opened in `open`.
        unsafe { CloseHandle(self.handle) };
    }
}

fn read(pad: &Pad, device: Device) {
    let mut report = vec![0u8; device.input.max(64)];
    loop {
        let mut got = 0u32;
        // SAFETY: an open handle and a buffer of the length passed.
        let ok = unsafe { ReadFile(device.handle, report.as_mut_ptr(), device.input as u32, &mut got, std::ptr::null_mut()) } != 0;
        if !ok || got == 0 {
            break;
        }
        if let Some(state) = parse(pad.kind, device.bluetooth, &report[..got as usize]) {
            *pad.state.lock().unwrap_or_else(PoisonError::into_inner) = Some(state);
        }
    }
    pad.alive.store(false, Relaxed);
}

/// A report read as an Xbox pad: the full reports by cable and Bluetooth, and the short ones a pad sends by
/// Bluetooth before its calibration was asked for.
fn parse(kind: Kind, bluetooth: bool, r: &[u8]) -> Option<XINPUT_GAMEPAD> {
    let (base, triggers_first) = match (kind, bluetooth, *r.first()?) {
        (_, true, 0x01) | (Kind::DualShock4, false, 0x01) => (1, false),
        (Kind::DualShock4, true, 0x11) => (3, false),
        (Kind::DualSense, false, 0x01) => (1, true),
        (Kind::DualSense, true, 0x31) => (2, true),
        _ => return None,
    };
    let at = |i: usize| r.get(base + i).copied();
    let (lx, ly, rx, ry) = (at(0)?, at(1)?, at(2)?, at(3)?);
    let (lt, rt, b0, b1, b2) = if triggers_first { (at(4)?, at(5)?, at(7)?, at(8)?, at(9)?) } else { (at(7)?, at(8)?, at(4)?, at(5)?, at(6)?) };
    let mut buttons = match b0 & 0x0f {
        0 => XINPUT_GAMEPAD_DPAD_UP,
        1 => XINPUT_GAMEPAD_DPAD_UP | XINPUT_GAMEPAD_DPAD_RIGHT,
        2 => XINPUT_GAMEPAD_DPAD_RIGHT,
        3 => XINPUT_GAMEPAD_DPAD_DOWN | XINPUT_GAMEPAD_DPAD_RIGHT,
        4 => XINPUT_GAMEPAD_DPAD_DOWN,
        5 => XINPUT_GAMEPAD_DPAD_DOWN | XINPUT_GAMEPAD_DPAD_LEFT,
        6 => XINPUT_GAMEPAD_DPAD_LEFT,
        7 => XINPUT_GAMEPAD_DPAD_UP | XINPUT_GAMEPAD_DPAD_LEFT,
        _ => 0,
    };
    for (byte, bit, button) in [
        (b0, 0x10, XINPUT_GAMEPAD_X),
        (b0, 0x20, XINPUT_GAMEPAD_A),
        (b0, 0x40, XINPUT_GAMEPAD_B),
        (b0, 0x80, XINPUT_GAMEPAD_Y),
        (b1, 0x01, XINPUT_GAMEPAD_LEFT_SHOULDER),
        (b1, 0x02, XINPUT_GAMEPAD_RIGHT_SHOULDER),
        (b1, 0x10, XINPUT_GAMEPAD_BACK),
        (b1, 0x20, XINPUT_GAMEPAD_START),
        (b1, 0x40, XINPUT_GAMEPAD_LEFT_THUMB),
        (b1, 0x80, XINPUT_GAMEPAD_RIGHT_THUMB),
        (b2, 0x02, XINPUT_GAMEPAD_BACK),
    ] {
        if byte & bit != 0 {
            buttons |= button;
        }
    }
    let axis = |v: u8| ((i32::from(v) - 128) * 32767 / 127).clamp(-32767, 32767) as i16;
    Some(XINPUT_GAMEPAD {
        wButtons: buttons,
        bLeftTrigger: lt,
        bRightTrigger: rt,
        sThumbLX: axis(lx),
        sThumbLY: axis(ly).saturating_neg(),
        sThumbRX: axis(rx),
        sThumbRY: axis(ry).saturating_neg(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_paths_and_a_report() {
        assert_eq!(kind_of(r"\\?\HID#VID_054C&PID_09CC&MI_03#x"), Some(Kind::DualShock4));
        assert_eq!(kind_of(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#x"), Some(Kind::DualSense));
        assert_eq!(kind_of(r"\\?\HID#VID_045E&PID_0B12#x"), None);
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[1..5].copy_from_slice(&[128, 0, 128, 128]);
        r[8] = 0x20 | 8; // cross
        r[9] = 0x20; // options
        let g = parse(Kind::DualSense, false, &r).unwrap();
        assert_eq!(g.wButtons, XINPUT_GAMEPAD_A | XINPUT_GAMEPAD_START);
        assert_eq!(g.sThumbLY, 32767);
    }
}
