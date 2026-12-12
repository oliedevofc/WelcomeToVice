//! The launcher's tools, now that no program of ours starts the title:
//!
//! ```text
//! rundll32 motor\d3d12_xs.dll,wtv_comando [--log <file>] [--lang <x>] <command> ...
//! ```
//!
//! - `opcoes --arquivo <settings.ini> [--saida <json>] [--escolher <id> --valor <n>]`:
//!   the options the launcher shows (as `WelcomeToViceGame.exe opcoes` did);
//! - `nv-profile [--mb <1024|2048>] [--remove] [--exe <name>]...`: NVIDIA's
//!   shader heap for the named programs (`GTAVI.exe`), read, or set as
//!   Administrator.
//!
//! `rundll32` has no console: what the command prints goes to `--log`. The
//! process' exit code is the command's (0: done).

use std::os::windows::io::IntoRawHandle as _;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Foundation::{HMODULE, HWND, LocalFree};
use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Threading::ExitProcess;
use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

/// `rundll32`'s entry (its Unicode form, which it looks for first).
#[unsafe(no_mangle)]
pub extern "system" fn wtv_comandoW(_window: HWND, _instance: HMODULE, line: *const u16, _show: i32) {
    let args = split(line);
    let code = match run(&args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("wtv_comando    {e:#}");
            1
        }
    };
    // SAFETY: the end of `rundll32`'s process, which ran only this.
    unsafe { ExitProcess(code) }
}

/// The command line `rundll32` passes on, split as a program's.
fn split(line: *const u16) -> Vec<String> {
    if line.is_null() {
        return Vec::new();
    }
    let mut n = 0;
    // SAFETY: a NUL-terminated line from `rundll32`.
    let list = unsafe { CommandLineToArgvW(line, &mut n) };
    if list.is_null() {
        return Vec::new();
    }
    let mut args = Vec::new();
    for i in 0..n as usize {
        // SAFETY: `n` NUL-terminated strings.
        let arg = unsafe { *list.add(i) };
        let len = (0..).take_while(|&k| unsafe { *arg.add(k) } != 0).count();
        // SAFETY: `len` characters.
        args.push(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(arg, len) }));
    }
    // SAFETY: the list `CommandLineToArgvW` gave.
    unsafe { LocalFree(list.cast()) };
    // A line that is empty but for spaces gives the program's own name.
    if args.len() == 1 && args[0].is_empty() {
        args.clear();
    }
    args
}

fn run(args: &[String]) -> Result<()> {
    let mut rest = Vec::new();
    let mut lang = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--log" => log_to(PathBuf::from(it.next().context("--log sem arquivo")?)),
            "--lang" => lang = Some(it.next().context("--lang sem idioma")?.clone()),
            _ => rest.push(a.clone()),
        }
    }
    crate::welcome::launcher_keys();
    larp_core::logging::init();
    larp_core::i18n::initialize(lang.as_deref());
    let Some((command, rest)) = rest.split_first() else { bail!("sem comando (opcoes ou nv-profile)") };
    let value = |name: &str| -> Option<&String> { rest.iter().position(|a| a == name).and_then(|i| rest.get(i + 1)) };
    match command.as_str() {
        "opcoes" => {
            let arquivo = PathBuf::from(value("--arquivo").context("opcoes sem --arquivo")?);
            if let (Some(id), Some(to)) = (value("--escolher"), value("--valor")) {
                let to: usize = to.parse().context("--valor não é um número")?;
                let now = larp_hle::settings::choose(arquivo.clone(), id, to).map_err(anyhow::Error::msg)?;
                println!("opcoes         {id} -> {now}");
            }
            if let Some(saida) = value("--saida") {
                let json = larp_hle::settings::catalog(arquivo).map_err(anyhow::Error::msg)?;
                std::fs::write(saida, json).with_context(|| format!("writing {saida}"))?;
            }
            Ok(())
        }
        "nv-profile" => {
            let exes: Vec<String> =
                rest.iter().enumerate().filter(|(i, _)| *i > 0 && rest[i - 1] == "--exe").map(|(_, a)| a.clone()).collect();
            let names = crate::nvprofile::exe_names(None, &exes);
            if rest.iter().any(|a| a == "--remove") {
                crate::nvprofile::remove()
            } else if let Some(mb) = value("--mb") {
                crate::nvprofile::install(mb.parse().context("--mb não é um número")?, &names)
            } else {
                crate::nvprofile::status(&names)
            }
        }
        other => bail!("comando desconhecido: {other}"),
    }
}

/// Sends what the command prints to `path`.
fn log_to(path: PathBuf) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(file) = std::fs::File::create(&path) else { return };
    let handle = file.into_raw_handle();
    // SAFETY: a file handle of ours, kept open for the process.
    unsafe {
        SetStdHandle(STD_OUTPUT_HANDLE, handle);
        SetStdHandle(STD_ERROR_HANDLE, handle);
    }
}

/// The F1 menu's shader heap is set by this DLL's own `wtv_comando`.
pub fn tool_for_menu() {
    let mut module: HMODULE = std::ptr::null_mut();
    // SAFETY: an address in this DLL; no reference taken.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            tool_for_menu as *const () as *const u16,
            &mut module,
        )
    };
    if found == 0 {
        return;
    }
    let mut path = [0u16; 1024];
    // SAFETY: this DLL's handle and a buffer of its length.
    let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    if n > 0 && n < path.len() {
        larp_hle::settings::tool_dll_is(PathBuf::from(String::from_utf16_lossy(&path[..n])));
    }
}
