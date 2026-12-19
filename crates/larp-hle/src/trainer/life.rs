//! Welcome to Vice (18/12): the player's life, found by the F7 menu's hunter
//! (`hunt.rs`): a float, 150 when full, three pointers behind the body. Four
//! falls took it 150 > 149.98 > 148.43 > 146.82 > 122.29, with the bar on
//! the screen at about 80%.
//!
//! "Vida cheia" writes the full life once; "Invencível" writes it back a
//! hundred times a second whenever it is less. A dead player is left alone.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use super::{hunt, travel};

const PATH: [u16; 3] = [0x48, 0xd8, 0x88];
const AT: usize = 0x220;
const FULL: f32 = 150.0;
/// Anything else there is not a life.
const MOST: f32 = 1000.0;

static NEVER_LESS: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicBool = AtomicBool::new(false);
/// The most life seen (a float's bits): it may grow in the game.
static SEEN: AtomicU32 = AtomicU32::new(0);

pub(crate) fn invincible() -> bool {
    NEVER_LESS.load(Ordering::Relaxed)
}

fn is_life(v: f32) -> bool {
    v.is_finite() && (0.0..=MOST).contains(&v)
}

/// The full life: what was seen, if more than the usual.
fn full() -> f32 {
    f32::from_bits(SEEN.load(Ordering::Relaxed)).max(FULL)
}

/// Where the life is and how much there is.
fn life() -> Option<(usize, f32)> {
    let at = hunt::resolve(travel::body()?, &PATH)? + AT;
    let v = f32::from_bits(hunt::words(at, 4)?[0]);
    if !is_life(v) {
        return None;
    }
    if v > full() {
        SEEN.store(v.to_bits(), Ordering::Relaxed);
    }
    Some((at, v))
}

/// Less than full, and alive: to be filled.
fn wants(v: f32, full: f32) -> bool {
    v > 0.0 && v < full
}

/// Fills the life once; the word to say.
pub(crate) fn fill() -> (String, bool) {
    match life() {
        None => ("A vida não foi achada agora.".to_owned(), false),
        Some((_, v)) if v <= 0.0 => ("O personagem morreu: espere ele voltar.".to_owned(), false),
        Some((at, v)) => {
            let good = !wants(v, full()) || hunt::poke(at, full().to_bits());
            tracing::info!(was = v, full = full(), good, "the F7 menu: life filled");
            (if good { "Vida cheia." } else { "A vida não pôde ser mudada." }.to_owned(), good)
        }
    }
}

/// Turns Invencível on or off; whether it is on.
pub(crate) fn toggle() -> bool {
    let on = !NEVER_LESS.fetch_xor(true, Ordering::AcqRel);
    if !THREAD.swap(true, Ordering::AcqRel) {
        let _ = std::thread::Builder::new().name("wtv-f7-life".into()).spawn(|| loop {
            if !invincible() {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            std::thread::sleep(Duration::from_millis(10));
            if let Some((at, v)) = life() {
                if wants(v, full()) {
                    hunt::poke(at, full().to_bits());
                }
            }
        });
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_living_player_short_of_life_is_filled() {
        assert!(wants(122.0, 150.0));
        assert!(!wants(150.0, 150.0));
        assert!(!wants(0.0, 150.0), "dead");
        assert!(is_life(150.0) && is_life(0.0));
        assert!(!is_life(-1.0) && !is_life(f32::NAN) && !is_life(1.0e6));
    }
}
