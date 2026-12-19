//! Welcome to Vice (18/12): the F7 menu's Super pulo and Correr rápido, on
//! the player's physics as found on 05/12 (runs B120): `[body+0x20]` holds
//! where it is (+0xc0) and how fast it goes (+0xd0, x y z in m/s); writing
//! the speed holds (VICTORY_GLIDE_STILL kept it still).
//!
//! A thread of its own looks a hundred times a second while one is on: a
//! jump's start (going up from standing) is made faster upward once; a run on
//! the ground is made faster, up to a top speed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::travel;

static JUMP: AtomicBool = AtomicBool::new(false);
static RUN: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicBool = AtomicBool::new(false);

const PHYSICS: usize = 0x20;
const AT: usize = 0xc0;
const SPEED: usize = 0xd0;

/// A jump's start: up faster than this, from slower than `STANDING`.
const TAKE_OFF: f32 = 2.5;
const STANDING: f32 = 1.0;
const JUMP_TIMES: f32 = 2.5;
const JUMP_MOST: f32 = 25.0;
/// A run: on the ground, between these speeds, made this much faster, to this at most.
const GROUND: f32 = 0.6;
const RUN_FROM: f32 = 4.5;
const RUN_TO: f32 = 8.5;
const RUN_TIMES: f32 = 1.5;
const RUN_MOST: f32 = 12.0;

pub(crate) fn jump_on() -> bool {
    JUMP.load(Ordering::Relaxed)
}

pub(crate) fn run_on() -> bool {
    RUN.load(Ordering::Relaxed)
}

/// Turns Super pulo on or off; whether it is on.
pub(crate) fn toggle_jump() -> bool {
    let on = !JUMP.fetch_xor(true, Ordering::AcqRel);
    start();
    on
}

pub(crate) fn toggle_run() -> bool {
    let on = !RUN.fetch_xor(true, Ordering::AcqRel);
    start();
    on
}

fn read12(at: usize) -> Option<[f32; 3]> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 || at >> 47 != 0 {
        return None;
    }
    let mut out = [0f32; 3];
    let mut got = 0;
    // SAFETY: room for twelve bytes; an address nothing is at makes the call fail.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), 12, &mut got) };
    (ok != 0 && got == 12 && out.iter().all(|v| v.is_finite())).then_some(out)
}

fn pointer(at: usize) -> Option<usize> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut out = 0u64;
    let mut got = 0;
    // SAFETY: room for eight bytes; an address nothing is at makes the call fail.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, (&raw mut out).cast(), 8, &mut got) };
    (ok != 0 && got == 8).then_some(out as usize)
}

fn write12(at: usize, v: [f32; 3]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut put = 0;
    // SAFETY: twelve bytes to read from; the caller read the same place first.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, v.as_ptr().cast(), 12, &mut put) };
    ok != 0 && put == 12
}

/// The player's physics, if where it says the player is agrees with the body.
fn physics() -> Option<usize> {
    let phys = pointer(travel::body()? + PHYSICS)?;
    let at = read12(phys + AT)?;
    let here = travel::here()?;
    let apart = at.iter().zip(here).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
    (apart < 3.0).then_some(phys)
}

/// What a jump's start becomes (none: not one).
pub(crate) fn jumped(before: f32, v: [f32; 3]) -> Option<[f32; 3]> {
    (before < STANDING && v[2] > TAKE_OFF).then(|| [v[0], v[1], (v[2] * JUMP_TIMES).min(JUMP_MOST)])
}

/// What a run on the ground becomes (none: not one).
pub(crate) fn ran(v: [f32; 3]) -> Option<[f32; 3]> {
    let flat = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if v[2].abs() > GROUND || !(RUN_FROM..RUN_TO).contains(&flat) {
        return None;
    }
    let k = (RUN_TIMES).min(RUN_MOST / flat);
    Some([v[0] * k, v[1] * k, v[2]])
}

fn start() {
    if THREAD.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new().name("wtv-f7-moves".into()).spawn(|| {
        let mut before = 0.0f32;
        loop {
            if !jump_on() && !run_on() {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            std::thread::sleep(Duration::from_millis(10));
            let Some(phys) = physics() else { continue };
            let Some(mut v) = read12(phys + SPEED) else { continue };
            if jump_on() {
                if let Some(up) = jumped(before, v) {
                    if write12(phys + SPEED, up) {
                        v = up;
                    }
                }
            }
            if run_on() {
                if let Some(fast) = ran(v) {
                    if write12(phys + SPEED, fast) {
                        v = fast;
                    }
                }
            }
            before = v[2];
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_jumps_start_is_made_higher() {
        assert_eq!(jumped(0.0, [1.0, 0.0, 4.0]), Some([1.0, 0.0, 10.0]));
        assert_eq!(jumped(3.0, [0.0, 0.0, 4.0]), None, "already going up");
        assert_eq!(jumped(0.0, [0.0, 0.0, 1.0]), None, "a step, not a jump");
        assert_eq!(jumped(0.0, [0.0, 0.0, 20.0]), Some([0.0, 0.0, JUMP_MOST]));
    }

    #[test]
    fn only_a_run_on_the_ground_is_made_faster() {
        let v = ran([6.0, 0.0, 0.0]).unwrap();
        assert!((v[0] - 9.0).abs() < 1e-4);
        assert_eq!(ran([2.0, 0.0, 0.0]), None, "walking");
        assert_eq!(ran([6.0, 0.0, -5.0]), None, "falling");
        assert_eq!(ran([20.0, 0.0, 0.0]), None, "in a car");
        let v = ran([0.0, 8.4, 0.0]).unwrap();
        assert!(v[1] <= RUN_MOST + 1e-4);
    }
}
