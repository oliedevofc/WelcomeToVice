//! Welcome to Vice in the player's Steam library, as a game that is not Steam's: the shortcut Steam's own "Add a
//! Non-Steam Game" makes, in each Steam account's `userdata\<id>\config\shortcuts.vdf` (binary VDF). Steam then
//! starts `WelcomeToVice.exe --jogar` (the launcher, straight into the game, closing with it) and shows its overlay,
//! the time played and the controller's settings. No AppID of another game: Steam gives the shortcut its own.
//!
//! Steam reads the file when it opens and writes it again when it closes: it is changed only with Steam closed.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};

use crate::pc;

/// The name in the library.
pub const NAME: &str = "Welcome to Vice";
/// What the launcher is given by the shortcut.
pub const PLAY: &str = "--jogar";

/// Steam's folder, from the registry.
pub fn dir() -> Option<PathBuf> {
    let mut data = [0u16; 520];
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: both names end in zero, and `size` is what `data` holds.
    let got = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            pc::wide(r"Software\Valve\Steam").as_ptr(),
            pc::wide("SteamPath").as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let path = (got == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&data[..(size as usize / 2).saturating_sub(1)]))?;
    let path = PathBuf::from(path.replace('/', "\\"));
    path.join("steam.exe").is_file().then_some(path)
}

/// Each account's list of shortcuts (whether there or not yet), for the accounts that have used Steam here.
fn lists(steam: &Path) -> Vec<PathBuf> {
    let Ok(users) = std::fs::read_dir(steam.join("userdata")) else { return Vec::new() };
    users
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            name != "0" && name.bytes().all(|b| b.is_ascii_digit()) && p.join("config").is_dir()
        })
        .map(|p| p.join(r"config\shortcuts.vdf"))
        .collect()
}

/// Whether Steam is open (then the list is not to be changed).
pub fn open() -> bool {
    !pc::running(&["steam.exe"]).is_empty()
}

/// Whether Steam is here; and whether every account's list has the launcher `exe`.
pub fn state(exe: &Path) -> Option<bool> {
    let steam = dir()?;
    let lists = lists(&steam);
    let quoted = quote(exe);
    Some(!lists.is_empty() && lists.iter().all(|l| entries(&read(l)).is_some_and(|e| e.iter().any(|s| s.exe.eq_ignore_ascii_case(&quoted)))))
}

/// The launcher `exe` added to every account's list (those that have it already are left as they are); how many
/// lists were written.
pub fn add(exe: &Path) -> Result<usize, String> {
    let steam = dir().ok_or("A Steam não está instalada neste PC.")?;
    if open() {
        return Err("A Steam está aberta: feche ela (Steam > Sair) e clique de novo. Ela regrava a lista de atalhos ao fechar.".into());
    }
    let lists = lists(&steam);
    if lists.is_empty() {
        return Err("Não achei nenhuma conta na Steam deste PC: entre na Steam uma vez e tente de novo.".into());
    }
    let quoted = quote(exe);
    let start = exe.parent().map(quote).unwrap_or_default();
    let mut written = 0;
    for list in lists {
        let data = read(&list);
        let found = entries(&data).ok_or_else(|| format!("Não entendi a lista de atalhos da Steam ({}).", list.display()))?;
        if found.iter().any(|s| s.exe.eq_ignore_ascii_case(&quoted)) {
            continue;
        }
        let key = found.iter().filter_map(|s| s.key.parse::<u32>().ok()).max().map_or(0, |k| k + 1);
        let entry = entry(key, &quoted, &start);
        // Before the end of the list of shortcuts (the last two bytes end it and the file).
        let mut out = data[..data.len() - 2].to_vec();
        out.extend_from_slice(&entry);
        out.extend_from_slice(&[END, END]);
        let _ = std::fs::copy(&list, list.with_extension("vdf.antes-wtv"));
        let part = list.with_extension("vdf.parte");
        std::fs::write(&part, &out).map_err(|e| format!("{}: {e}", part.display()))?;
        std::fs::rename(&part, &list).map_err(|e| format!("{}: {e}", list.display()))?;
        written += 1;
    }
    Ok(written)
}

/// The list, or an empty one.
fn read(list: &Path) -> Vec<u8> {
    std::fs::read(list).ok().filter(|d| d.len() >= EMPTY.len()).unwrap_or_else(|| EMPTY.to_vec())
}

fn quote(p: &Path) -> String {
    format!("\"{}\"", p.display())
}

const MAP: u8 = 0;
const TEXT: u8 = 1;
const NUMBER: u8 = 2;
const END: u8 = 8;
/// A list with no shortcut.
const EMPTY: &[u8] = b"\0shortcuts\0\x08\x08";

/// One shortcut: its key in the list and what it starts.
struct Shortcut {
    key: String,
    exe: String,
}

/// The shortcuts of a list, if it is one.
fn entries(d: &[u8]) -> Option<Vec<Shortcut>> {
    let (name, mut i) = text(d, 1)?;
    if d.first() != Some(&MAP) || !name.eq_ignore_ascii_case("shortcuts") || d.len() < 2 || d[d.len() - 2..] != [END, END] {
        return None;
    }
    let mut all = Vec::new();
    loop {
        let kind = *d.get(i)?;
        i += 1;
        if kind == END {
            // (The list's end must be the one before the file's.)
            return (i == d.len() - 1).then_some(all);
        }
        let (key, at) = text(d, i)?;
        if kind != MAP {
            return None;
        }
        let mut exe = String::new();
        i = map(d, at, &mut |k, v| {
            if k.eq_ignore_ascii_case("exe") {
                exe = v.to_owned();
            }
        })?;
        all.push(Shortcut { key, exe });
    }
}

/// Past a map that starts at `i` (after its key); `seen` is told its texts.
fn map(d: &[u8], mut i: usize, seen: &mut dyn FnMut(&str, &str)) -> Option<usize> {
    loop {
        let kind = *d.get(i)?;
        i += 1;
        if kind == END {
            return Some(i);
        }
        let (key, at) = text(d, i)?;
        i = match kind {
            MAP => map(d, at, &mut |_, _| {})?,
            TEXT => {
                let (value, after) = text(d, at)?;
                seen(&key, &value);
                after
            }
            NUMBER => at + 4,
            // (A 64-bit number.)
            7 => at + 8,
            _ => return None,
        };
    }
}

/// A zero-ended text at `i`, and where what follows it is.
fn text(d: &[u8], i: usize) -> Option<(String, usize)> {
    let len = d.get(i..)?.iter().position(|&b| b == 0)?;
    Some((String::from_utf8_lossy(&d[i..i + len]).into_owned(), i + len + 1))
}

/// A shortcut as Steam writes one.
fn entry(key: u32, exe: &str, start: &str) -> Vec<u8> {
    let mut e = Vec::new();
    let put_text = |e: &mut Vec<u8>, k: &str, v: &str| {
        e.push(TEXT);
        e.extend_from_slice(k.as_bytes());
        e.push(0);
        e.extend_from_slice(v.as_bytes());
        e.push(0);
    };
    let put_number = |e: &mut Vec<u8>, k: &str, v: u32| {
        e.push(NUMBER);
        e.extend_from_slice(k.as_bytes());
        e.push(0);
        e.extend_from_slice(&v.to_le_bytes());
    };
    e.push(MAP);
    e.extend_from_slice(key.to_string().as_bytes());
    e.push(0);
    // (As Steam makes it: from what it starts and its name, the top bit set.)
    put_number(&mut e, "appid", crc32(format!("{exe}{NAME}").as_bytes()) | 0x8000_0000);
    put_text(&mut e, "AppName", NAME);
    put_text(&mut e, "Exe", exe);
    put_text(&mut e, "StartDir", start);
    put_text(&mut e, "icon", exe.trim_matches('"'));
    put_text(&mut e, "ShortcutPath", "");
    put_text(&mut e, "LaunchOptions", PLAY);
    put_number(&mut e, "IsHidden", 0);
    put_number(&mut e, "AllowDesktopConfig", 1);
    put_number(&mut e, "AllowOverlay", 1);
    put_number(&mut e, "OpenVR", 0);
    put_number(&mut e, "Devkit", 0);
    put_text(&mut e, "DevkitGameID", "");
    put_number(&mut e, "DevkitOverrideAppID", 0);
    put_number(&mut e, "LastPlayTime", 0);
    put_text(&mut e, "FlatpakAppID", "");
    e.push(MAP);
    e.extend_from_slice(b"tags\0");
    e.push(END);
    e.push(END);
    e
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_goes_into_an_empty_list_and_is_found_again() {
        assert_eq!(entries(EMPTY).map(|e| e.len()), Some(0));
        let exe = quote(Path::new(r"C:\WelcomeToVice\WelcomeToVice.exe"));
        let mut d = EMPTY[..EMPTY.len() - 2].to_vec();
        d.extend(entry(0, &exe, "\"C:\\WelcomeToVice\""));
        d.extend([END, END]);
        let found = entries(&d).expect("a list");
        assert_eq!((found.len(), found[0].key.as_str(), found[0].exe.as_str()), (1, "0", exe.as_str()));
        // A second one after it.
        let mut e = d[..d.len() - 2].to_vec();
        e.extend(entry(1, "\"C:\\x.exe\"", "\"C:\\\""));
        e.extend([END, END]);
        assert_eq!(entries(&e).map(|f| f.len()), Some(2));
        assert!(entries(b"\0outro\0\x08\x08").is_none());
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
