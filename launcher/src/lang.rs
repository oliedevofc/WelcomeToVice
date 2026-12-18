//! The launcher's language (10/12): English by default, Brazilian Portuguese when Windows' own language is
//! Portuguese, as the game's (`larp_core::i18n`). `WTV_IDIOMA` (`pt` or `en`) sets it for a test.
//!
//! The launcher's texts are written in Portuguese in its code; in English each is looked up as it is drawn
//! ([`tr`]) in a table made from them (`lang_tabela.rs`, Portuguese and English): the whole text, or a text
//! made by a `format!` with its parts (what fills `{}`) looked up in turn. A text not in the table shows as
//! it is.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

include!("lang_tabela.rs");

/// Words the table does not have (single words in the code, short texts), by hand.
const EXTRA: &[(&str, &str)] = &[
    ("conquista", "achievement"),
    ("conquistas", "achievements"),
    ("conectado", "connected"),
    ("conectados", "connected"),
    ("escolhida", "chosen"),
    ("falta escolher", "to choose"),
    ("fechado", "closed"),
    ("partida", "session"),
    ("ligado", "on"),
    ("desligado", "off"),
    ("ligada", "on"),
    ("desligada", "off"),
    ("desativado", "off"),
    ("desbloqueada", "unlocked"),
    ("desbloqueadas", "unlocked"),
    ("Conectados", "Connected"),
    ("Imagem", "Image"),
    ("Conquistas", "Achievements"),
    ("partidas", "sessions"),
    ("{} de {}", "{} of {}"),
    ("{} de {} MB", "{} of {} MB"),
    ("Instalar", "Install"),
    ("Remover", "Remove"),
    ("Atualizar", "Update"),
    ("Bloqueado", "Blocked"),
    ("O antivírus do Windows apontou um arquivo deste mod como ameaça e o apagou: não se instala.", "Windows' antivirus flagged a file of this mod as a threat and deleted it: it does not install."),
    ("O antivírus do Windows apagou {} do mod {}: ele julgou o arquivo uma ameaça. Nada foi instalado, e o launcher não vai instalar este mod de novo. Não restaure o arquivo da quarentena.", "Windows' antivirus deleted {} of the mod {}: it judged the file a threat. Nothing was installed, and the launcher will not install this mod again. Do not restore the file from quarantine."),
    ("instalado", "installed"),
    ("instalados", "installed"),
    ("Procurar de novo", "Look again"),
    ("Procurando…", "Looking…"),
    ("MODS DO PORTWATCH", "PORTWATCH MODS"),
    ("Catálogo: portwatch-vi.xyz/mods", "Catalogue: portwatch-vi.xyz/mods"),
    ("Os mods que funcionam no VODKA e trazem uma DLL pronta. Ficam em motor\\mods e carregam quando o jogo abre. São códigos de terceiros: o launcher confere que o arquivo é o do autor, mas não o que ele faz. Instale por sua conta.", "The mods that work on VODKA and come with a ready DLL. They go in motor\\mods and load when the game opens. They are third-party code: the launcher checks the file is the author's, not what it does. Install at your own risk."),
    ("Buscando o catálogo do PortWatch…", "Getting PortWatch's catalogue…"),
    ("Abrindo o catálogo…", "Opening the catalogue…"),
    ("Nenhum mod do catálogo se instala com um clique agora.", "No mod of the catalogue installs with one click now."),
    ("Olhando as releases dos mods no GitHub: {} de {}…", "Looking at the mods' releases on GitHub: {} of {}…"),
    ("Não deu para buscar os mods: {}.", "Could not get the mods: {}."),
    ("{} · {} (instalada: {})", "{} · {} (installed: {})"),
];

/// Whether the launcher speaks Portuguese.
pub fn pt() -> bool {
    static PT: OnceLock<bool> = OnceLock::new();
    *PT.get_or_init(|| match std::env::var("WTV_IDIOMA").unwrap_or_default().to_ascii_lowercase().as_str() {
        v if v.starts_with("pt") => true,
        v if v.starts_with("en") => false,
        _ => system_languages().first().is_some_and(|l| l.to_ascii_lowercase().starts_with("pt")),
    })
}

/// The language as the engine's tools take it (`--lang`).
pub fn tag() -> &'static str {
    if pt() { "pt-BR" } else { "en" }
}

fn system_languages() -> Vec<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(flags: u32, count: *mut u32, names: *mut u16, size: *mut u32) -> i32;
    }
    const MUI_LANGUAGE_NAME: u32 = 8;
    let (mut count, mut size) = (0, 0);
    // SAFETY: the first call asks the size, the second fills a buffer of that size.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut size) } == 0 {
        return Vec::new();
    }
    let mut names = vec![0u16; size as usize];
    // SAFETY: as above.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names.as_mut_ptr(), &mut size) } == 0 {
        return Vec::new();
    }
    names.split(|&u| u == 0).take_while(|t| !t.is_empty()).map(String::from_utf16_lossy).collect()
}

/// A text of the table with holes: its pieces between them, in Portuguese and in English.
struct Template {
    pt: Vec<String>,
    en: Vec<String>,
}

struct Table {
    whole: HashMap<&'static str, &'static str>,
    /// The same in capitals (the small captions are written so).
    capitals: HashMap<String, String>,
    templates: Vec<Template>,
}

/// The pieces of a `format!` text between its holes (`{}`, `{0}`, `{name}`, `{:.1}`; `{{` is a brace).
fn pieces(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.last_mut().unwrap().push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.last_mut().unwrap().push('}');
            }
            '{' => {
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                }
                out.push(String::new());
            }
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut whole = HashMap::new();
        let mut templates = Vec::new();
        for (n, &(pt, en)) in TABELA.iter().chain(EXTRA).enumerate() {
            if en.is_empty() {
                continue;
            }
            let by_hand = n >= TABELA.len();
            let (p, e) = (pieces(pt), pieces(en));
            if p.len() == 1 {
                whole.insert(pt, en);
            } else if p.len() == e.len() && (by_hand || p.iter().map(|s| s.chars().filter(|c| c.is_alphabetic()).count()).sum::<usize>() >= 3) {
                templates.push(Template { pt: p, en: e });
            }
        }
        // (The most written first: the most precise.)
        templates.sort_by_key(|t| std::cmp::Reverse(t.pt.iter().map(String::len).sum::<usize>()));
        let capitals = whole.iter().map(|(p, e)| (p.to_uppercase(), e.to_uppercase())).collect();
        Table { whole, capitals, templates }
    })
}

/// What fills the holes of `t` in `text`, if `text` was made from it.
fn fill<'a>(t: &Template, text: &'a str) -> Option<Vec<&'a str>> {
    let last = t.pt.len() - 1;
    let mut rest = text.strip_prefix(t.pt[0].as_str())?;
    let mut holes = Vec::with_capacity(last);
    for (i, piece) in t.pt.iter().enumerate().skip(1) {
        if i == last {
            let hole = rest.strip_suffix(piece.as_str())?;
            holes.push(hole);
        } else {
            let at = if piece.is_empty() { 0 } else { rest.find(piece.as_str())? };
            holes.push(&rest[..at]);
            rest = &rest[at + piece.len()..];
        }
    }
    Some(holes)
}

fn translated(text: &str, depth: u8) -> Option<String> {
    let t = table();
    if let Some(en) = t.whole.get(text) {
        return Some((*en).to_owned());
    }
    if text.chars().any(char::is_lowercase) {
    } else if let Some(en) = t.capitals.get(text) {
        return Some(en.clone());
    }
    if depth > 3 || !text.chars().any(char::is_alphabetic) {
        return None;
    }
    for tpl in &t.templates {
        if let Some(holes) = fill(tpl, text) {
            let mut out = tpl.en[0].clone();
            for (i, hole) in holes.iter().enumerate() {
                out.push_str(&translated(hole, depth + 1).unwrap_or_else(|| (*hole).to_owned()));
                out.push_str(&tpl.en[i + 1]);
            }
            return Some(out);
        }
    }
    // Texts put together with " · " (a line of facts): each part on its own.
    for joint in ["  ·  ", " · "] {
        if text.contains(joint) {
            let parts: Vec<String> = text.split(joint).map(|p| translated(p, depth + 1).unwrap_or_else(|| p.to_owned())).collect();
            let out = parts.join(joint);
            return (out != text).then_some(out);
        }
    }
    None
}

/// `text` in the launcher's language.
pub fn tr(text: &str) -> Cow<'_, str> {
    if pt() || text.is_empty() {
        return Cow::Borrowed(text);
    }
    static SEEN: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashMap::new()));
    let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() > 20_000 {
        seen.clear();
    }
    let found = seen.entry(text.to_owned()).or_insert_with(|| translated(text, 0)).clone();
    found.map_or(Cow::Borrowed(text), Cow::Owned)
}

/// A figure with `decimals` after the point: a comma in Portuguese.
pub fn figure(v: f64, decimals: usize) -> String {
    let f = format!("{v:.decimals$}");
    if pt() { f.replace('.', ",") } else { f }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_are_found_and_filled() {
        let t = Template { pt: pieces("{} de {}"), en: pieces("{} of {}") };
        assert_eq!(fill(&t, "3 de 5"), Some(vec!["3", "5"]));
        assert_eq!(fill(&t, "3 of 5"), None);
        let t = Template { pt: pieces("Driver {} → {}"), en: pieces("Driver {} → {}") };
        assert_eq!(fill(&t, "Driver 566.14 → 571.02"), Some(vec!["566.14", "571.02"]));
        assert_eq!(pieces("{n} {{x}} {:.1}"), vec!["", " {x} ", ""]);
    }
}
