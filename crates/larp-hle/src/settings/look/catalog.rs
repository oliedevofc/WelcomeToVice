//! Welcome to Vice: the F1 menu's rows that are the launcher's now (every
//! one but the Teleport tab and the overlay's), as the menu shows them: its
//! words, values and help, in the language chosen. `WelcomeToViceGame.exe
//! opcoes` writes them as JSON for the launcher; a value the launcher
//! chooses is put in here as the menu puts it (the same files, the same
//! way), so the launcher keeps no copy of the options.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

use super::{ALL, Item, Line, State, set_to, t, tabs, values_of, view};

/// Rows not shown in the launcher (10/12): the old F1 menu's and the old panel's, which nothing reads now. The
/// pill's (perf_overlay, panel_corner, panel_scale, panel_opacity) are the launcher's since the F1 went.
const F1_ONLY: [&str; 4] = ["panel_shown", "panel_small_detail", "panel_color", "mod_menu"];

/// The launcher's name of a row, if it is one of the launcher's.
fn id(s: &State, item: Item) -> Option<String> {
    match item {
        Item::Opt(o) => Some(format!("opt:{}", s.opts[o].def.key)),
        Item::Start(i) => {
            let key = super::super::extra::STARTS[i].key;
            (!F1_ONLY.contains(&key) && key != "graphics_preset").then(|| format!("start:{key}"))
        }
        Item::Console => Some("console".to_owned()),
        Item::KeyboardDriving => Some("keyboard_driving".to_owned()),
        _ => None,
    }
}

/// A row of the launcher's: its tab, section, place in the tab, the row and
/// its name.
struct Place {
    tab: usize,
    section: usize,
    row: usize,
    item: Item,
    id: String,
}

/// The launcher's rows in the menu's order (every tab: `ALL` is set).
fn places(s: &State) -> Vec<Place> {
    let mut out = Vec::new();
    for (tab, t) in tabs(s).iter().enumerate() {
        let mut row = 0;
        for (section, sec) in t.sections.iter().enumerate() {
            for &item in &sec.items {
                if let Some(id) = id(s, item) {
                    out.push(Place { tab, section, row, item, id });
                }
                row += 1;
            }
        }
    }
    out
}

/// The settings file `path` read as the menu reads it, every tab shown.
fn with_state<R>(path: PathBuf, f: impl FnOnce(&mut State) -> R) -> Result<R, String> {
    ALL.store(true, Relaxed);
    super::super::load(path);
    let mut guard = super::super::state();
    let s = guard.as_mut().ok_or_else(|| "o arquivo de opções não foi lido".to_owned())?;
    Ok(f(s))
}

/// The launcher's rows as JSON.
pub fn catalog(path: PathBuf) -> Result<String, String> {
    let file = path.display().to_string();
    with_state(path, |s| {
        let all = tabs(s);
        let places = places(s);
        s.menu.look.row.resize(all.len(), 0);
        let mut out = String::new();
        let _ = write!(out, "{{\"versao\":1,\"arquivo\":{},\"abas\":[", text(&file));
        let mut first_tab = true;
        for (ti, tab) in all.iter().enumerate() {
            let mine: Vec<&Place> = places.iter().filter(|p| p.tab == ti).collect();
            if mine.is_empty() {
                continue;
            }
            if !first_tab {
                out.push(',');
            }
            first_tab = false;
            let _ = write!(out, "{{\"nome\":{},\"secoes\":[", text(t(tab.name)));
            let mut first_section = true;
            for (si, sec) in tab.sections.iter().enumerate() {
                let here: Vec<&&Place> = mine.iter().filter(|p| p.section == si).collect();
                if here.is_empty() {
                    continue;
                }
                if !first_section {
                    out.push(',');
                }
                first_section = false;
                let _ = write!(out, "{{\"nome\":{},\"linhas\":[", text(t(sec.title)));
                for (n, p) in here.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    s.menu.look.tab = ti;
                    s.menu.look.row[ti] = p.row;
                    row_json(&mut out, s, p);
                }
                out.push_str("]}");
            }
            out.push_str("]}");
        }
        out.push_str("]}");
        out
    })
}

/// One row: what the menu shows with the cursor on it.
fn row_json(out: &mut String, s: &mut State, p: &Place) {
    let v = view(s);
    let (label, value, values, dim) = match v.lines.get(v.picked) {
        Some(Line::Row { label, value, values, dim, .. }) => (label.clone(), value.clone(), values.clone(), *dim),
        _ => (v.help_title.clone(), String::new(), Vec::new(), false),
    };
    let now = values_of(s, &p.item);
    let image = match p.item {
        Item::Opt(o) => crate::game_menu::would_cover(s.opts[o].def.key, &s.opts[o].def.target),
        _ => false,
    };
    let fixed = match p.item {
        Item::Opt(o) => s.opts[o].env.as_ref().and(s.opts[o].def.env),
        Item::Start(i) if super::super::extra::fixed(i) => super::super::extra::STARTS[i].first,
        Item::Console if super::super::menu::console_fixed() => Some("--console"),
        _ => None,
    };
    let notes: Vec<&str> = v.notes.iter().flat_map(|n| n.split('\t')).map(str::trim).filter(|n| !n.is_empty()).collect();
    let _ = write!(
        out,
        "{{\"id\":{},\"rotulo\":{},\"valor\":{},\"valores\":[{}],\"atual\":{},\"fixo\":{},\"imagem\":{image},\"apagada\":{dim},\"sobre\":{},\"notas\":[{}]}}",
        text(&p.id),
        text(&label),
        text(&value),
        values.iter().map(|x| text(x)).collect::<Vec<_>>().join(","),
        now.map_or_else(|| "null".to_owned(), |(_, i)| i.to_string()),
        fixed.map_or_else(|| "null".to_owned(), text),
        text(&v.help_text),
        notes.iter().map(|x| text(x)).collect::<Vec<_>>().join(","),
    );
}

/// The row `id` given its value `to` (an index into its `valores`), as the
/// menu gives it; the index it has after.
pub fn choose(path: PathBuf, id: &str, to: usize) -> Result<usize, String> {
    with_state(path, |s| {
        let item = places(s).into_iter().find(|p| p.id == id).map(|p| p.item);
        let Some(item) = item else { return Err(format!("{id}: não é uma opção do launcher")) };
        let Some((n, _)) = values_of(s, &item) else { return Err(format!("{id}: fixada por uma variável de ambiente")) };
        if to >= n {
            return Err(format!("{id}: o valor {to} não existe (são {n})"));
        }
        set_to(s, item, to);
        values_of(s, &item).map(|(_, now)| now).ok_or_else(|| format!("{id}: sem valor depois da troca"))
    })?
}

/// `s` as a JSON string.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::text;

    #[test]
    fn strings() {
        assert_eq!(text("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
        assert_eq!(text("ção"), "\"ção\"");
    }
}
