//! Welcome to Vice's pill (10/12, made anew), painted: the frame thread only records the frames'
//! times ([`frame`]); a thread of its own paints the pill twice a second (GDI, Windows' own fonts,
//! `canvas`) into a picture the overlay blends over the output, in a corner.
//!
//! The pill: a bar at its left, green while the frames are steady and amber while they hitch; the
//! rate (and with frame generation the rate shown), the 1 % low of the last minute, and a line of
//! the last frames' times. Its larger size adds a line of memory: the game's RAM and the card's.
//! Straight corners, the colours of the title's pause menu. Also the notes under it ([`note`]).

pub(super) mod canvas;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use canvas::{Align, Canvas};

use super::perf::Size;

/// Painted anew this often, ms.
const EVERY_MS: f64 = 500.0;
/// What the 1 % low is of.
const MINUTE_MS: f64 = 60_000.0;
/// The fewest frames of the last minute for a 1 % low.
const LOWS_LEAST: usize = 100;
/// The frames the line shows.
const LINE: usize = 60;
/// A frame over this, or over half again the line's median, is a hitch.
const HITCH_MS: f32 = 50.0;

/// The output's size the pill was last asked for, as `width << 32 | height` (0: not yet).
static OUTPUT: AtomicU64 = AtomicU64::new(0);

/// What the pill is painted from.
#[derive(Clone)]
struct Snapshot {
    fps: f64,
    /// Frames the screen shows a second, with frame generation's.
    screen_fps: Option<f64>,
    low1_fps: Option<f64>,
    /// The last frames' times, ms, oldest first.
    line: Vec<f32>,
    hitching: bool,
    /// The game's RAM, the card's memory in use and its budget, GB (the larger size).
    memory: Option<(f64, f64, f64)>,
    height: u32,
}

/// The frames recorded while the pill shows.
struct Recorder {
    /// Ms of frames recorded, and the time, the presents' count and the frames at the last paint.
    now_ms: f64,
    counts: (f64, u64, u32),
    minute: VecDeque<(f64, f32)>,
    line: VecDeque<f32>,
    to_paint: Sender<Snapshot>,
}

static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

/// One of the title's frames, `ms` after the one before, while the pill shows at `size`.
pub(super) fn frame(ms: f32, presents: u64, size: Size) {
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    // (The size again under the lock hiding takes: a frame that read it before must not start a
    // record anew.)
    if super::perf::size() == Size::Off {
        return;
    }
    let r = held.get_or_insert_with(|| Recorder {
        now_ms: 0.0,
        counts: (0.0, presents, 0),
        minute: VecDeque::new(),
        line: VecDeque::with_capacity(LINE + 1),
        to_paint: painter(),
    });
    if ms <= 0.0 || ms >= 1000.0 {
        // (The first frame, or a stop: not a frame time.)
        r.counts = (r.now_ms, presents, 0);
        return;
    }
    r.now_ms += f64::from(ms);
    r.counts.2 += 1;
    r.minute.push_back((r.now_ms, ms));
    while r.minute.front().is_some_and(|f| r.now_ms - f.0 > MINUTE_MS) {
        r.minute.pop_front();
    }
    r.line.push_back(ms);
    while r.line.len() > LINE {
        r.line.pop_front();
    }
    if r.now_ms - r.counts.0 < EVERY_MS {
        return;
    }
    let snapshot = r.snapshot(presents, size);
    r.counts = (r.now_ms, presents, 0);
    let _ = r.to_paint.send(snapshot);
}

/// The size changed to `size`: off, the record and the picture go.
pub(super) fn sized(size: Size) {
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    if size == Size::Off {
        *held = None;
        super::hide_corner();
    }
}

impl Recorder {
    fn snapshot(&self, presents: u64, size: Size) -> Snapshot {
        let (at0, presents0, frames) = self.counts;
        let secs = ((self.now_ms - at0) / 1000.0).max(0.001);
        let fps = f64::from(frames) / secs;
        let (times, _, _, streamline) = super::perf::generation();
        let screen_fps = (times > 1).then(|| if streamline { fps * f64::from(times) } else { (presents - presents0) as f64 / secs });
        let mut minute: Vec<f32> = self.minute.iter().map(|f| f.1).collect();
        minute.sort_by(f32::total_cmp);
        let low1_fps = (minute.len() >= LOWS_LEAST).then(|| {
            let slow = minute[((minute.len() as f32 * 0.99) as usize).min(minute.len() - 1)];
            1000.0 / f64::from(slow.max(0.001))
        });
        let mut sorted: Vec<f32> = self.line.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        // Hitching: a frame of the last second or so over the mark.
        let hitching = self.line.iter().rev().take(60).any(|&ms| ms > HITCH_MS || (median > 0.0 && ms > median * 1.5 && ms > 25.0));
        let memory = (size == Size::Medium).then(|| {
            let (resident, _, _) = super::perf::ram();
            let gb = |b: u64| b as f64 / f64::from(1u32 << 30);
            let (used, budget) = crate::host::host().and_then(|h| h.video_memory_groups()).map_or((0, 0), |g| (g[0][1], g[0][0]));
            (gb(resident), gb(used), gb(budget))
        });
        let (_, height) = output();
        Snapshot { fps, screen_fps, low1_fps, line: self.line.iter().copied().collect(), hitching, memory, height }
    }
}

fn output() -> (u32, u32) {
    match OUTPUT.load(Ordering::Relaxed) {
        0 => (1920, 1080),
        v => ((v >> 32) as u32, v as u32),
    }
}

/// A painted picture: its size and straight-alpha pixels.
type Strip = Arc<(u32, u32, Vec<[u8; 4]>)>;

fn painter() -> Sender<Snapshot> {
    let (to, from) = std::sync::mpsc::channel::<Snapshot>();
    let _ = std::thread::Builder::new().name("wtv-pilula".into()).spawn(move || paint_loop(from));
    to
}

fn paint_loop(from: Receiver<Snapshot>) {
    while let Ok(mut s) = from.recv() {
        while let Ok(newer) = from.try_recv() {
            s = newer;
        }
        let c = pill(&s);
        let strip = Arc::new((c.w, c.h, straight(&c.px)));
        // Under the record's lock, which hiding takes: a picture made as the pill is hidden is not
        // shown after.
        let held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
        if held.is_some() && super::perf::size() != Size::Off {
            super::show_painted_in_corner(shows(strip));
        }
    }
}

// The title's pause menu's colours.
const SLATE: [u8; 3] = [0x18, 0x18, 0x22];
const WHITE: [u8; 3] = [0xf1, 0xf1, 0xf0];
const MIST: [u8; 3] = [170, 172, 188];
const GREEN: [u8; 3] = [120, 206, 140];
const AMBER: [u8; 3] = [0xec, 0xb8, 0x48];
const CYAN: [u8; 3] = [110, 200, 230];

/// Reference units (a 941-pixel-high screen) to pixels.
fn scale(height: u32) -> f32 {
    (height as f32 / 941.0).max(0.5) * super::panels::scale()
}

/// The pill for `s`.
fn pill(s: &Snapshot) -> Canvas {
    let k = scale(s.height);
    let (h1, mark, pad, gap) = (34.0, 4.0, 12.0, 10.0);
    let tone = if s.hitching { AMBER } else { GREEN };
    let mut parts: Vec<(String, i32, f32, [u8; 3])> = vec![(format!("{:.0}", s.fps), 600, 20.0, WHITE), ("FPS".into(), 400, 13.0, MIST)];
    if let Some(shown) = s.screen_fps {
        parts.push((format!("{shown:.0}"), 600, 20.0, CYAN));
        parts.push((larp_core::i18n::text("wtv.pilula.screen").into(), 400, 13.0, MIST));
    }
    parts.push(("1%".into(), 400, 13.0, MIST));
    parts.push((s.low1_fps.map_or("--".into(), |l| format!("{l:.0}")), 600, 20.0, WHITE));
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
    c.rect(0.0, 0.0, w * k, h * k, SLATE, 0.88 * super::panels::opacity().max(0.3));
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
    for (i, &ms) in s.line.iter().enumerate() {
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

/// `text` in a line of its own under the pill (in the corner when the pill is off) for `secs`
/// seconds (0: until another), painted for the output it is shown on.
pub(super) fn note(text: String, secs: u64) {
    static SHOWN: AtomicU64 = AtomicU64::new(0);
    let number = SHOWN.fetch_add(1, Ordering::Relaxed) + 1;
    let painted: Mutex<Option<((u32, u32), Strip)>> = Mutex::new(None);
    super::show_note(Arc::new(move |w, h| {
        let mut held = painted.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().is_none_or(|p| p.0 != (w, h)) {
            let c = note_picture(&text, h);
            *held = Some(((w, h), Arc::new((c.w, c.h, straight(&c.px)))));
        }
        let strip = &held.as_ref()?.1;
        (strip.1 > 0).then(|| (strip.0, strip.1, strip.2.clone()))
    }));
    if secs > 0 {
        let _ = std::thread::Builder::new().name("wtv-note".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(secs));
            if SHOWN.load(Ordering::Relaxed) == number {
                super::hide_note();
            }
        });
    }
}

fn note_picture(text: &str, height: u32) -> Canvas {
    let k = scale(height);
    let (pad, h, mark, size) = (12.0, 30.0, 4.0, 14.0);
    let mut probe = Canvas::new(1, 1);
    probe.k = k;
    let w = mark + pad + probe.measure(size * k, 400, text) / k + pad;
    let mut c = Canvas::new((w * k).ceil() as u32, (h * k).ceil() as u32);
    c.k = k;
    c.rect(0.0, 0.0, w * k, h * k, SLATE, 0.9);
    c.rect(0.0, 0.0, mark * k, h * k, AMBER, 1.0);
    c.text((mark + pad) * k, (h / 2.0 - size * 0.62) * k, size * k, 400, WHITE, 1.0, Align::Left, text);
    c
}

/// Premultiplied RGBA bytes as straight-alpha pixels.
pub(super) fn straight(px: &[u8]) -> Vec<[u8; 4]> {
    px.chunks_exact(4)
        .map(|p| {
            let a = p[3];
            if a == 0 {
                [0, 0, 0, 0]
            } else {
                let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
                [un(p[0]), un(p[1]), un(p[2]), a]
            }
        })
        .collect()
}

/// A painter for the overlay giving `strip`, if it was painted for that output.
fn shows(strip: Strip) -> super::Painter {
    let painted_for = output();
    Arc::new(move |w, h| {
        OUTPUT.store((u64::from(w) << 32) | u64::from(h), Ordering::Relaxed);
        ((w, h) == painted_for && strip.1 > 0).then(|| (strip.0, strip.1, strip.2.clone()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pill over a grey picture, written where `LARP_PANEL_PICTURES` says (nothing without it).
    #[test]
    fn pictures() {
        let Some(dir) = std::env::var_os("LARP_PANEL_PICTURES") else { return };
        larp_core::i18n::initialize(None);
        let line: Vec<f32> = (0..LINE).map(|i| if i % 37 == 0 { 70.0 } else { 16.0 + (i % 5) as f32 }).collect();
        for (name, hitching, memory, screen) in
            [("pilula", false, None, None), ("pilula-engasgo", true, None, Some(120.0)), ("pilula-memoria", false, Some((9.6, 10.2, 11.5)), None)]
        {
            let s = Snapshot { fps: 60.0, screen_fps: screen, low1_fps: Some(52.0), line: line.clone(), hitching, memory, height: 1080 };
            let c = pill(&s);
            let shown = straight(&c.px);
            let (w, h) = (c.w + 40, c.h + 40);
            let mut px = vec![[70u8, 90, 110]; (w * h) as usize];
            for y in 0..c.h {
                for x in 0..c.w {
                    let [r, g, b, a] = shown[(y * c.w + x) as usize];
                    let d = &mut px[((20 + y) * w + 20 + x) as usize];
                    let mix = |o: u8, c: u8| ((u32::from(c) * u32::from(a) + u32::from(o) * (255 - u32::from(a))) / 255) as u8;
                    *d = [mix(d[0], r), mix(d[1], g), mix(d[2], b)];
                }
            }
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            out.extend(px.iter().flatten());
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).expect("written");
        }
    }
}
