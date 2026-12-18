//! The native start, in `d3d12_xs.dll`.
//!
//! Windows maps the title's own executable as the process' main program and
//! loads the Xbox DLLs it imports from its folder: ours. While it does,
//! before any of the title's code can run, [`DllMain`]:
//!
//! - writes a jump to [`entrada_nativa`] over the first bytes of the title's
//!   entry (they are put back before the engine runs the entry itself);
//! - empties the title's TLS callback list, so Windows calls none of them
//!   (the engine calls them, from the title's file, as `larp.exe` does);
//! - gives the main program the two exports Direct3D 12's loader asks it
//!   for (`D3D12SDKVersion`, `D3D12SDKPath`: the Agility SDK's runtime in
//!   `D3D12\` beside it), forwarded to ours (`agility.rs`).
//!
//! Then Windows calls the title's entry, which is ours: on the main thread,
//! with every DLL loaded and the loader's lock free, it runs the engine as
//! `larp run --execute <exe>` does (`run::run_attached`).
//!
//! Beside the executable, `nativo.ini`, a line each (all optional):
//!
//! - `jogo=<path>`: the title's own `game_scarlett_master.exe`, in its
//!   package folder (the folder is `G:`); none: this executable itself,
//!   which then has to be in the package folder;
//! - `console=series-s` or `series-x` (none: the settings menu's choice);
//! - `executar=0` to bind the title and stop (a run that runs none of its
//!   code); anything else, or none, runs it;
//! - `registro=<path>`: the log (none: `logs\nativo_<date>_<time>.log`
//!   beside, unless the process was given an output already);
//! - any other `NAME=value`: that environment variable, unless the process
//!   was given it.
//!
//! `#` or `;` begins a comment line. `LARP_NATIVO=0` in the environment
//! leaves the start to Windows (the title then calls the Xbox DLLs before
//! the engine filled their tables, and stops at once).

use std::io::Write as _;
use std::os::windows::io::IntoRawHandle as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::core::BOOL;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

use crate::{Console, Unimplemented};

const SETTINGS: &str = "nativo.ini";
/// `jmp qword ptr [rip+0]` and the address: what goes over the title's entry.
const JUMP_LEN: usize = 14;

/// The main program's base, once [`DllMain`] took its entry (0: it did not).
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The bytes of the title's entry under our jump.
static mut ENTRY_BYTES: [u8; JUMP_LEN] = [0; JUMP_LEN];
static ENTRY_AT: AtomicUsize = AtomicUsize::new(0);
/// Whether the run asked to run the title (and so shows why it did not).
static SHOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const DLL_PROCESS_ATTACH: u32 = 1;

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_module: HMODULE, reason: u32, _reserved: *mut core::ffi::c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH && !switched_off() {
        // SAFETY: the process is starting: the loader maps and initialises
        // the main program's DLLs, and no code of the title has run.
        unsafe { take_the_start() };
    }
    1
}

/// `LARP_NATIVO=0`, read without the standard library (the loader's lock
/// is held).
fn switched_off() -> bool {
    use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
    let name: Vec<u16> = "LARP_NATIVO\0".encode_utf16().collect();
    let mut value = [0u16; 4];
    // SAFETY: a NUL-terminated name and a buffer of its length.
    let n = unsafe { GetEnvironmentVariableW(name.as_ptr(), value.as_mut_ptr(), value.len() as u32) };
    n == 1 && value[0] == b'0' as u16
}

fn read_u16(at: usize) -> u16 {
    // SAFETY: callers read inside the main program's mapped headers.
    unsafe { (at as *const u16).read_unaligned() }
}
fn read_u32(at: usize) -> u32 {
    // SAFETY: as above.
    unsafe { (at as *const u32).read_unaligned() }
}
fn read_u64(at: usize) -> u64 {
    // SAFETY: as above.
    unsafe { (at as *const u64).read_unaligned() }
}

/// Writes `bytes` at `at` in the main program, through a writable view of
/// its page(s), then puts the protection back.
///
/// # Safety
/// `at..at + bytes.len()` lies in the main program's mapped image, and no
/// other thread runs what is written.
unsafe fn write(at: usize, bytes: &[u8], code: bool) -> bool {
    let mut old = 0;
    let new = if code { PAGE_EXECUTE_READWRITE } else { PAGE_READWRITE };
    // SAFETY: the range is mapped (the caller's word).
    if unsafe { VirtualProtect(at as _, bytes.len(), new, &mut old) } == 0 {
        return false;
    }
    // SAFETY: writable now.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
    // SAFETY: the protection we changed; our own write to code.
    unsafe {
        VirtualProtect(at as _, bytes.len(), old, &mut old);
        if code {
            FlushInstructionCache(GetCurrentProcess(), at as _, bytes.len());
        }
    }
    true
}

/// [`DllMain`]'s work. Only plain memory writes: the loader's lock is held.
///
/// # Safety
/// While the process starts, before the main program's code runs.
unsafe fn take_the_start() {
    // SAFETY: a plain query: the main program.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    if base == 0 || read_u16(base) != 0x5a4d {
        return;
    }
    let nt = base + read_u32(base + 0x3c) as usize;
    if read_u32(nt) != 0x4550 || read_u16(nt + 24) != 0x20b {
        return;
    }
    let opt = nt + 24;
    let entry_rva = read_u32(opt + 16) as usize;
    // Only a main program that imports `d3d12_xs.dll` is the title: any
    // other that loads this DLL (`rundll32` for the launcher's tools, a
    // test) is left alone.
    if entry_rva == 0 || !imports_us(base, opt) {
        return;
    }
    let entry = base + entry_rva;
    // SAFETY: the entry's first bytes are in the mapped image.
    unsafe {
        let saved = &mut *std::ptr::addr_of_mut!(ENTRY_BYTES);
        std::ptr::copy_nonoverlapping(entry as *const u8, saved.as_mut_ptr(), JUMP_LEN);
    }
    let mut jump = [0u8; JUMP_LEN];
    jump[..6].copy_from_slice(&[0xff, 0x25, 0, 0, 0, 0]);
    jump[6..].copy_from_slice(&(entrada_nativa as usize as u64).to_le_bytes());
    // SAFETY: the entry is in the image, and the title runs nothing yet.
    if !unsafe { write(entry, &jump, true) } {
        return;
    }
    ENTRY_AT.store(entry, Relaxed);
    BASE.store(base, Relaxed);

    // The TLS callbacks: an empty list (its first slot 0) for Windows.
    let directories = opt + 112;
    let tls_rva = read_u32(directories + 9 * 8) as usize;
    if tls_rva != 0 {
        let list = read_u64(base + tls_rva + 24) as usize;
        if list != 0 && read_u64(list) != 0 {
            // SAFETY: the list is in the image (Windows relocated its address).
            unsafe { write(list, &0u64.to_le_bytes(), false) };
        }
    }

    // The Agility SDK's two exports, if the title has no exports of its own.
    if read_u32(directories) == 0 {
        // SAFETY: as above.
        unsafe { give_exports(base, opt) };
    }
}

/// Whether the main program's import directory names `d3d12_xs.dll`.
fn imports_us(base: usize, opt: usize) -> bool {
    let rva = read_u32(opt + 112 + 8) as usize;
    if rva == 0 {
        return false;
    }
    let mut at = base + rva;
    // Each descriptor is 20 bytes; its name RVA is at 12; a zero one ends it.
    while read_u32(at + 12) != 0 {
        let name = base + read_u32(at + 12) as usize;
        // SAFETY: a NUL-terminated name in the mapped image.
        let name = unsafe { std::ffi::CStr::from_ptr(name as *const core::ffi::c_char) }.to_bytes();
        if name.eq_ignore_ascii_case(b"d3d12_xs.dll") {
            return true;
        }
        at += 20;
    }
    false
}

/// Writes an export directory into the free end of the main program's first
/// page (after its headers, before its first section) with
/// `D3D12SDKPath` and `D3D12SDKVersion` forwarded to this DLL's, and points
/// the main program's export entry at it.
///
/// # Safety
/// As [`take_the_start`].
unsafe fn give_exports(base: usize, opt: usize) {
    const AT: usize = 0xd00;
    const SIZE: usize = 0x300;
    let nt = opt - 24;
    let headers = read_u32(opt + 60) as usize;
    let sections = read_u16(nt + 6) as usize;
    let table = opt + read_u16(nt + 20) as usize;
    let first = (0..sections).map(|i| read_u32(table + 40 * i + 12) as usize).min().unwrap_or(0);
    if headers > AT || first < AT + SIZE {
        return;
    }
    // SAFETY: inside the first page, mapped with the headers.
    if unsafe { std::slice::from_raw_parts((base + AT) as *const u8, SIZE) }.iter().any(|&b| b != 0) {
        return;
    }
    let mut d = vec![0u8; SIZE];
    let mut strings = 0x40usize;
    let mut put = |d: &mut Vec<u8>, s: &[u8]| -> u32 {
        let at = strings;
        d[at..at + s.len()].copy_from_slice(s);
        strings += s.len() + 1;
        (AT + at) as u32
    };
    let name = put(&mut d, b"game_scarlett_master.exe");
    let path_name = put(&mut d, b"D3D12SDKPath");
    let version_name = put(&mut d, b"D3D12SDKVersion");
    let path_to = put(&mut d, b"d3d12_xs.D3D12SDKPath");
    let version_to = put(&mut d, b"d3d12_xs.D3D12SDKVersion");
    let w32 = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    w32(&mut d, 12, name);
    w32(&mut d, 16, 1); // ordinal base
    w32(&mut d, 20, 2); // functions
    w32(&mut d, 24, 2); // names
    w32(&mut d, 28, (AT + 0x28) as u32);
    w32(&mut d, 32, (AT + 0x30) as u32);
    w32(&mut d, 36, (AT + 0x38) as u32);
    // Names in ascending order ("...Path" < "...Version"); each function is
    // a forwarder (its address lies inside the directory).
    w32(&mut d, 0x28, path_to);
    w32(&mut d, 0x2c, version_to);
    w32(&mut d, 0x30, path_name);
    w32(&mut d, 0x34, version_name);
    d[0x38..0x3a].copy_from_slice(&0u16.to_le_bytes());
    d[0x3a..0x3c].copy_from_slice(&1u16.to_le_bytes());
    // SAFETY: the free end of the first page, checked above.
    if !unsafe { write(base + AT, &d, false) } {
        return;
    }
    let mut entry = [0u8; 8];
    entry[..4].copy_from_slice(&(AT as u32).to_le_bytes());
    entry[4..].copy_from_slice(&(SIZE as u32).to_le_bytes());
    // SAFETY: the export entry of the data directories, in the headers.
    unsafe { write(opt + 112, &entry, false) };
}

/// Where the title's entry jumps: the main thread, every DLL loaded.
extern "system" fn entrada_nativa() -> ! {
    // The title's own entry, back for the engine to run.
    let entry = ENTRY_AT.load(Relaxed);
    // SAFETY: the bytes we took from there, before any thread of the title.
    unsafe {
        let saved = &*std::ptr::addr_of!(ENTRY_BYTES);
        write(entry, saved, true);
    }
    let code = match start() {
        Ok(()) => 0,
        Err(e) => {
            let text = format!("{e:#}");
            eprintln!("nativo         not started: {text}");
            if SHOW.load(Relaxed) {
                let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
                let (body, title) = (wide(&format!("O jogo não abriu.\n\n{text}")), wide("Welcome to Vice"));
                // SAFETY: two NUL-terminated strings; no owner window.
                unsafe { MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
            }
            1
        }
    };
    let _ = std::io::stdout().flush();
    // SAFETY: the end of the process.
    unsafe { ExitProcess(code) }
}

struct Settings {
    game: PathBuf,
    console: Option<Console>,
    execute: bool,
    log: Option<PathBuf>,
}

fn start() -> Result<()> {
    let exe = std::env::current_exe().context("o caminho do exe")?;
    let dir = exe.parent().context("a pasta do exe")?.to_owned();
    let base = BASE.load(Relaxed);
    let settings = read_settings(&dir.join(SETTINGS), &exe)?;
    SHOW.store(settings.execute, Relaxed);
    if settings.log.is_some() || !has_output() {
        log_to(settings.log.clone().unwrap_or_else(|| default_log(&dir)));
    }
    crate::welcome::launcher_keys();
    crate::agility::choose();
    larp_core::logging::init();
    larp_core::i18n::initialize(None);
    println!("native         {} at {base:#x}, the title's own file {}", exe.display(), settings.game.display());
    same_build(base, &settings.game)?;
    // NVIDIA's shader heap from the F1 menu: this DLL's own tool, through
    // `rundll32` (the title's executable takes no command).
    crate::comando::tool_for_menu();
    // After `--`, the title's own arguments (a relaunch the title asks for
    // passes them so).
    let title_args: Vec<String> = std::env::args().skip_while(|a| a != "--").skip(1).collect();
    // Mods load before the title starts, as VODKA's `run` does.
    if settings.execute {
        crate::mods::start_ultrawide(settings.game.parent());
        crate::mods::load_mods();
    }
    let (stream, card) = (None, None);
    crate::run::run_attached(
        base,
        &settings.game,
        Unimplemented::Trap,
        false,
        settings.execute,
        // Welcome to Vice: Series S unless the settings say otherwise.
        settings.console.unwrap_or(Console::SeriesS),
        stream,
        card,
        &title_args,
    )
}

fn read_settings(path: &Path, exe: &Path) -> Result<Settings> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let (mut game, mut console, mut execute, mut log) = (None, None, true, None);
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "jogo" if !value.is_empty() => game = Some(PathBuf::from(value)),
            "console" => {
                console = match value {
                    "series-s" => Some(Console::SeriesS),
                    "series-x" => Some(Console::SeriesX),
                    _ => None,
                }
            }
            "executar" => execute = value != "0",
            "registro" if !value.is_empty() => log = Some(PathBuf::from(value)),
            name if plain_name(name) => {
                if std::env::var_os(name).is_none() {
                    // SAFETY: the process' main thread, before any thread of
                    // ours or of the title's is made.
                    unsafe { std::env::set_var(name, value) };
                }
            }
            _ => {}
        }
    }
    Ok(Settings { game: game.unwrap_or_else(|| exe.to_owned()), console, execute, log })
}

/// A name an environment variable can have.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether the process was given somewhere to write (started from a console
/// or with its output sent to a file; not by a double click).
fn has_output() -> bool {
    // SAFETY: a plain query.
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    !handle.is_null() && handle as isize != -1
}

fn default_log(dir: &Path) -> PathBuf {
    // SAFETY: a plain query into a value of ours.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    dir.join("logs").join(format!(
        "GTAVI_{:04}{:02}{:02}_{:02}{:02}{:02}.log",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    ))
}

/// Sends the process' output and errors to `path` (the engine writes both).
fn log_to(path: PathBuf) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(file) = std::fs::File::create(&path) else { return };
    // The handle stays open for the whole run.
    let handle = file.into_raw_handle();
    // SAFETY: a file handle of ours, kept open.
    unsafe {
        SetStdHandle(STD_OUTPUT_HANDLE, handle);
        SetStdHandle(STD_ERROR_HANDLE, handle);
    }
}

/// The main program and `game` are the same build: their headers' time
/// stamps and the program's size agree (the engine reads `game`'s bytes for
/// what it binds and runs).
fn same_build(base: usize, game: &Path) -> Result<()> {
    if base == 0 {
        bail!("o d3d12_xs.dll não pegou a entrada do jogo (LARP_NATIVO=0, ou o exe principal não é o do jogo)");
    }
    let bytes = std::fs::read(game).with_context(|| format!("lendo {}", game.display()))?;
    let word = |b: &[u8], at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    let pe = word(&bytes, 0x3c).context("o exe do jogo não é um PE")? as usize;
    let file_stamp = word(&bytes, pe + 8);
    let file_size = word(&bytes, pe + 24 + 56);
    let nt = base + read_u32(base + 0x3c) as usize;
    if file_stamp != Some(read_u32(nt + 8)) || file_size != Some(read_u32(nt + 24 + 56)) {
        bail!("o exe aberto não é o mesmo jogo de {} (jogo= no nativo.ini)", game.display());
    }
    Ok(())
}
