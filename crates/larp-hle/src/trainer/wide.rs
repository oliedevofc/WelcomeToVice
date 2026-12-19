//! Welcome to Vice (18/12): the hunter's other way, for a number the screen
//! shows (money, ammunition, stars): looked for by its value in all of the
//! game's own memory, then again as it changes, as `caca.txt` orders. What is
//! left is written to `procura.txt`, and `quem` says what points near an
//! address, to go back from it to a place that stays from game to game.
//!
//! Memory mapped write-combined (the card's) is never read: it is very slow.

use std::sync::Mutex;

use super::{hunt, travel};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hit {
    at: usize,
    float: bool,
    was: u32,
}

static HITS: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
const HITS_MOST: usize = 20_000_000;
const WRITTEN_MOST: usize = 5_000;
const CHUNK: usize = 1 << 20;

fn hits() -> std::sync::MutexGuard<'static, Vec<Hit>> {
    HITS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Plain memory that can be read and written: (start, length).
fn regions() -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_READWRITE, PAGE_WRITECOPY};
    let mut out = Vec::new();
    let mut at = 0x1_0000usize;
    while at >> 47 == 0 {
        // SAFETY: a plain record, filled by the call.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: room for one record; any address may be asked about.
        let got = unsafe { VirtualQuery(at as *const _, &mut m, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        if got == 0 || m.RegionSize == 0 {
            break;
        }
        // (Exactly these: guarded, uncached and write-combined pages carry more bits.)
        if m.State == MEM_COMMIT && (m.Protect == PAGE_READWRITE || m.Protect == PAGE_WRITECOPY) {
            out.push((m.BaseAddress as usize, m.RegionSize));
        }
        at = m.BaseAddress as usize + m.RegionSize;
    }
    out
}

/// Runs `each` over all of that memory, a piece at a time: (address, words).
fn over_all(mut each: impl FnMut(usize, &[u32]) -> bool) {
    for (start, len) in regions() {
        let mut off = 0;
        while off < len {
            let n = CHUNK.min(len - off);
            if let Some(w) = hunt::words(start + off, n) {
                if !each(start + off, &w) {
                    return;
                }
            }
            off += n;
        }
    }
}

/// The bits a number has as a whole number and as a float.
fn forms(v: f64) -> (Option<u32>, u32) {
    let whole = (v.fract() == 0.0 && v.abs() < i32::MAX as f64).then_some(v as i32 as u32);
    (whole, (v as f32).to_bits())
}

/// A float a whole number on the screen may come from (100 shown for 99.7).
fn shown_as(bits: u32, v: f64) -> bool {
    let x = f32::from_bits(bits);
    x.is_finite() && (f64::from(x) - v).abs() < 1.0
}

/// Looks for `v` everywhere; the word to say.
pub(crate) fn look(v: f64) -> (String, bool) {
    let (whole, float) = forms(v);
    let mut found = Vec::new();
    over_all(|start, w| {
        for (i, &bits) in w.iter().enumerate() {
            if Some(bits) == whole {
                found.push(Hit { at: start + i * 4, float: false, was: bits });
            } else if bits == float {
                found.push(Hit { at: start + i * 4, float: true, was: bits });
            }
        }
        found.len() < HITS_MOST
    });
    let n = found.len();
    *hits() = found;
    (format!("Procurado {v}: {n} lugares."), n > 0)
}

/// Keeps those that now are `v`; the word to say.
pub(crate) fn now_is(v: f64) -> (String, bool) {
    let (whole, _) = forms(v);
    keep(|h, now| if h.float { shown_as(now, v) } else { Some(now) == whole })
}

/// Keeps those less, more or the same as before; the word to say.
pub(crate) fn now_did(order: std::cmp::Ordering) -> (String, bool) {
    keep(|h, now| {
        let did = if h.float { f32::from_bits(now).partial_cmp(&f32::from_bits(h.was)) } else { Some((now as i32).cmp(&(h.was as i32))) };
        did == Some(order)
    })
}

fn keep(good: impl Fn(&Hit, u32) -> bool) -> (String, bool) {
    let mut all = hits();
    all.retain_mut(|h| match hunt::words(h.at, 4) {
        Some(w) if good(h, w[0]) => {
            h.was = w[0];
            true
        }
        _ => false,
    });
    (format!("Sobram {} lugares.", all.len()), !all.is_empty())
}

fn named(at: usize) -> String {
    match travel::image() {
        Some((base, len)) if (base..base + len).contains(&at) => format!("exe+0x{:x}", at - base),
        _ => format!("0x{at:x}"),
    }
}

/// What is left, to the hunter's `procura.txt`.
pub(crate) fn write_file() -> (String, bool) {
    let all = hits();
    let mut out = format!("# {} lugares\r\n", all.len());
    for h in all.iter().take(WRITTEN_MOST) {
        let v = if h.float { format!("{} float", f32::from_bits(h.was)) } else { format!("{} inteiro", h.was as i32) };
        out += &format!("{} | {v}\r\n", named(h.at));
    }
    drop(all);
    hunt::beside("procura.txt", &out)
}

/// What points at most `near` bytes before `at`, to `quem.txt`.
pub(crate) fn who(at: usize, near: usize) -> (String, bool) {
    let mut out = String::new();
    let mut n = 0usize;
    over_all(|start, w| {
        for (i, two) in w.chunks_exact(2).enumerate() {
            let p = (u64::from(two[0]) | u64::from(two[1]) << 32) as usize;
            if p <= at && at - p <= near {
                n += 1;
                out += &format!("{} -> 0x{p:x} (+0x{:x})\r\n", named(start + i * 8), at - p);
            }
        }
        n < WRITTEN_MOST
    });
    let (text, good) = hunt::beside("quem.txt", &format!("# quem aponta para 0x{at:x}, até 0x{near:x} antes: {n}\r\n{out}"));
    (format!("{n} apontam para lá. {text}"), good)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_of_the_screen_is_looked_for_both_ways() {
        assert_eq!(forms(150.0), (Some(150), 150.0f32.to_bits()));
        assert_eq!(forms(1.5).0, None);
        assert!(shown_as(99.7f32.to_bits(), 100.0));
        assert!(!shown_as(98.0f32.to_bits(), 100.0));
        assert!(!shown_as(f32::NAN.to_bits(), 100.0));
    }
}
