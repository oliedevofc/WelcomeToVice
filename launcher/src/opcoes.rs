//! The engine's own options, the ones its F1 menu had: since 07/12 the F1 menu is the "Mod Menu" (teleport and the
//! overlay), and the rest is here. The engine lists them (`WelcomeToViceGame.exe opcoes`, a JSON file) and changes one
//! (`--escolher`), writing the same files its menu wrote (`settings.ini`, `menu_style.ini`, `controls.ini`, beside the
//! saves). The launcher only shows them, in Ajustes, and asks the engine for a change.

use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use crate::json::{self, Value};

/// A row's name in the launcher: this, then the engine's id.
pub const PREFIX: &str = "motor:";
/// The option that lets F1 open the Mod Menu in the game.
/// The engine's options of what was taken out (10/12): the old F1 menu and the old panel's look. The pill and
/// the new F1 do not read them. And the console (12/12): always the Series S, which `nativo.ini` fixes; the picture
/// is chosen in the game's own Graphics tab.
const GONE: [&str; 5] =
    ["motor:start:mod_menu", "motor:start:panel_shown", "motor:start:panel_color", "motor:start:panel_small_detail", "motor:console"];

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// `motor:<the engine's id>`.
    pub name: String,
    pub group: String,
    pub label: String,
    /// What it is now, as the engine names it.
    pub value: String,
    pub values: Vec<String>,
    pub at: usize,
    /// What fixes it instead (a variable, the command line), if anything.
    pub fixed: String,
    pub help: String,
    /// One of the game's own Graphics tab (shown there, not in Ajustes).
    pub image: bool,
}

/// What the engine read, and when: its program, the files and the variables it was given.
type Stamp = (PathBuf, Option<SystemTime>, PathBuf, Option<SystemTime>, Option<SystemTime>, BTreeMap<String, String>);

#[derive(Default)]
pub struct Options {
    pub rows: Vec<Row>,
    /// Why there are none.
    pub why: String,
    file: PathBuf,
    stamp: Option<Stamp>,
}

pub fn is_option(name: &str) -> bool {
    name.starts_with(PREFIX)
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// `<saves>\<title>\settings.ini`: the title's folder by the `TitleId` of the copy's `MicrosoftGame.config`.
pub fn settings_file(game: &Path, data: &Path) -> Option<PathBuf> {
    if game.as_os_str().is_empty() || data.as_os_str().is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&std::fs::read(game.join("MicrosoftGame.config")).ok()?).into_owned();
    let id = title_id(&text)?;
    Some(data.join(id).join("settings.ini"))
}

/// The `<TitleId>` of a game's config: eight hexadecimal digits, as the engine names the title's folder.
fn title_id(config: &str) -> Option<String> {
    let start = config.find("<TitleId>")? + "<TitleId>".len();
    let id = config[start..].split('<').next()?.trim();
    (id.len() == 8 && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| id.to_ascii_uppercase())
}

impl Options {
    pub fn row(&self, name: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.name == name)
    }

    /// Reads them again when the engine, its files or what it is given changed; whether anything did.
    pub fn read(&mut self, engine: &Path, game: &Path, data: &Path, all: &BTreeMap<String, String>) -> bool {
        let Some(file) = settings_file(game, data) else {
            let had = !self.rows.is_empty() || self.stamp.is_some();
            *self = Options {
                why: "Diga onde está a sua cópia do jogo, em Pastas, para ver as opções do motor.".into(),
                ..Options::default()
            };
            return had;
        };
        let stamp = (
            engine.to_path_buf(),
            changed_at(engine),
            file.clone(),
            changed_at(&file),
            changed_at(&file.with_file_name("menu_style.ini")),
            all.clone(),
        );
        if self.stamp.as_ref() == Some(&stamp) {
            return false;
        }
        self.stamp = Some(stamp);
        self.file = file;
        let before = std::mem::take(&mut self.rows);
        match self.ask(engine, all, None) {
            Ok(rows) => {
                self.rows = rows;
                self.why.clear();
            }
            Err(why) => self.why = why,
        }
        before != self.rows
    }

    /// Changes one through the engine (`to`: the index of its value), then takes them all again.
    pub fn choose(&mut self, engine: &Path, all: &BTreeMap<String, String>, name: &str, to: usize) -> Result<(), String> {
        let id = name.strip_prefix(PREFIX).ok_or("não é uma opção do motor")?;
        let rows = self.ask(engine, all, Some((id, to)))?;
        self.rows = rows;
        // (Its files changed: the next look reads them again.)
        self.stamp = None;
        Ok(())
    }

    /// Runs the engine's `opcoes`, which writes the list to a file of its own.
    fn ask(&self, engine: &Path, all: &BTreeMap<String, String>, choose: Option<(&str, usize)>) -> Result<Vec<Row>, String> {
        if !engine.is_file() {
            return Err("Falta o motor (a pasta motor do WelcomeToVice).".into());
        }
        let out = std::env::temp_dir().join(format!("wtv-opcoes-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let log = crate::steps::tool_log("opcoes");
        let mut rest = format!("--lang {} opcoes --arquivo \"{}\" --saida \"{}\"", crate::lang::tag(), self.file.display(), out.display());
        if let Some((id, to)) = choose {
            rest += &format!(" --escolher \"{id}\" --valor {to}");
        }
        let mut c = Command::new(crate::steps::rundll32());
        c.raw_arg(crate::steps::tool_line(engine, &log, &rest));
        if let Some(dir) = engine.parent() {
            c.current_dir(dir);
        }
        // (What the game is started with, so that the engine says which of them a variable fixes.)
        for (name, _) in std::env::vars_os() {
            let n = name.to_string_lossy();
            if n.starts_with("VICTORY_") || n.starts_with("LARP_") {
                c.env_remove(&name);
            }
        }
        c.envs(all).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
        let done = c.status().map_err(|e| format!("O motor não abriu: {e}"))?;
        let text = std::fs::read_to_string(&out);
        let said = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_file(&log);
        if !done.success() {
            let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
            return Err(format!("O motor recusou ({}): {last}", done.code().unwrap_or(-1)));
        }
        parse(&text.map_err(|e| format!("O motor não deixou a lista: {e}"))?)
    }
}

/// The engine's list: tabs, their sections and the rows of each; the Mod Menu first.
pub fn parse(text: &str) -> Result<Vec<Row>, String> {
    let doc = json::parse(text).ok_or("A lista do motor não é JSON.")?;
    if doc.get("versao").num() as u32 != 1 {
        return Err("A lista do motor é de outra versão.".into());
    }
    let mut rows = Vec::new();
    for tab in doc.get("abas").list() {
        let tab_name = tab.get("nome").text();
        for section in tab.get("secoes").list() {
            let section_name = section.get("nome").text();
            let group = if section_name.is_empty() || section_name == tab_name {
                tab_name.clone()
            } else {
                format!("{tab_name} · {section_name}")
            };
            for l in section.get("linhas").list() {
                let id = l.get("id").text();
                if id.is_empty() {
                    continue;
                }
                let values: Vec<String> = l.get("valores").list().iter().map(Value::text).collect();
                let mut help = l.get("sobre").text();
                for note in l.get("notas").list() {
                    let note = note.text();
                    // (A note the text already says, but for its stop, once.)
                    let said = note.trim().trim_end_matches(['.', ';', ':']);
                    if !said.is_empty() && !help.contains(said) {
                        if !help.is_empty() {
                            help.push(' ');
                        }
                        help.push_str(&note);
                    }
                }
                rows.push(Row {
                    name: format!("{PREFIX}{id}"),
                    group: group.clone(),
                    label: l.get("rotulo").text(),
                    value: l.get("valor").text(),
                    at: (l.get("atual").num().max(0.0) as usize).min(values.len().saturating_sub(1)),
                    values,
                    fixed: l.get("fixo").text(),
                    help,
                    image: l.get("imagem").yes(),
                });
            }
        }
    }
    rows.retain(|r| !GONE.contains(&r.name.as_str()));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"versao":1,"arquivo":"C:\\x\\settings.ini","abas":[{"nome":"Tela","secoes":[
        {"nome":"Saída","linhas":[{"id":"opt:resolution","rotulo":"Resolução","valor":"2560x1440",
        "valores":["jogo","2560x1440"],"atual":1,"fixo":null,"imagem":false,"apagada":false,"sobre":"Tamanho.",
        "notas":["Na próxima."]}]},
        {"nome":"Mod Menu","linhas":[{"id":"start:mod_menu","rotulo":"Mod Menu (F1)","valor":"desativado",
        "valores":["desativado","ativado"],"atual":0,"fixo":"VICTORY_MOD_MENU","imagem":false,"apagada":false,
        "sobre":"F1.","notas":[]}]}]}]}"#;

    #[test]
    fn the_list_reads_without_the_old_f1() {
        let rows = parse(LIST).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "motor:opt:resolution");
        assert_eq!(rows[0].group, "Tela · Saída");
        assert_eq!((rows[0].at, rows[0].value.as_str()), (1, "2560x1440"));
        assert_eq!(rows[0].help, "Tamanho. Na próxima.");
        assert!(rows[0].fixed.is_empty());
    }

    #[test]
    fn the_title_folder_comes_from_the_config() {
        assert_eq!(title_id("<Game><TitleId>7952987a</TitleId></Game>").as_deref(), Some("7952987A"));
        assert_eq!(title_id("<TitleId>xyz</TitleId>"), None);
        assert_eq!(title_id("<Game/>"), None);
    }
}

/// The engine's tools through `rundll32`, against a built `d3d12_xs.dll` (`WTV_TESTE_DLL`; without it, nothing).
#[cfg(test)]
mod with_the_dll {
    use super::*;

    #[test]
    fn the_list_and_the_shader_heap_come_from_the_dll() {
        let Some(dll) = std::env::var_os("WTV_TESTE_DLL").map(PathBuf::from) else { return };
        let dir = std::env::temp_dir().join(format!("wtv-dll-teste-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let o = Options { rows: Vec::new(), why: String::new(), file: dir.join("settings.ini"), stamp: None };
        let rows = o.ask(&dll, &BTreeMap::new(), None).expect("a lista");
        assert!(rows.iter().any(|r| r.name == "motor:start:panel_corner"), "{} linhas", rows.len());
        assert!(!rows.iter().any(|r| GONE.contains(&r.name.as_str())));
        let mut o = o;
        o.choose(&dll, &BTreeMap::new(), "motor:start:panel_corner", 1).expect("a escolha");
        assert!(o.rows.iter().any(|r| r.name == "motor:start:panel_corner" && r.at == 1));
        assert!(crate::steps::heap_of(&dll).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
