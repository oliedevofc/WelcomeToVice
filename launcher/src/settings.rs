//! The `VICTORY_*`, `LARP_*` and `WTV_*` (ours, in the engine) settings: a batch file of `set NAME=value` lines (`scripts/ajustes.cmd`, or one of the player's
//! own), and a second one of what the player changed, here or in the title's F1 menu (which writes the same file).

use std::collections::BTreeMap;
use std::path::Path;

/// Where files are is `victory.toml`'s to say, never the settings'.
pub const PATHS: [&str; 5] =
    ["VICTORY_CONFIG", "VICTORY_GAME_DIR", "VICTORY_CACHE_DIR", "VICTORY_DATA_DIR", "VICTORY_MENU_FILE"];
/// Only for NVIDIA cards.
const NVIDIA: [&str; 3] = ["VICTORY_VIEW_BYTES", "VICTORY_DYNAMIC_SLOTS", "VICTORY_LDS_REGIONS"];
/// Nothing without the Streamline SDK.
const STREAMLINE: [&str; 6] = [
    "VICTORY_STREAMLINE",
    "VICTORY_DLSS",
    "VICTORY_DLSS_PRESET",
    "VICTORY_DLSS_NO_COPIES",
    "VICTORY_FRAMEGEN",
    "VICTORY_FRAMEGEN_X",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub name: String,
    pub title: String,
    pub group: String,
    pub help: String,
    pub choices: Vec<String>,
    pub value: String,
}

/// `set NAME=value` or `set "NAME=value"`.
fn set_line(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let rest = line.get(..4).filter(|w| w.eq_ignore_ascii_case("set ")).map(|_| line[4..].trim())?;
    let rest = rest.strip_prefix('"').map_or(rest, |r| r.trim_end_matches('"'));
    let (name, value) = rest.split_once('=')?;
    let name = name.trim();
    ((name.starts_with("VICTORY_") || name.starts_with("LARP_") || name.starts_with("WTV_"))
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && !PATHS.contains(&name))
    .then(|| (name.to_owned(), value.trim().to_owned()))
}

fn rem_line(line: &str) -> Option<&str> {
    let line = line.trim();
    line.get(..4).filter(|w| w.eq_ignore_ascii_case("rem ")).map(|_| line[4..].trim())
}

/// The settings of a batch file in its order, with what the `rem` line above each says.
pub fn parse(text: &str) -> Vec<Setting> {
    let mut found: Vec<Setting> = Vec::new();
    let mut group = "Ajustes".to_owned();
    let mut note = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some(rem) = rem_line(line) {
            if let Some(name) = rem.strip_prefix("==").and_then(|r| r.strip_suffix("==")) {
                group = name.trim().to_owned();
                note.clear();
            } else if set_line(rem).is_none() {
                note = rem.to_owned();
            }
            continue;
        }
        if let Some((name, value)) = set_line(line) {
            let mut parts = note.splitn(3, '~').map(str::trim);
            let (title, choices, help) = match (parts.next(), parts.next(), parts.next()) {
                (Some(t), Some(c), Some(h)) => (
                    t.to_owned(),
                    if c.is_empty() { Vec::new() } else { c.split(';').map(|s| s.trim().to_owned()).collect() },
                    if h == "-" { String::new() } else { h.to_owned() },
                ),
                _ => (plain_title(&name), Vec::new(), note.clone()),
            };
            let choices = if choices.is_empty() && (value == "0" || value == "1") && !note.contains('~') {
                vec!["0".to_owned(), "1".to_owned()]
            } else {
                choices
            };
            found.retain(|s| s.name != name);
            found.push(Setting { name, title, group: group.clone(), help, choices, value });
        }
        note.clear();
    }
    found
}

/// `VICTORY_SEND_ASIDE` as `Send aside` (and `LARP_SKIP_INTRO` as `Skip intro`).
pub fn plain_title(name: &str) -> String {
    let words = name.trim_start_matches("VICTORY_").trim_start_matches("LARP_").trim_start_matches("WTV_").replace('_', " ").to_lowercase();
    let mut letters = words.chars();
    letters.next().map(|f| f.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

/// What a file of changes sets.
pub fn changes(text: &str) -> BTreeMap<String, String> {
    text.trim_start_matches('\u{feff}').lines().filter_map(set_line).collect()
}

pub fn read(path: &Path) -> String {
    // (Without the mark Notepad may put in front: the first line would not be read.)
    let text = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text)
}

/// `text` with `name` set to `value`, or with no line of it; every other line as it was.
pub fn changed(text: &str, name: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| set_line(l).is_none_or(|(n, _)| n != name))
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        lines.push("rem Mudado no launcher ou no menu F1; vale mais que os ajustes do projeto".to_owned());
    }
    if let Some(value) = value {
        lines.push(format!("set {name}={value}"));
    }
    lines.join("\r\n") + "\r\n"
}

/// What a step is given: the settings, the player's changes over them, without what this PC has no use for.
/// (An empty value is no value, as `set NAME=` in a batch file.)
pub fn effective(
    base: &[Setting],
    over: &BTreeMap<String, String>,
    nvidia: bool,
    streamline: Option<&Path>,
) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = base.iter().map(|s| (s.name.clone(), s.value.clone())).collect();
    all.extend(over.iter().map(|(n, v)| (n.clone(), v.clone())));
    if !nvidia {
        NVIDIA.iter().for_each(|n| drop(all.remove(*n)));
    }
    // (On unless the settings say 0: the engine of 1.0 takes only the folder, as the DLSS models' and Streamline's;
    // the project's settings no longer have the key.)
    let asked = all.get("VICTORY_STREAMLINE").is_none_or(|v| v != "0");
    all.remove("VICTORY_STREAMLINE_DIR");
    match streamline {
        Some(dir) if nvidia && asked => {
            all.insert("VICTORY_STREAMLINE_DIR".into(), dir.display().to_string());
        }
        _ => STREAMLINE.iter().for_each(|n| drop(all.remove(*n))),
    }
    all.retain(|_, v| !v.is_empty());
    all
}

/// What the engine's package says of itself (`versao`, `tradutor`, `chaves`, `tela`), one `name=value` a line.
pub const ENGINE_NOTE: &str = r"motor\motor.txt";

pub fn engine_note(root: &Path) -> BTreeMap<String, String> {
    read(&root.join(ENGINE_NOTE))
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned())))
        .collect()
}

/// The screen's settings: the page Tela and the F1 menu write them; the engine does them (the engine with the screen
/// module, 3 December 2026: crates/victory-hle/src/modules/screen.rs).
pub const SCREEN: [&str; 3] = ["VICTORY_WINDOW_MODE", "VICTORY_RESOLUTION", "VICTORY_REFRESH"];
/// (The engine of 1.0, LARP's core, has no exclusive full screen: it shows `fullscreen` borderless, and it takes no
/// refresh rate.)
pub const WINDOW_MODES: [(&str, &str); 2] = [("borderless", "Tela cheia em janela"), ("windowed", "Janela")];

/// The window mode as the engine reads it (either language; the F1 menu may write it), or "" for none: the engine's
/// own window, and then the size is not used. The exclusive full screen of the older engines is borderless now.
pub fn window_mode(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().replace([' ', '_'], "-").as_str() {
        "windowed" | "window" | "janela" => "windowed",
        "borderless" | "sem-borda" | "semborda" | "janela-sem-borda" | "tela-cheia-em-janela" => "borderless",
        "exclusive" | "fullscreen" | "exclusiva" | "tela-cheia" | "tela-cheia-exclusiva" => "borderless",
        _ => "",
    }
}

/// Whether the engine uses that screen setting in that mode: the size only in a window (borderless covers the
/// display as it is); the rate never (the engine of 1.0 takes none).
pub fn screen_used(name: &str, mode: &str) -> bool {
    match name {
        "VICTORY_RESOLUTION" => window_mode(mode) == "windowed",
        "VICTORY_REFRESH" => false,
        _ => true,
    }
}

/// A screen setting's value as the player reads it.
pub fn shown(name: &str, value: &str) -> Option<String> {
    match name {
        "VICTORY_WINDOW_MODE" => WINDOW_MODES.iter().find(|m| m.0 == window_mode(value)).map(|m| m.1.to_owned()),
        "VICTORY_RESOLUTION" => value.split_once('x').map(|(w, h)| format!("{w} × {h}")),
        "VICTORY_REFRESH" if !value.is_empty() => Some(format!("{value} Hz")),
        _ => None,
    }
}

/// The graphics preset, as on the Xbox, with one level below the Series S (the user, 6 December 2026: "um sistema de
/// predefinição estilo do Xbox Series S e X, porém com 3 níveis"). The engine does not read this key: choosing a level
/// writes its settings below (the F1 menu can still change each one). The title always starts as a Series S.
pub const PRESET: &str = "VICTORY_XBOX_PRESET";
/// The title's own Graphics tab in its Settings (off unless the player turns it on here).
pub const GRAPHICS_TAB: &str = "VICTORY_GAME_MENU_GRAPHICS";

/// A level: its value, its name, the console the title is started as, and the settings it writes. Textures: the F1
/// menu's levels (`1,1024` is the Series S's own limit of 1,024 a side, `2,1024` at most 512). Detail: the share of the
/// title's distances of detail. The upscaler's quality: 2/3 as on the Series S, the whole size as on the Series X.
pub struct Preset {
    pub value: &'static str,
    pub name: &'static str,
    pub console: &'static str,
    pub sets: [(&'static str, &'static str); 2],
    /// The upscaler's quality ([`UPSCALES`]).
    pub upscale: &'static str,
}

pub const PRESETS: [Preset; 3] = [
    Preset {
        value: "leve",
        name: "Leve",
        console: "series-s",
        sets: [("VICTORY_TEXTURE_DROP", "2,1024"), ("VICTORY_TC_SET", "lod_mult=0.4")],
        upscale: "desempenho",
    },
    Preset {
        value: "series-s",
        name: "Series S",
        console: "series-s",
        sets: [("VICTORY_TEXTURE_DROP", "1,1024"), ("VICTORY_TC_SET", "lod_mult=0.6")],
        upscale: "qualidade",
    },
    Preset {
        value: "series-x",
        name: "Series X",
        // (The title started as a Series X never makes the FidelityFX context the engine puts DLSS in: no DLSS at
        // all, runs of 06/12 15:23-15:28. The Series X's choices, the title as a Series S; the engine gives it the
        // Series X's memory for the card at the whole size.)
        console: "series-s",
        sets: [("VICTORY_TEXTURE_DROP", ""), ("VICTORY_TC_SET", "lod_mult=1")],
        upscale: "dlaa",
    },
];

/// The level of a value ("" or one not known: the Series S).
pub fn preset(value: &str) -> &'static Preset {
    PRESETS.iter().find(|p| p.value == value.trim()).unwrap_or(&PRESETS[1])
}

/// The console the title starts as.
pub fn console_of(value: &str) -> &'static str {
    preset(value).console
}

/// The upscaler's quality, as the page Imagem shows it: not a key of the engine, but what the keys below say
/// (`VICTORY_UPSCALER=6` is the title's own at 100%, neither DLSS nor FSR). DLSS on NVIDIA's cards, FSR for the PC on
/// the others (the user, 05/12: one or the other, never both), as the F1 menu does.
pub const UPSCALE: &str = "WTV_UPSCALE";
pub const UPSCALES: [(&str, &str, &str); 5] = [
    // (value, name, VICTORY_FFX_SCALE)
    ("nativo", "Nativo (o do jogo)", ""),
    ("dlaa", "DLAA (100%)", "1"),
    ("qualidade", "Qualidade (67%)", ""),
    ("equilibrado", "Equilibrado (58%)", "0.58"),
    ("desempenho", "Desempenho (50%)", "0.5"),
];

/// The upscaler's quality the keys have now.
pub fn upscale_of(upscaler: &str, scale: &str) -> &'static str {
    if upscaler.trim() == "6" {
        return "nativo";
    }
    match scale.trim() {
        "1" | "1.0" => "dlaa",
        "0.58" => "equilibrado",
        "0.5" => "desempenho",
        _ => "qualidade",
    }
}

/// The keys a quality writes (`nvidia`: DLSS, else FSR).
pub fn upscale_sets(value: &str, nvidia: bool) -> [(&'static str, &'static str); 5] {
    let native = value == "nativo";
    let scale = UPSCALES.iter().find(|u| u.0 == value).map_or("", |u| u.2);
    [
        ("VICTORY_UPSCALER", if native { "6" } else { "" }),
        ("VICTORY_RENDER_SCALE", if native { "1" } else { "" }),
        ("VICTORY_FFX_SCALE", scale),
        ("VICTORY_DLSS", if !native && nvidia { "1" } else { "0" }),
        ("VICTORY_FSR", if !native && !nvidia { "1" } else { "0" }),
    ]
}

/// The DLSS model ("" the driver's), the frame generation and how many frames it makes between two of the title's.
pub const DLSS_MODEL: &str = "VICTORY_DLSS_PRESET";
pub const DLSS_MODELS: [&str; 5] = ["", "J", "K", "L", "M"];
pub const FRAMEGEN: &str = "VICTORY_FRAMEGEN";
pub const FRAMEGEN_X: &str = "VICTORY_FRAMEGEN_X";
/// (0: started but making none until the F1 menu says how many; the engine keeps it at most what the card can.)
pub const FRAMEGEN_XS: [(&str, &str); 6] =
    [("0", "Nenhum (o F1 liga)"), ("1", "2x"), ("2", "3x"), ("3", "4x"), ("4", "5x"), ("5", "6x")];

/// The Universal MFG Unlocker (github.com/dashdogy/MFG-Unlocker, MIT; the user, 06/12: "pra quem quiser ativar"):
/// the frame generation of several frames on RTX cards before the 50. Not a key either: on is its DLL in the
/// engine's folder as `winmm.dll`, which the engine's executable imports, so Windows loads it from there. The player
/// downloads it; the launcher copies it from [`MFG_FILE`] in its own folder's `mods`.
pub const MFG: &str = "WTV_MFG";
pub const MFG_FILE: &str = "MFGUnlocker.dll";
pub const MFG_AS: &str = "winmm.dll";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_upscaler_qualities_go_both_ways() {
        for (value, _, _) in UPSCALES {
            let sets = upscale_sets(value, true);
            assert_eq!(upscale_of(sets[0].1, sets[2].1), value);
        }
        assert_eq!(upscale_sets("qualidade", false)[3..], [("VICTORY_DLSS", "0"), ("VICTORY_FSR", "1")]);
        assert_eq!(upscale_sets("nativo", true)[3..], [("VICTORY_DLSS", "0"), ("VICTORY_FSR", "0")]);
    }

    #[test]
    fn the_presets_go_from_light_to_series_x() {
        assert_eq!(preset("").name, "Series S");
        assert_eq!(preset("qualquer").console, "series-s");
        // (As a Series X the title has no DLSS: every level starts it as a Series S.)
        assert!(PRESETS.iter().all(|p| p.console == "series-s"));
        assert!(PRESETS.iter().all(|p| p.sets.iter().map(|s| s.0).eq(PRESETS[0].sets.iter().map(|s| s.0))));
    }

    const TEXT: &str = "@echo off\r\nrem == Imagem ==\r\nrem Ray tracing ~ 0;1 ~ Raios.\r\nset VICTORY_BVH_BUILDER=0\r\n\
        rem Modelo ~ ;J;K ~ -\r\nset VICTORY_DLSS_PRESET=\r\nrem livre: 14 ms ~ sem forma\r\nset \"VICTORY_CACHE_DIR=C:\\x\"\r\n\
        rem set VICTORY_SEND_CHANGED=1\r\nrem nota\r\nset VICTORY_THIN=1\r\nset VICTORY_STREAMLINE=1\r\nset VICTORY_DLSS=1\r\n";

    #[test]
    fn reads_settings_and_their_notes() {
        let all = parse(TEXT);
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["VICTORY_BVH_BUILDER", "VICTORY_DLSS_PRESET", "VICTORY_THIN", "VICTORY_STREAMLINE", "VICTORY_DLSS"]);
        assert_eq!((all[0].title.as_str(), all[0].group.as_str(), all[0].help.as_str()), ("Ray tracing", "Imagem", "Raios."));
        assert_eq!(all[0].choices, ["0", "1"]);
        assert_eq!((all[1].choices.as_slice(), all[1].help.as_str()), (["".to_owned(), "J".into(), "K".into()].as_slice(), ""));
        assert_eq!((all[2].title.as_str(), all[2].help.as_str()), ("Thin", "nota"));
    }

    #[test]
    fn a_change_keeps_the_other_lines() {
        let a = changed("rem x\r\nset VICTORY_A=1\r\nset VICTORY_AB=2\r\n", "VICTORY_A", Some("3"));
        assert_eq!(a, "rem x\r\nset VICTORY_AB=2\r\nset VICTORY_A=3\r\n");
        assert_eq!(changed(&a, "VICTORY_A", None), "rem x\r\nset VICTORY_AB=2\r\n");
        assert_eq!(changes(&a).len(), 2);
    }

    #[test]
    fn the_package_says_what_shaders_depend_on() {
        let root = std::env::temp_dir().join(format!("wtv-motor-{}", std::process::id()));
        std::fs::create_dir_all(root.join("motor")).unwrap();
        std::fs::write(root.join(ENGINE_NOTE), "# nota\r\nversao=v0.6.0\r\ntradutor=41\r\nchaves=VICTORY_NEW VICTORY_X\r\n").unwrap();
        assert_eq!(engine_note(&root)["versao"], "v0.6.0");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(shown("VICTORY_WINDOW_MODE", "borderless").as_deref(), Some("Tela cheia em janela"));
        assert_eq!(shown("VICTORY_RESOLUTION", "2560x1440").as_deref(), Some("2560 × 1440"));
        assert_eq!(shown("VICTORY_REFRESH", ""), None);
        assert_eq!(shown("VICTORY_WINDOW_MODE", " Tela cheia exclusiva ").as_deref(), Some("Tela cheia em janela"));
        assert_eq!(window_mode("tela_cheia_em_janela"), "borderless");
        assert_eq!(window_mode("cheia"), "");
        assert!(screen_used("VICTORY_RESOLUTION", "janela") && !screen_used("VICTORY_REFRESH", "exclusive"));
        assert!(!screen_used("VICTORY_RESOLUTION", "exclusive"));
        assert!(!screen_used("VICTORY_REFRESH", "windowed") && !screen_used("VICTORY_RESOLUTION", "borderless"));
        assert!(!screen_used("VICTORY_RESOLUTION", "") && screen_used("VICTORY_WINDOW_MODE", ""));
    }

    #[test]
    fn what_this_pc_cannot_use_is_left_out() {
        let base = parse(TEXT);
        let over = changes("set VICTORY_BVH_BUILDER=1\r\nset VICTORY_LDS_REGIONS=1\r\n");
        let without = effective(&base, &over, false, None);
        assert_eq!(without.keys().collect::<Vec<_>>(), ["VICTORY_BVH_BUILDER", "VICTORY_THIN"]);
        assert_eq!(without["VICTORY_BVH_BUILDER"], "1");
        let with = effective(&base, &over, true, Some(Path::new("S")));
        assert!(with.contains_key("VICTORY_LDS_REGIONS") && with["VICTORY_STREAMLINE_DIR"] == "S" && with["VICTORY_DLSS"] == "1");
        // Settings without the key (the project's of 1.0): the folder still goes; 0 keeps it back.
        let lean = parse("set VICTORY_KEYS_NATIVE=1\r\nset LARP_SKIP_INTRO=0\r\n");
        let all = effective(&lean, &BTreeMap::new(), true, Some(Path::new("S")));
        assert_eq!(all["VICTORY_STREAMLINE_DIR"], "S");
        assert_eq!(all["LARP_SKIP_INTRO"], "0");
        // Our own engine switches (`WTV_*`) go to the engine as larp's do.
        let ours = effective(&lean, &changes("set WTV_LEGACY_MUL=plain\r\n"), true, None);
        assert_eq!(ours["WTV_LEGACY_MUL"], "plain");
        assert_eq!(plain_title("WTV_LEGACY_MUL"), "Legacy mul");
        let off = effective(&lean, &changes("set VICTORY_STREAMLINE=0\r\n"), true, Some(Path::new("S")));
        assert!(!off.contains_key("VICTORY_STREAMLINE_DIR"));
    }
}
