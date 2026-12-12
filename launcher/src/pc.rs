//! What this PC is and has: the card, Direct3D 12, the screen's modes, memory, running programs.

use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;

/// `WTV_TESTE_FORA_DA_TELA=1`, for tests made while the player plays: the window opens out of the screen and
/// without the focus, no box asks or tells anything (a question is a no, but the one of uninstalling), and only a
/// launcher that is this very program is opened again. Those it opens inherit it.
pub fn testing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("WTV_TESTE_FORA_DA_TELA").is_some_and(|v| v == "1"))
}

/// This program's SHA-256 as it was when it started: once an update renamed it, Windows still gives the old path,
/// where the new one is.
pub fn own_sha() -> Option<String> {
    static SUM: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    SUM.get_or_init(|| std::env::current_exe().ok().and_then(|me| sha256(&me).ok())).clone()
}

/// UTC as written by GitHub (`2026-12-02T03:10:00Z`), as the day it was here.
pub fn local_day(iso: &str) -> Option<String> {
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let n = |from: usize, to: usize| iso.get(from..to)?.parse::<u16>().ok();
    // SAFETY: a plain structure.
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    (utc.wYear, utc.wMonth, utc.wDay) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    (utc.wHour, utc.wMinute) = (n(11, 13).unwrap_or(12), n(14, 16).unwrap_or(0));
    // SAFETY: both are SYSTEMTIMEs; no zone given is this PC's.
    let mut here: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let t = if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut here) } != 0 { here } else { utc };
    Some(format!("{:02}/{:02}/{:04}", t.wDay, t.wMonth, t.wYear))
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Who made the card.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Maker {
    #[default]
    Other,
    Nvidia,
    Amd,
    Intel,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    pub driver: String,
    pub nvidia: bool,
    pub maker: Maker,
    /// Its own memory, in MB (0: Windows does not say).
    pub memory_mb: u64,
}

/// The number written after `word` in `name` (`rtx 5070` gives 5070).
fn number_after(name: &str, word: &str) -> Option<u32> {
    let at = name.find(word)? + word.len();
    let digits: String = name[at..].trim_start().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

impl Card {
    /// The card's family as players know it (and its architecture).
    pub fn family(&self) -> String {
        // (The marks go: "Arc(TM) B580" is an Arc B.)
        let n = self.name.to_lowercase().replace("(tm)", "").replace("(r)", "");
        let named = match self.maker {
            Maker::Nvidia => match (number_after(&n, "rtx"), number_after(&n, "gtx")) {
                (Some(x), _) if (5000..6000).contains(&x) => "RTX 50 (Blackwell)",
                (Some(x), _) if (4000..5000).contains(&x) => "RTX 40 (Ada Lovelace)",
                (Some(x), _) if (3000..4000).contains(&x) => "RTX 30 (Ampere)",
                (Some(x), _) if (2000..3000).contains(&x) => "RTX 20 (Turing)",
                (Some(_), _) => "RTX",
                (_, Some(x)) if (1600..1700).contains(&x) => "GTX 16 (Turing, sem RT)",
                (_, Some(x)) if (1000..1100).contains(&x) => "GTX 10 (Pascal)",
                _ => "NVIDIA",
            },
            Maker::Amd => match number_after(&n, "rx") {
                Some(x) if (9000..10000).contains(&x) => "RX 9000 (RDNA 4)",
                Some(x) if (7000..8000).contains(&x) => "RX 7000 (RDNA 3)",
                Some(x) if (6000..7000).contains(&x) => "RX 6000 (RDNA 2)",
                Some(x) if (5000..6000).contains(&x) => "RX 5000 (RDNA 1)",
                Some(_) => "Radeon (GCN)",
                None if n.contains("vega") => "Radeon Vega (GCN)",
                None => "Radeon integrada",
            },
            Maker::Intel if n.contains("arc") && number_after(&n, "arc b").is_some() => "Arc B (Battlemage)",
            Maker::Intel if n.contains("arc") => "Arc A (Alchemist)",
            Maker::Intel => "Intel integrada",
            Maker::Other => "",
        };
        named.to_owned()
    }
    /// Whether DLSS can run on it: an NVIDIA RTX.
    pub fn rtx(&self) -> bool {
        self.maker == Maker::Nvidia && self.name.to_lowercase().contains("rtx")
    }
    /// Whether AMD's driver can raise FSR 3.1 to FSR 4 on it: a Radeon RX 9000 (RDNA 4).
    pub fn rdna4(&self) -> bool {
        self.maker == Maker::Amd && number_after(&self.name.to_lowercase(), "rx").is_some_and(|x| (9000..10000).contains(&x))
    }
    /// Where its maker gives drivers.
    pub fn driver_site(&self) -> &'static str {
        match self.maker {
            Maker::Nvidia => "https://www.nvidia.com/drivers",
            Maker::Amd => "https://www.amd.com/support",
            Maker::Intel => "https://www.intel.com/content/www/us/en/download-center/home.html",
            Maker::Other => "https://www.catalog.update.microsoft.com",
        }
    }
}

/// A string of a key under HKEY_LOCAL_MACHINE.
fn reg(key: &str, name: &str) -> Option<String> {
    let mut data = [0u16; 512];
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: both names end in zero, and `size` is what `data` holds.
    let got = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (got == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&data[..(size as usize / 2).saturating_sub(1)]))
}

/// A number of a key under HKEY_LOCAL_MACHINE, of four or eight bytes, whatever its type.
fn reg_number(key: &str, name: &str) -> Option<u64> {
    let mut data = [0u8; 8];
    let mut size = data.len() as u32;
    // SAFETY: both names end in zero, and `size` is what `data` holds.
    let got = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_ANY,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (got == ERROR_SUCCESS && (size == 4 || size == 8)).then(|| u64::from_le_bytes(data))
}

/// The display driver's card: the one with the most memory of its own (a card before the processor's graphics),
/// then NVIDIA, AMD, Intel.
pub fn card() -> Card {
    let mut best = Card::default();
    let mut rank = (0, 0);
    for n in 0..16 {
        let key = format!(r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{n:04}");
        let Some(id) = reg(&key, "MatchingDeviceId") else { continue };
        let id = id.to_lowercase();
        let maker = if id.contains("ven_10de") {
            Maker::Nvidia
        } else if id.contains("ven_1002") {
            Maker::Amd
        } else if id.contains("ven_8086") {
            Maker::Intel
        } else {
            Maker::Other
        };
        let by_maker = match maker {
            Maker::Nvidia => 4,
            Maker::Amd => 3,
            Maker::Intel => 2,
            Maker::Other => u32::from(id.starts_with("pci")),
        };
        let memory = reg_number(&key, "HardwareInformation.qwMemorySize")
            .or_else(|| reg_number(&key, "HardwareInformation.MemorySize"))
            .unwrap_or(0);
        // (The processor's graphics has a few hundred MB of its own; a card, GBs.)
        let now = (u32::from(memory >= 2 << 30), by_maker);
        if by_maker > 0 && now > rank {
            rank = now;
            best = Card {
                name: reg(&key, "DriverDesc").unwrap_or_default(),
                driver: reg(&key, "DriverVersion").unwrap_or_default(),
                nvidia: maker == Maker::Nvidia,
                maker,
                memory_mb: memory >> 20,
            };
        }
    }
    best
}

/// The highest Direct3D 12 level of the card Windows draws with (none: no Direct3D 12 at all). Asks Direct3D
/// itself, without making anything.
pub fn dx12() -> Option<&'static str> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    type Create = unsafe extern "system" fn(*mut core::ffi::c_void, i32, *const windows_sys::core::GUID, *mut *mut core::ffi::c_void) -> i32;
    const DEVICE: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x189819f1_1db6_4b57_be54_1821339b85f7);
    // SAFETY: the library is Windows' own; the function is called as Direct3D declares it, and with no place for a
    // device it only says whether one could be made.
    unsafe {
        let lib = LoadLibraryW(wide("d3d12.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        let create: Create = std::mem::transmute(GetProcAddress(lib, c"D3D12CreateDevice".as_ptr().cast())?);
        for (level, name) in [(0xc200, "12_2"), (0xc100, "12_1"), (0xc000, "12_0"), (0xb100, "11_1"), (0xb000, "11_0")] {
            if create(std::ptr::null_mut(), level, &DEVICE, std::ptr::null_mut()) >= 0 {
                return Some(name);
            }
        }
        None
    }
}

/// The screen's modes: the one now, and each size with its rates (largest first).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Modes {
    pub now: (u32, u32, u32),
    pub all: Vec<(u32, u32, Vec<u32>)>,
}

impl Modes {
    /// The rates of a size (`2560x1440`), or of the one now.
    pub fn rates(&self, size: &str) -> Vec<u32> {
        let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?))).unwrap_or((self.now.0, self.now.1));
        self.all.iter().find(|m| m.0 == w && m.1 == h).map(|m| m.2.clone()).unwrap_or_default()
    }
}

/// What Windows lists for the main screen (as its own settings do: colour of 24 bits or more, not interlaced).
pub fn modes() -> Modes {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let blank = || {
        // SAFETY: a plain structure; its size is set as the call asks.
        let mut m: DEVMODEW = unsafe { std::mem::zeroed() };
        m.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        m
    };
    let mut out = Modes::default();
    let mut m = blank();
    // SAFETY: no device's name is the main screen; `m` is a DEVMODEW of the size it says.
    if unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut m) } != 0 {
        out.now = (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency);
    }
    let mut found: Vec<(u32, u32, u32)> = Vec::new();
    for n in 0..4096 {
        let mut m = blank();
        // SAFETY: as above.
        if unsafe { EnumDisplaySettingsW(std::ptr::null(), n, &mut m) } == 0 {
            break;
        }
        // SAFETY: a display's mode fills this half of the union.
        let interlaced = unsafe { m.Anonymous2.dmDisplayFlags } & 2 != 0;
        if m.dmBitsPerPel >= 24 && m.dmDisplayFrequency > 1 && !interlaced && m.dmPelsWidth >= 800 {
            found.push((m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency));
        }
    }
    // (As Windows' own list: by width, then height, the largest first.)
    found.sort_by_key(|m| std::cmp::Reverse(*m));
    found.dedup();
    for (w, h, hz) in found {
        match out.all.last_mut() {
            Some(last) if last.0 == w && last.1 == h => last.2.push(hz),
            _ => out.all.push((w, h, vec![hz])),
        }
    }
    out
}

/// RAM, and RAM with the paging file, in GB.
pub fn memory() -> (f64, f64) {
    // SAFETY: a plain structure; its length is set as the call asks.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `m` is a MEMORYSTATUSEX of that length.
    unsafe { GlobalMemoryStatusEx(&mut m) };
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    // (Some of the RAM is the hardware's own: 16 GB are there as 15 and a bit.)
    (gb(m.ullTotalPhys).ceil(), gb(m.ullTotalPageFile))
}

/// GB free where `path` is (or will be).
pub fn free_gb(path: &Path) -> Option<f64> {
    let there = path.ancestors().find(|p| p.is_dir())?;
    let mut free = 0u64;
    // SAFETY: the path ends in zero; the other two results are not asked for.
    let got = unsafe {
        GetDiskFreeSpaceExW(wide_path(there).as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (got != 0).then_some(free as f64 / (1u64 << 30) as f64)
}

/// Which of `names` (with `.exe`, in any case) run now, in lower case.
pub fn running(names: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    // SAFETY: the snapshot is closed below; `e` has its size set.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase();
            // (The engine's name has capitals: compared as they were, it was never found running.)
            if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) && !found.contains(&name) {
                found.push(name);
            }
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    found
}

/// A program of Windows itself (curl and tar come with it), never one of the same name elsewhere.
pub fn system(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(name)
}

pub fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// A file's SHA-256, in hex.
pub fn sha256(path: &Path) -> std::io::Result<String> {
    sha256_of(&mut std::fs::File::open(path)?)
}

/// The SHA-256 of what `file` reads, in hex.
pub fn sha256_of(file: &mut impl Read) -> std::io::Result<String> {
    let mut part = vec![0u8; 1 << 20];
    let mut sum = [0u8; 32];
    let bad = || std::io::Error::other("BCrypt");
    // SAFETY: the hash object is made, fed from `part` and destroyed here; `sum` is as long as a SHA-256.
    unsafe {
        let mut hash: BCRYPT_HASH_HANDLE = std::ptr::null_mut();
        if BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, std::ptr::null_mut(), 0, std::ptr::null(), 0, 0) != 0 {
            return Err(bad());
        }
        let got = loop {
            match file.read(&mut part) {
                Ok(0) => break Ok(()),
                Ok(n) if BCryptHashData(hash, part.as_ptr(), n as u32, 0) == 0 => {}
                Ok(_) => break Err(bad()),
                Err(e) => break Err(e),
            }
        };
        let ended = BCryptFinishHash(hash, sum.as_mut_ptr(), 32, 0);
        BCryptDestroyHash(hash);
        got?;
        if ended != 0 {
            return Err(bad());
        }
    }
    Ok(sum.iter().map(|b| format!("{b:02x}")).collect())
}

fn local_time() -> SYSTEMTIME {
    // SAFETY: a plain structure the call fills.
    unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    }
}

/// The hour and minute here.
pub fn hour_minute() -> (u16, u16) {
    let t = local_time();
    (t.wHour, t.wMinute)
}

/// `20261130_2345`.
/// The second of the minute now.
pub fn second() -> u16 {
    local_time().wSecond
}

pub fn stamp() -> String {
    let t = local_time();
    format!("{:04}{:02}{:02}_{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

/// `30/11/2026 23:45`.
pub fn now_text() -> String {
    let t = local_time();
    format!("{:02}/{:02}/{:04} {:02}:{:02}", t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute)
}

/// Windows' build (22000 and up: Windows 11).
pub fn windows_build() -> u32 {
    reg(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|b| b.trim().parse().ok()).unwrap_or(0)
}

/// A program's or library's version, as its properties show it.
pub fn file_version(path: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
    let name = wide_path(path);
    // SAFETY: the block is as long as Windows said; what it points into lies in it.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        if GetFileVersionInfoW(name.as_ptr(), 0, size, block.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(block.as_ptr().cast(), wide("\\").as_ptr(), &mut info, &mut len) == 0 || info.is_null() {
            return None;
        }
        let f = &*(info as *const VS_FIXEDFILEINFO);
        Some(format!("{}.{}.{}.{}", f.dwFileVersionMS >> 16, f.dwFileVersionMS & 0xFFFF, f.dwFileVersionLS >> 16, f.dwFileVersionLS & 0xFFFF))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_known_by_its_name() {
        let card = |maker, name: &str| Card { name: name.into(), maker, nvidia: maker == Maker::Nvidia, ..Card::default() };
        assert_eq!(card(Maker::Nvidia, "NVIDIA GeForce RTX 5070").family(), "RTX 50 (Blackwell)");
        assert!(card(Maker::Nvidia, "NVIDIA GeForce RTX 5070").rtx());
        assert!(!card(Maker::Nvidia, "NVIDIA GeForce GTX 1660 SUPER").rtx());
        assert_eq!(card(Maker::Nvidia, "NVIDIA GeForce GTX 1660 SUPER").family(), "GTX 16 (Turing, sem RT)");
        assert_eq!(card(Maker::Amd, "AMD Radeon RX 7900 XTX").family(), "RX 7000 (RDNA 3)");
        assert!(card(Maker::Amd, "AMD Radeon RX 9070 XT").rdna4());
        assert!(!card(Maker::Amd, "AMD Radeon RX 7900 XTX").rdna4());
        assert_eq!(card(Maker::Amd, "AMD Radeon(TM) Graphics").family(), "Radeon integrada");
        assert_eq!(card(Maker::Intel, "Intel(R) Arc(TM) B580 Graphics").family(), "Arc B (Battlemage)");
        assert_eq!(card(Maker::Intel, "Intel(R) UHD Graphics 770").family(), "Intel integrada");
    }

    #[test]
    fn the_rates_of_a_size() {
        let m = Modes { now: (2560, 1440, 165), all: vec![(2560, 1440, vec![165, 144, 60]), (1920, 1080, vec![144, 60])] };
        assert_eq!(m.rates("1920x1080"), [144, 60]);
        assert_eq!(m.rates(""), [165, 144, 60]);
        assert!(m.rates("800x600").is_empty());
    }

    #[test]
    fn a_sha256_is_the_known_one() {
        let file = std::env::temp_dir().join(format!("wtv-sha-{}", std::process::id()));
        std::fs::write(&file, "abc").unwrap();
        let got = sha256(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!(got, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
