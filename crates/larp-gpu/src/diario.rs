//! Welcome to Vice's performance diary (10/12): each game played leaves one small file the launcher
//! draws its diary from. The whole game's frames, not a window of them: how many, the mean rate,
//! the 1 % and 0.1 % lows, the hitches (frames over 50 and over 100 ms), the longest frame, the
//! most memory the game and the card held, and every ten seconds the rate and the worst frame of
//! those ten seconds, for the launcher's graph.
//!
//! The first [`WARM_S`] seconds (the start, the menu) are not counted, nor frames of a second or
//! more (a load, the window left): they are counted apart as stops. A frame costs a lock of a mutex
//! no other thread takes but every ten seconds, an addition into a histogram and a comparison.
//!
//! The file, `<dir>\<id>.json`, is written every [`SAVE_S`] seconds on a thread of its own (a write
//! of the disk must not hold the present) and once more as the game ends ([`save_now`]). `<dir>`
//! is `WTV_DIARIO` or `%LOCALAPPDATA%\WelcomeToVice\diario`; `<id>`, `WTV_DIARIO_ID` (the launcher
//! names the game it starts, to put its own notes beside: what changed) or the start's date and time.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Not counted after the start, seconds.
const WARM_S: f64 = 30.0;
/// Written this often, seconds.
const SAVE_S: u64 = 30;
/// A point of the graph each this many seconds.
const POINT_S: f64 = 10.0;
/// The histogram's step, ms, and its last bin's top (longer frames go in the last).
const STEP_MS: f32 = 0.25;
const BINS: usize = 1000;
/// A frame this long or longer is a stop, not a frame (a load, the window left).
const STOP_MS: f32 = 1000.0;

struct Diary {
    started: Instant,
    /// The start's date and time, and the game's name in the diary (the launcher's, or the stamp).
    stamp: String,
    id: String,
    frames: u64,
    sum_ms: f64,
    bins: Vec<u32>,
    over_50: u32,
    over_100: u32,
    longest_ms: f32,
    stops: u32,
    /// The point being counted: its start (seconds), frames, time and worst frame.
    point: (f64, u32, f64, f32),
    points: Vec<(u32, f32, f32)>,
    ram_gb: f32,
    vram_gb: f32,
    last_save: Instant,
    /// The places marked from the caderno (F1): when (seconds from the start), the rate of the last ten
    /// seconds then, and where the player was (if the title said).
    marks: Vec<(u32, f32, Option<[f32; 3]>)>,
}

/// This game so far, for the caderno (F1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Agora {
    /// Seconds since the start, and whether the frames are counted yet (after the first 30 s).
    pub segundos: u64,
    pub contando: bool,
    pub fps: f32,
    pub fps_1: f32,
    pub engasgos: u32,
    pub por_minuto: f32,
    pub maior_ms: f32,
    pub marcas: usize,
}

/// This game so far.
pub fn agora() -> Agora {
    let held = DIARY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = held.as_ref() else { return Agora::default() };
    let counted_s = (d.started.elapsed().as_secs_f64() - WARM_S).max(0.0);
    Agora {
        segundos: d.started.elapsed().as_secs(),
        contando: d.frames > 0,
        fps: if d.frames > 0 { (d.frames as f64 * 1000.0 / d.sum_ms) as f32 } else { 0.0 },
        fps_1: if d.frames >= 100 { 1000.0 / d.low(0.01) } else { 0.0 },
        engasgos: d.over_50,
        por_minuto: if counted_s > 1.0 { (f64::from(d.over_50) * 60.0 / counted_s) as f32 } else { 0.0 },
        maior_ms: d.longest_ms,
        marcas: d.marks.len(),
    }
}

/// A place marked now (the caderno's "Marcar este lugar"), `at` where the player is; how many marks so far.
/// Written at once.
pub fn marcar(at: Option<[f32; 3]>) -> usize {
    let mut held = DIARY.lock().unwrap_or_else(|e| e.into_inner());
    let d = held.get_or_insert_with(Diary::new);
    let recent = d.points.last().map(|p| p.1).or_else(|| (d.point.1 > 0).then(|| (f64::from(d.point.1) * 1000.0 / d.point.2.max(1.0)) as f32));
    d.marks.push((d.started.elapsed().as_secs() as u32, recent.unwrap_or(0.0), at));
    let (n, text, id) = (d.marks.len(), d.json(), d.id.clone());
    drop(held);
    let _ = std::thread::Builder::new().name("wtv-diario".into()).spawn(move || write(&text, &id));
    n
}

static DIARY: Mutex<Option<Diary>> = Mutex::new(None);

/// One of the title's frames, `ms` after the one before.
pub(crate) fn frame(ms: f32) {
    let mut held = DIARY.lock().unwrap_or_else(|e| e.into_inner());
    let d = held.get_or_insert_with(Diary::new);
    let at = d.started.elapsed().as_secs_f64();
    if at < WARM_S || ms <= 0.0 {
        return;
    }
    if ms >= STOP_MS {
        d.stops += 1;
        return;
    }
    d.frames += 1;
    d.sum_ms += f64::from(ms);
    d.bins[((ms / STEP_MS) as usize).min(BINS - 1)] += 1;
    d.over_50 += u32::from(ms > 50.0);
    d.over_100 += u32::from(ms > 100.0);
    d.longest_ms = d.longest_ms.max(ms);
    if d.point.1 == 0 {
        d.point.0 = at;
    }
    d.point.1 += 1;
    d.point.2 += f64::from(ms);
    d.point.3 = d.point.3.max(ms);
    if at - d.point.0 >= POINT_S {
        let (from, n, sum, worst) = d.point;
        d.points.push((from as u32, (f64::from(n) * 1000.0 / sum.max(1.0)) as f32, worst));
        d.point = (at, 0, 0.0, 0.0);
        // The memory now and then (the queries are system calls: not at each frame).
        let (resident, _, _) = crate::overlay::perf::ram();
        d.ram_gb = d.ram_gb.max(resident as f32 / GB);
        if let Some(g) = crate::host::host().and_then(|h| h.video_memory_groups()) {
            d.vram_gb = d.vram_gb.max(g[0][1] as f32 / GB);
        }
    }
    if d.last_save.elapsed() >= Duration::from_secs(SAVE_S) {
        d.last_save = Instant::now();
        let (text, id) = (d.json(), d.id.clone());
        let _ = std::thread::Builder::new().name("wtv-diario".into()).spawn(move || write(&text, &id));
    }
}

const GB: f32 = (1u64 << 30) as f32;

/// Written now, on this thread (the game ends).
pub fn save_now() {
    let made = DIARY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|d| (d.json(), d.id.clone()));
    if let Some((text, id)) = made {
        write(&text, &id);
    }
}

fn write(text: &str, id: &str) {
    let Some(dir) = dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(format!("{id}.json"));
    let part = file.with_extension("json.parte");
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, &file);
    }
}

fn dir() -> Option<std::path::PathBuf> {
    if let Some(d) = std::env::var_os("WTV_DIARIO").filter(|d| !d.is_empty()) {
        return Some(d.into());
    }
    std::env::var_os("LOCALAPPDATA").map(|l| std::path::Path::new(&l).join(r"WelcomeToVice\diario"))
}

/// The game's name in the diary: the launcher's, or the start's date and time.
fn id_for(stamp: &str) -> String {
    let given = std::env::var("WTV_DIARIO_ID").unwrap_or_default();
    if !given.is_empty() && given.len() <= 64 && given.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        given
    } else {
        stamp.to_owned()
    }
}

/// The local date and time, `20261210_213500`.
fn now_stamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: a plain structure the call fills in.
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}{:02}{:02}_{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

impl Diary {
    fn new() -> Diary {
        let stamp = now_stamp();
        Diary {
            started: Instant::now(),
            id: id_for(&stamp),
            stamp,
            frames: 0,
            sum_ms: 0.0,
            bins: vec![0; BINS],
            over_50: 0,
            over_100: 0,
            longest_ms: 0.0,
            stops: 0,
            point: (0.0, 0, 0.0, 0.0),
            points: Vec::new(),
            ram_gb: 0.0,
            vram_gb: 0.0,
            last_save: Instant::now(),
            marks: Vec::new(),
        }
    }

    /// The frame time a `share` of the frames are at or over, ms (the histogram's bin's top).
    fn low(&self, share: f64) -> f32 {
        let want = ((self.frames as f64 * share).ceil() as u64).max(1);
        let mut seen = 0u64;
        for (i, &n) in self.bins.iter().enumerate().rev() {
            seen += u64::from(n);
            if seen >= want {
                return (i + 1) as f32 * STEP_MS;
            }
        }
        0.0
    }

    fn json(&self) -> String {
        let rate = |ms: f32| if ms > 0.0 { 1000.0 / ms } else { 0.0 };
        let mean = if self.frames > 0 { (self.frames as f64 * 1000.0 / self.sum_ms) as f32 } else { 0.0 };
        let (generation, _, _, _) = crate::overlay::perf::generation();
        let points: Vec<String> = self.points.iter().map(|(s, f, w)| format!("[{s},{f:.1},{w:.1}]")).collect();
        let marks: Vec<String> = self
            .marks
            .iter()
            .map(|(s, f, at)| match at {
                Some([x, y, z]) => format!("[{s},{f:.1},{x:.2},{y:.2},{z:.2}]"),
                None => format!("[{s},{f:.1}]"),
            })
            .collect();
        format!(
            "{{\"versao\":1,\"id\":\"{}\",\"inicio\":\"{}\",\"segundos\":{},\"quadros\":{},\"fps\":{mean:.1},\"fps_1\":{:.1},\"fps_01\":{:.1},\
             \"engasgos_50\":{},\"engasgos_100\":{},\"maior_ms\":{:.1},\"paradas\":{},\"ram_gb\":{:.1},\"vram_gb\":{:.1},\
             \"geracao\":{generation},\"pontos\":[{}],\"marcas\":[{}]}}\n",
            self.id,
            self.stamp,
            self.started.elapsed().as_secs(),
            self.frames,
            rate(self.low(0.01)),
            rate(self.low(0.001)),
            self.over_50,
            self.over_100,
            self.longest_ms,
            self.stops,
            self.ram_gb,
            self.vram_gb,
            points.join(","),
            marks.join(","),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lows_and_the_hitches_are_counted() {
        let mut d = Diary::new();
        for i in 0..1000 {
            let ms = if i % 100 == 0 { 60.0 } else { 16.0 };
            d.frames += 1;
            d.sum_ms += ms as f64;
            d.bins[((ms / STEP_MS) as usize).min(BINS - 1)] += 1;
            d.over_50 += u32::from(ms > 50.0);
        }
        // One frame in a hundred at 60 ms: the 1 % low is that frame's rate.
        assert!((d.low(0.01) - 60.25).abs() < 0.01, "{}", d.low(0.01));
        assert!((d.low(0.5) - 16.25).abs() < 0.01);
        assert_eq!(d.over_50, 10);
        assert!(d.json().contains("\"engasgos_50\":10"));
    }
}
