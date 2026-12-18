//! Welcome to Vice: where the player's body is, only read (the keyboard's
//! watchers wait for it). The Teleport tab that wrote it is gone (16/12).
//!
//! Brought over from our engine before this one (VIctory, `host/travel.rs`,
//! proven there from 29/11 to 2/12) for the same executable, 1.0.2.1. Where
//! the title keeps the body was found by running it (runs HM1 to HM3 of
//! 29/11) and is checked at every read: the executable, the classes of the
//! objects on the way, and that they agree on where the body is.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub(crate) type Place = [f32; 3];

/// The executable the offsets are of (1.0.2.1): its header's time stamp and
/// the image's size.
const STAMP: u32 = 0x6af7_83d4;
const IMAGE: u32 = 0x0b06_d000;
/// Where the executable keeps a pointer to what holds the player's body.
const HOLDER: usize = 0x09e4_ea70;
const BODY: usize = 0x188;
/// The tables of functions of the body's class and of its solid's.
const BODY_CLASS: usize = 0x0653_5930;
const SOLID_CLASS: usize = 0x062f_7170;
/// In the body: its node, its solid, its place in a cell.
const NODE: usize = 0x38;
const SOLID: usize = 0x48;
const IN_CELL: usize = 0x80;
/// In the solid: what it belongs to (laid out as the body is), its place.
const OWNER: usize = 0x38;
const SOLID_IN_CELL: usize = 0x70;
/// In the node: its place in the world.
const IN_WORLD: usize = 0x70;
/// A cell's side. A place in a cell is x, y and z from its middle (z the
/// world's) and the cell's two numbers, 16 bits each.
const CELL: f32 = 32.0;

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

fn pointer(at: usize) -> Option<usize> {
    read::<8>(at).map(|b| u64::from_le_bytes(b) as usize)
}

/// The title's executable as this layer mapped it, if it is the one known.
pub(crate) fn title() -> Option<usize> {
    // 0: not looked at yet; 1: the one known; 2: another.
    static SEEN: AtomicU8 = AtomicU8::new(0);
    let base = crate::runtime::main_image()?;
    match SEEN.load(Relaxed) {
        1 => return Some(base),
        2 => return None,
        _ => {}
    }
    let known = is_title(base);
    SEEN.store(if known { 1 } else { 2 }, Relaxed);
    tracing::info!(base = format_args!("{base:#x}"), known, "the player's place: the title's executable");
    known.then_some(base)
}

fn is_title(base: usize) -> bool {
    let word = |at: usize| read::<4>(at).map(u32::from_le_bytes);
    let Some(header) = word(base + 0x3c).filter(|h| *h < 0x1000) else { return false };
    let header = base + header as usize;
    // `GTAVI.exe` (the native start) is the same image with one section more
    // after the last: its size is larger, its stamp the same.
    word(header + 8) == Some(STAMP) && word(header + 24 + 56).is_some_and(|size| size >= IMAGE)
}

fn floats(b: &[u8; 16]) -> Place {
    std::array::from_fn(|i| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]))
}

/// Where sixteen bytes of a place in a cell are in the world.
fn out_of_cell(b: &[u8; 16]) -> Place {
    let v = floats(b);
    let (cx, cy) = (i16::from_le_bytes([b[12], b[13]]), i16::from_le_bytes([b[14], b[15]]));
    [v[0] + CELL * f32::from(cx), v[1] + CELL * f32::from(cy), v[2]]
}

fn plausible(p: Place) -> bool {
    p.iter().all(|v| v.is_finite()) && p[0].abs() < 60_000.0 && p[1].abs() < 60_000.0 && p[2].abs() < 5_000.0
}

fn apart(a: Place, b: Place) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt()
}

/// Where the player is, if all that is known of the body holds.
pub(crate) fn here() -> Option<Place> {
    let base = title()?;
    let body = pointer(pointer(base + HOLDER)? + BODY)?;
    if pointer(body)? != base + BODY_CLASS {
        return None;
    }
    let (node, solid) = (pointer(body + NODE)?, pointer(body + SOLID)?);
    if pointer(solid)? != base + SOLID_CLASS {
        return None;
    }
    let owner = pointer(solid + OWNER)?;
    if pointer(owner + SOLID)? != solid {
        return None;
    }
    let at = out_of_cell(&read(solid + SOLID_IN_CELL)?);
    let others = [out_of_cell(&read(body + IN_CELL)?), out_of_cell(&read(owner + IN_CELL)?), floats(&read(node + IN_WORLD)?)];
    // (A frame of a fast car's way lies between two of them.)
    (plausible(at) && others.iter().all(|o| plausible(*o) && apart(*o, at) < 25.0)).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_a_cell_is_read_in_the_world() {
        let mut b = [0u8; 16];
        for (i, v) in [3.5f32, -7.25, 12.0].iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[12..14].copy_from_slice(&(-73i16).to_le_bytes());
        b[14..16].copy_from_slice(&(-172i16).to_le_bytes());
        assert_eq!(out_of_cell(&b), [3.5 - 73.0 * 32.0, -7.25 - 172.0 * 32.0, 12.0]);
        assert!(plausible(out_of_cell(&b)));
        assert!(!plausible([f32::NAN, 0.0, 0.0]));
    }
}
