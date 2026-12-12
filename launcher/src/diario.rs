//! The performance diary (10/12): each game played leaves a line the launcher draws on Início.
//!
//! The engine writes, every 30 s and as the game ends, `<dir>\<id>.json`: the game's mean rate, its 1 % low,
//! its hitches (frames over 50 and 100 ms), its longest frame, the memory and a point every ten seconds. Before
//! the game opens the launcher writes `<dir>\<id>.contexto` beside it: the engine, the driver, the launcher's
//! version and the settings, `name=value` a line. What changed from one game to the next is told from those.
//! `<dir>` is `%LOCALAPPDATA%\WelcomeToVice\diario`; `<id>` the start's date and time, given to the engine in
//! `WTV_DIARIO_ID`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::json;

/// Shown on Início: the last games.
pub const SHOWN: usize = 14;
/// A game shorter than this (after the engine's 30 s of start) is not in the diary.
const LEAST_S: f64 = 90.0;

#[derive(Clone, Default, Debug)]
pub struct Entry {
    pub id: String,
    pub seconds: f64,
    pub fps: f64,
    pub low1: f64,
    pub hitches: f64,
    pub big_hitches: f64,
    pub longest_ms: f64,
    pub ram_gb: f64,
    pub vram_gb: f64,
    /// Frames shown for each of the title's (0: no frame generation).
    pub generation: f64,
    /// The rate every ten seconds.
    pub points: Vec<f64>,
    /// The places marked in the game (the caderno, F1): when (seconds from the start) and the rate then.
    pub marks: Vec<(f64, f64)>,
    pub context: BTreeMap<String, String>,
}

impl Entry {
    /// Hitches over 50 ms a minute.
    pub fn per_minute(&self) -> f64 {
        self.hitches * 60.0 / self.seconds.max(1.0)
    }
    /// `10/12 21:35`.
    pub fn when(&self) -> String {
        let d = self.id.as_bytes();
        if d.len() >= 13 && d[8] == b'_' {
            format!("{}/{} {}:{}", &self.id[6..8], &self.id[4..6], &self.id[9..11], &self.id[11..13])
        } else {
            self.id.clone()
        }
    }
    /// `10/12`.
    pub fn day(&self) -> String {
        self.when().split(' ').next().unwrap_or_default().to_owned()
    }
    /// `42 min`.
    pub fn length(&self) -> String {
        let m = (self.seconds / 60.0).round() as u64;
        if m >= 60 { format!("{}h{:02}", m / 60, m % 60) } else { format!("{m} min") }
    }
}

pub fn dir() -> PathBuf {
    std::env::var_os("WTV_DIARIO")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join(r"WelcomeToVice\diario"))
}

/// A new game's name: the date and time now, `20261210_213512`.
pub fn new_id() -> String {
    format!("{}{:02}", crate::pc::stamp(), crate::pc::second())
}

/// The last [`SHOWN`] games, oldest first.
pub fn load() -> Vec<Entry> {
    load_from(&dir())
}

fn load_from(dir: &std::path::Path) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_owned))
        .collect();
    names.sort();
    let mut all: Vec<Entry> = names.iter().rev().filter_map(|n| entry(dir, n)).take(SHOWN).collect();
    all.reverse();
    all
}

fn entry(dir: &std::path::Path, id: &str) -> Option<Entry> {
    let v = json::parse(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?)?;
    let n = |k: &str| v.get(k).num();
    let e = Entry {
        id: id.to_owned(),
        seconds: n("segundos"),
        fps: n("fps"),
        low1: n("fps_1"),
        hitches: n("engasgos_50"),
        big_hitches: n("engasgos_100"),
        longest_ms: n("maior_ms"),
        ram_gb: n("ram_gb"),
        vram_gb: n("vram_gb"),
        generation: n("geracao"),
        points: v.get("pontos").list().iter().map(|p| p.at(1).num()).collect(),
        marks: v.get("marcas").list().iter().map(|m| (m.at(0).num(), m.at(1).num())).collect(),
        context: context(&std::fs::read_to_string(dir.join(format!("{id}.contexto"))).unwrap_or_default()),
    };
    (e.seconds >= LEAST_S && n("quadros") > 0.0 && e.fps > 0.0).then_some(e)
}

fn context(text: &str) -> BTreeMap<String, String> {
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect()
}

/// What the launcher knows of the game about to open, kept beside the engine's numbers.
pub fn write_context(id: &str, context: &BTreeMap<String, String>) -> std::io::Result<()> {
    let dir = dir();
    std::fs::create_dir_all(&dir)?;
    let text: String = context.iter().map(|(k, v)| format!("{k}={}\r\n", v.replace(['\r', '\n'], " "))).collect();
    std::fs::write(dir.join(format!("{id}.contexto")), text)
}

/// What changed from `before` to `now`, in words; `title` names a setting.
pub fn changes(before: &Entry, now: &Entry, title: impl Fn(&str) -> String) -> Vec<String> {
    let (a, b) = (&before.context, &now.context);
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let got = |m: &BTreeMap<String, String>, k: &str| m.get(k).cloned().unwrap_or_default();
    if got(a, "motor") != got(b, "motor") {
        out.push("Motor novo".to_owned());
    }
    if got(a, "driver") != got(b, "driver") {
        out.push(format!("Driver {} → {}", or_dash(&got(a, "driver")), or_dash(&got(b, "driver"))));
    }
    if got(a, "launcher") != got(b, "launcher") {
        out.push(format!("Launcher {}", or_dash(&got(b, "launcher"))));
    }
    let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).filter(|k| k.starts_with("VICTORY_")).collect();
    for k in keys {
        let (x, y) = (got(a, k), got(b, k));
        if x != y {
            out.push(format!("{}: {} → {}", title(k), or_dash(&x), or_dash(&y)));
        }
    }
    out
}

fn or_dash(v: &str) -> String {
    if v.is_empty() { "—".to_owned() } else { v.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_and_their_changes_are_read() {
        let dir = std::env::temp_dir().join(format!("wtv-diario-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let game = |id: &str, fps: f64, secs: u32| {
            std::fs::write(
                dir.join(format!("{id}.json")),
                format!(
                    "{{\"versao\":1,\"id\":\"{id}\",\"segundos\":{secs},\"quadros\":9000,\"fps\":{fps},\"fps_1\":40.5,\"fps_01\":30,\
                     \"engasgos_50\":12,\"engasgos_100\":2,\"maior_ms\":180.5,\"paradas\":1,\"ram_gb\":9.5,\"vram_gb\":10.1,\"geracao\":0,\
                     \"pontos\":[[30,58.1,20.0],[40,60.2,18.0]],\"marcas\":[[300,41.5,1.0,2.0,3.0],[600,58.0]]}}"
                ),
            )
            .unwrap();
        };
        game("20261210_200000", 55.0, 600);
        game("20261210_210000", 61.0, 1200);
        game("20261210_220000", 61.0, 40); // too short
        std::fs::write(dir.join("20261210_200000.contexto"), "motor=aaa\r\ndriver=566.14\r\nVICTORY_DLSS=1\r\n").unwrap();
        std::fs::write(dir.join("20261210_210000.contexto"), "motor=bbb\r\ndriver=566.14\r\nVICTORY_DLSS=0\r\n").unwrap();
        let all = load_from(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].fps, 61.0);
        assert_eq!(all[1].points, vec![58.1, 60.2]);
        assert_eq!(all[1].marks, vec![(300.0, 41.5), (600.0, 58.0)]);
        assert_eq!(all[1].when(), "10/12 21:00");
        assert!((all[1].per_minute() - 0.6).abs() < 1e-9);
        let c = changes(&all[0], &all[1], |k| k.to_owned());
        assert_eq!(c, vec!["Motor novo".to_owned(), "VICTORY_DLSS: 1 → 0".to_owned()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
