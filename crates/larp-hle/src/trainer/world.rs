//! Welcome to Vice (17/12): the title's clock and weather for the F7 menu's
//! Mundo page, for the executable 1.0.2.1 only.
//!
//! Where the title keeps them was found by running it (VIctory, 2/12, runs
//! CH1 to CH4, CHV1 and the passes 110 and 111): the clock's hour, minute
//! and second, one after the other; the weather's types (0x38 bytes each,
//! the hash of the name first, then a pointer to its numbers at +0x28) and
//! the state: the weather before, the next, a weather held (−1 for none)
//! and a byte set with it; and the numbers the title copies out of the
//! type when it puts a weather on at once (sun, rain and snow, fog, a byte):
//! without them the sky changes, but no rain falls. Written once the clock
//! goes on from there; the weather is written again every tenth of a second
//! while it is held (it holds then, as in CH1, for 150 s).
//!
//! Every read and write is checked: the executable (`player_at::title`),
//! the type count, the names of the types used, and the clock's figures.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const CLOCK: usize = 0x0ab5_cdd0;
const TYPES: usize = 0x0ab4_5eb8;
const TYPE_COUNT: usize = 0x0ab4_5e80;
const COUNT: u32 = 168;
const TYPE_SIZE: usize = 0x38;
const NUMBERS: usize = 0x28;
const BEFORE: usize = 0x0ab4_6190;
const NEXT: usize = 0x0ab4_6194;
const HELD: usize = 0x0ab4_61cc;
const MARK: usize = 0x0ab4_61ac;
/// Where the title puts a type's numbers: sun, rain and snow, fog, a byte.
const SUN: usize = 0x0ab4_6200;
const RAIN: usize = 0x0ab4_6204;
const FOG: usize = 0x0ab4_6214;
const LAST: usize = 0x0ab4_6354;

/// The weathers offered: the name shown, the title's type, its name.
pub(crate) const WEATHERS: [(&str, u32, &str); 10] = [
    ("Sol", 1, "sunny"),
    ("Névoa", 2, "misty"),
    ("Neblina", 3, "fog"),
    ("Nuvens", 4, "clouds"),
    ("Nublado", 5, "overcast"),
    ("Garoa", 7, "drizzle"),
    ("Chuva", 8, "rain"),
    ("Trovões", 9, "thunder"),
    ("Tempestade", 10, "thunderstorm"),
    ("Furacão", 11, "hurricane"),
];

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    if at < 0x1_0000 || at >> 47 != 0 {
        return None;
    }
    let mut out = [0u8; N];
    let mut got = 0;
    // SAFETY: room for N bytes; an address nothing is at makes the call fail.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), N, &mut got) };
    (ok != 0 && got == N).then_some(out)
}

fn write(at: usize, bytes: &[u8]) -> bool {
    let mut put = 0;
    // SAFETY: the title's own data, checked before; a bad address fails.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_ptr().cast(), bytes.len(), &mut put) };
    ok != 0 && put == bytes.len()
}

fn word(at: usize) -> Option<u32> {
    read::<4>(at).map(u32::from_le_bytes)
}

/// The hash the title names things by (Jenkins' one at a time, lower case).
pub(crate) fn joaat(name: &str) -> u32 {
    let mut h: u32 = 0;
    for b in name.bytes() {
        h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

// ---- the clock ----

/// The title's time: hour, minute, second; `None` out of the title or if
/// what is there is no time.
pub(crate) fn clock() -> Option<[u32; 3]> {
    let base = crate::player_at::title()?;
    let t = [word(base + CLOCK)?, word(base + CLOCK + 4)?, word(base + CLOCK + 8)?];
    (t[0] < 24 && t[1] < 60 && t[2] < 60).then_some(t)
}

/// Sets the title's time; whether it was written.
pub(crate) fn set_clock(t: [u32; 3]) -> bool {
    let Some(base) = crate::player_at::title() else { return false };
    if clock().is_none() || t[0] >= 24 || t[1] >= 60 || t[2] >= 60 {
        return false;
    }
    let mut bytes = [0u8; 12];
    for (i, v) in t.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    write(base + CLOCK, &bytes)
}

// ---- the weather ----

/// Where the weather's types are, if they are what is known of them.
fn types(base: usize) -> Option<usize> {
    // 0: not looked at yet; 1: as known; 2: not.
    static SEEN: AtomicU8 = AtomicU8::new(0);
    if SEEN.load(Relaxed) == 2 {
        return None;
    }
    let at = read::<8>(base + TYPES).map(|b| u64::from_le_bytes(b) as usize)?;
    if SEEN.load(Relaxed) == 1 {
        return Some(at);
    }
    let count = word(base + TYPE_COUNT)?;
    let names: Vec<(u32, Option<u32>)> = WEATHERS.iter().map(|&(_, i, name)| (joaat(name), word(at + i as usize * TYPE_SIZE))).collect();
    let known = count & 0xffff == COUNT && names.iter().all(|(want, got)| Some(*want) == *got);
    SEEN.store(if known { 1 } else { 2 }, Relaxed);
    tracing::info!(count, ?names, known, "the F7 menu: the title's weathers");
    known.then_some(at)
}

/// Whether the weather can be set here.
pub(crate) fn weather_known() -> bool {
    crate::player_at::title().and_then(types).is_some()
}

/// The weather now: the title's type (the next one).
pub(crate) fn weather_now() -> Option<u32> {
    let base = crate::player_at::title()?;
    types(base)?;
    word(base + NEXT)
}

/// Puts the weather of type `kind` on (`numbers`: the type's numbers too,
/// as when the title puts a weather on at once); whether it was written.
pub(crate) fn set_weather(kind: u32, numbers: bool) -> bool {
    let Some(base) = crate::player_at::title() else { return false };
    let Some(at) = types(base) else { return false };
    if !WEATHERS.iter().any(|w| w.1 == kind) {
        return false;
    }
    let k = kind.to_le_bytes();
    let mut ok = write(base + BEFORE, &k) && write(base + NEXT, &k) && write(base + HELD, &k) && write(base + MARK, &[1]);
    if numbers {
        let Some(n) = read::<8>(at + kind as usize * TYPE_SIZE + NUMBERS).map(|b| u64::from_le_bytes(b) as usize) else {
            return false;
        };
        let (Some(head), Some(tail)) = (read::<0x28>(n), read::<1>(n + 0x30)) else { return false };
        ok &= write(base + SUN, &head[0x04..0x08]) && write(base + RAIN, &head[0x18..0x20]) && write(base + FOG, &head[0x20..0x28]) && write(base + LAST, &tail);
    }
    ok
}

/// Lets the title choose its weather again.
pub(crate) fn free_weather() -> bool {
    let Some(base) = crate::player_at::title() else { return false };
    types(base).is_some() && write(base + HELD, &(-1i32).to_le_bytes()) && write(base + MARK, &[0])
}

/// The weather's name as shown, for a type.
pub(crate) fn weather_name(kind: u32) -> &'static str {
    WEATHERS.iter().find(|w| w.1 == kind).map_or("Do jogo", |w| w.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_titles_hash_is_jenkins_one_at_a_time() {
        // As GTA's: "adder" is 0xB779A091; case does not matter.
        assert_eq!(joaat("adder"), 0xb779_a091);
        assert_eq!(joaat("ADDER"), joaat("adder"));
    }

    #[test]
    fn without_the_title_nothing_is_read_or_written() {
        assert!(clock().is_none() && !set_clock([12, 0, 0]));
        assert!(!weather_known() && weather_now().is_none());
        assert!(!set_weather(8, true) && !free_weather());
        assert_eq!(weather_name(8), "Chuva");
        assert_eq!(weather_name(77), "Do jogo");
    }
}
