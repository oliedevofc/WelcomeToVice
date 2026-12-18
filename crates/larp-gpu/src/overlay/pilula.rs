//! Welcome to Vice's pill (10/12), painted in the corner in place of the performance panel's text
//! (`super::perf`, F3 or F9): a bar at its left, green while the frames are steady and amber while
//! they hitch; the rate (and with frame generation the rate shown), the 1 % low of the last
//! minute, and a line of the last frames' times. Its larger size adds a line of memory: the game's
//! RAM and the card's. Straight corners, the colours of the title's pause menu. Painted with
//! Windows' own fonts (`canvas`) on the panel's worker, opaque, and copied like the panel.

pub(super) mod canvas;

use canvas::{Align, Canvas};

use super::Picture;

/// The frames the line shows.
pub(super) const LINE: usize = 60;
/// A frame over this, or over half again the line's median, is a hitch.
const HITCH_MS: f32 = 50.0;
/// Between the pill and the output's edges, reference units.
const INSET: f32 = 16.0;

/// What the pill is painted from.
#[derive(Clone, Debug, Default)]
pub(super) struct Figures {
    pub fps: Option<f64>,
    /// Frames the screen shows a second, with frame generation's.
    pub screen_fps: Option<f64>,
    pub low1_fps: Option<f64>,
    /// The last frames' times, ms, oldest first (at most [`LINE`]).
    pub line: Vec<f32>,
    /// The game's RAM, the card's memory in use and its budget, GB (the larger size).
    pub memory: Option<(f64, f64, f64)>,
}

impl Figures {
    /// Hitching: a frame of the line over the mark, or over half again its median.
    fn hitching(&self) -> bool {
        let mut sorted = self.line.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        self.line.iter().any(|&ms| ms > HITCH_MS || (median > 0.0 && ms > median * 1.5 && ms > 25.0))
    }
}

/// The process's memory in the PC's (its working set), bytes (0 where not read).
pub(super) fn resident() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: plain data the call fills in.
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: our own process; a sized structure the call fills in.
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0 { c.WorkingSetSize as u64 } else { 0 }
}

// The title's pause menu's colours.
const SLATE: [u8; 3] = [0x18, 0x18, 0x22];
const WHITE: [u8; 3] = [0xf1, 0xf1, 0xf0];
const MIST: [u8; 3] = [170, 172, 188];
const GREEN: [u8; 3] = [120, 206, 140];
const AMBER: [u8; 3] = [0xec, 0xb8, 0x48];
const CYAN: [u8; 3] = [110, 200, 230];

/// The word after the rate frame generation shows ("ON SCREEN", or the
/// player's language's, given by `larp_hle` from its texts).
static SCREEN_LABEL: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// The pill's word for the rate shown, in the player's language.
pub fn set_screen_label(text: &'static str) {
    let _ = SCREEN_LABEL.set(text);
}

fn screen_label() -> &'static str {
    SCREEN_LABEL.get().copied().unwrap_or("ON SCREEN")
}

/// Reference units (a 941-pixel-high screen) to pixels, at the panel's size asked (percent).
fn scale(height: u32, percent: u32) -> f32 {
    (height as f32 / 941.0).max(0.5) * (percent.clamp(50, 300) as f32 / 100.0)
}

/// The pill for an output `height` high at the panel's size `percent`, and its inset in pixels.
pub(super) fn picture(f: &Figures, height: u32, percent: u32) -> (Picture, u32) {
    let k = scale(height, percent);
    let c = pill(f, k);
    // Opaque: every pixel's alpha is whole, so the premultiplied colour is the colour.
    let pixels = c.px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
    (Picture { width: c.w, height: c.h, pixels }, (INSET * k).round() as u32)
}

fn pill(s: &Figures, k: f32) -> Canvas {
    let (h1, mark, pad, gap) = (34.0, 4.0, 12.0, 10.0);
    let tone = if s.hitching() { AMBER } else { GREEN };
    let figure = |v: Option<f64>| v.map_or("--".to_string(), |v| format!("{v:.0}"));
    let mut parts: Vec<(String, i32, f32, [u8; 3])> = vec![(figure(s.fps), 600, 20.0, WHITE), ("FPS".into(), 400, 13.0, MIST)];
    if let Some(shown) = s.screen_fps {
        parts.push((format!("{shown:.0}"), 600, 20.0, CYAN));
        parts.push((screen_label().into(), 400, 13.0, MIST));
    }
    parts.push(("1%".into(), 400, 13.0, MIST));
    parts.push((figure(s.low1_fps), 600, 20.0, WHITE));
    let mut probe = Canvas::new(1, 1);
    probe.k = k;
    let widths: Vec<f32> = parts.iter().map(|(t, w, size, _)| probe.measure(size * k, *w, t) / k).collect();
    let graph_w = 78.0;
    let text_w: f32 = widths.iter().sum::<f32>() + gap * (parts.len() as f32 - 1.0);
    let w1 = mark + pad + text_w + gap * 1.5 + graph_w + pad;
    let line2 = s.memory.map(|(ram, used, budget)| format!("RAM {ram:.1} GB   VRAM {used:.1} / {budget:.1} GB"));
    let w2 = line2.as_ref().map_or(0.0, |t| mark + pad + probe.measure(13.0 * k, 400, t) / k + pad);
    let (w, h) = (w1.max(w2), if line2.is_some() { h1 + 24.0 } else { h1 });
    let mut c = Canvas::new((w * k).ceil() as u32, (h * k).ceil() as u32);
    c.k = k;
    c.rect(0.0, 0.0, w * k, h * k, SLATE, 1.0);
    c.rect(0.0, 0.0, mark * k, h * k, tone, 1.0);
    let mut x = mark + pad;
    for (i, (t, weight, size, colour)) in parts.iter().enumerate() {
        // (Figures and labels on one middle line.)
        let top = h1 / 2.0 - size * if *weight >= 600 { 0.66 } else { 0.62 };
        c.text(x * k, top * k, size * k, *weight, *colour, 1.0, Align::Left, t);
        x += widths[i] + if *weight >= 600 { gap } else { gap * 0.5 };
    }
    // The line of the last frames' times: a bar each, the top at 50 ms (or the longest), the
    // hitches in amber.
    let gx = w1 - pad - graph_w;
    let (gy, gh) = (8.0, h1 - 16.0);
    let top = s.line.iter().copied().fold(HITCH_MS, f32::max);
    let n = s.line.len().min(LINE);
    let bar = graph_w / LINE as f32;
    for (i, &ms) in s.line.iter().skip(s.line.len() - n).enumerate() {
        let x0 = gx + (LINE - n + i) as f32 * bar;
        let hgt = (ms / top).clamp(0.04, 1.0) * gh;
        let colour = if ms > HITCH_MS { AMBER } else { GREEN };
        c.rect(x0 * k, (gy + gh - hgt) * k, (x0 + bar * 0.8) * k, (gy + gh) * k, colour, if ms > HITCH_MS { 1.0 } else { 0.7 });
    }
    if let Some(t) = line2 {
        c.rect((mark + pad) * k, h1 * k, (w - pad) * k, (h1 + 1.0) * k, MIST, 0.25);
        c.text((mark + pad) * k, (h1 + 4.0) * k, 13.0 * k, 400, MIST, 1.0, Align::Left, &t);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_is_opaque_and_fits_a_small_screen() {
        let f = Figures {
            fps: Some(58.0),
            screen_fps: Some(116.0),
            low1_fps: Some(41.0),
            line: (0..80).map(|i| if i % 17 == 0 { 70.0 } else { 16.6 }).collect(),
            memory: Some((7.4, 9.1, 11.5)),
        };
        assert!(f.hitching());
        let (p, inset) = picture(&f, 720, 100);
        assert_eq!(p.pixels.len(), (p.width * p.height) as usize);
        assert!(p.width + 2 * inset <= 1280 && p.height + 2 * inset <= 720, "{}x{}", p.width, p.height);
        assert!(p.pixels.iter().any(|&px| px == SLATE));
        let small = picture(&Figures { memory: None, ..f }, 720, 100).0;
        assert!(small.height < p.height);
    }
}
