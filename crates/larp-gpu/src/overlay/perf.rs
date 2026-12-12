//! Welcome to Vice's overlay (10/12, made anew): a pill in a corner of the output. Each of the
//! title's frames is timed here: the time goes to the performance diary (`crate::diario`, always)
//! and, while the pill shows, to its painter (`super::painted`). F3 (and F9) go through its sizes:
//! the pill (the rate, the 1 % low of the last minute and a line of the last frames' times, green
//! while steady, amber while it hitches), the pill with the memory (the game's RAM and the card's)
//! and off. `LARP_PERF_OVERLAY` (`mini`, `1`/`medium`) shows it from the start.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

/// The overlay's size: off, the pill, and the pill with the memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Small = 1,
    Medium = 2,
}

impl Size {
    pub fn of(n: u32) -> Size {
        match n % 3 {
            1 => Size::Small,
            2 => Size::Medium,
            _ => Size::Off,
        }
    }
}

/// Presses so far (the size is this modulo 3), with the environment's start size; [`UNREAD`] until
/// the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = match std::env::var("LARP_PERF_OVERLAY").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => Size::Off,
        "mini" | "small" => Size::Small,
        _ => Size::Medium,
    };
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// The overlay's size now.
pub fn size() -> Size {
    Size::of(toggles())
}

static HELD: AtomicBool = AtomicBool::new(false);

/// F3 or F9 seen held or not: a press shows the next size.
pub fn key(held: bool) {
    if HELD.swap(held, Ordering::AcqRel) != held && held {
        toggle();
    }
}

/// F3 and F9 read while the game's window has the focus, at most every 50 ms: the title does not
/// poll its input at every moment (at the start, while it loads).
fn poll_key() {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1;
    let last = LAST.load(Ordering::Relaxed);
    if last != 0 && now - last < 50 {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    // SAFETY: plain queries of the foreground window and the keys' state.
    let ours = unsafe {
        let window = GetForegroundWindow();
        !window.is_invalid() && GetWindowThreadProcessId(window, Some(&mut pid)) != 0 && pid == std::process::id()
    };
    if ours {
        // SAFETY: as above.
        key([0x72, 0x78].iter().any(|&vk| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0));
    }
}

/// The next size: the pill, the pill with the memory, off.
pub fn toggle() {
    toggles();
    let now = Size::of(TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1));
    super::painted::sized(now);
}

/// The overlay at `size` from now on (an option): as the key would after enough presses.
pub fn set_size(size: Size) {
    let t = toggles();
    let ahead = (size as u32 + 3 - t % 3) % 3;
    if ahead == 0 {
        return;
    }
    TOGGLES.store(t + ahead, Ordering::Release);
    super::painted::sized(size);
}

/// The process's memory in the PC's (its working set), and the PC's memory in use and in all, in
/// bytes (0 where not read).
pub(crate) fn ram() -> (u64, u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: our own process; a sized structure the call fills in.
    let resident = if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0 { c.WorkingSetSize as u64 } else { 0 };
    // SAFETY: plain data the call fills in.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: a sized structure.
    let (used, all) = if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys) } else { (0, 0) };
    (resident, used, all)
}

/// Frame generation now: frames shown for each of the title's (0: off), its name, whether it is
/// AMD's, and whether Streamline presents the generated frames (our presents then count only the
/// title's).
pub(crate) fn generation() -> (u32, &'static str, bool, bool) {
    if crate::slfg::live() {
        let n = crate::slfg::shown_per_frame();
        return if n > 1 { (n, "DLSS", false, true) } else { (0, "", false, true) };
    }
    match crate::dlssfg::running() {
        Some(g) => (
            crate::dlssfg::generated_each() + 1,
            g.name(),
            matches!(g, crate::dlssfg::Generator::Fsr | crate::dlssfg::Generator::Ditto),
            false,
        ),
        None => (0, "", false, false),
    }
}

/// Swap chain presents so far, on either path.
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits: the card's busy share in percent
/// (NaN while not known) and the megabytes a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: Option<f64>, copied_mb: f64) {
    BUSY.store((busy_percent.unwrap_or(f64::NAN) as f32).to_bits(), Ordering::Relaxed);
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

/// The card's busy share of the last second, percent.
pub(crate) fn busy() -> Option<f32> {
    let b = f32::from_bits(BUSY.load(Ordering::Relaxed));
    (!b.is_nan()).then_some(b)
}

/// When the last of the title's frames reached the present.
static LAST_FRAME: Mutex<Option<Instant>> = Mutex::new(None);

/// One of the title's frames reached the host's present (on either path).
pub(crate) fn frame() {
    poll_key();
    let at = Instant::now();
    let ms = LAST_FRAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(at)
        .map_or(0.0, |last| at.duration_since(last).as_secs_f32() * 1000.0);
    crate::diario::frame(ms);
    let size = size();
    if size != Size::Off {
        super::painted::frame(ms, PRESENTS.load(Ordering::Relaxed), size);
    }
}
