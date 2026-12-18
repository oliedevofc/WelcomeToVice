//! WelcomeToVice's launcher: one window that translates the shaders, makes the pipelines, changes the settings and
//! plays, with the engine (VIctory, with the project's changes) that comes ready in each version. Nothing is compiled
//! on the player's PC. It downloads nothing of the title: the player points at their own copy. What it can install
//! (a version, NVIDIA's SDK) comes from whoever makes it, checked by its SHA-256, once the player said yes.
//!
//! `--raiz <folder>` names the project's folder; else it is the one the program lies in. Out of any project it is
//! the installer, as Windows' own wizard: it fetches the newest version (never anything of the title) and puts itself
//! beside it; the whole window opens only then. `--desinstalar` takes away what it installed; `--instalado` and
//! `--atualizado <de>` are what it tells the launcher it opens after installing or updating.
#![windows_subsystem = "windows"]

mod diario;
mod gfx;
mod gtavi;
mod json;
mod lang;
mod mods;
mod opcoes;
mod pad;
mod pc;
mod settings;
mod steam;
mod steps;
mod ui;
mod update;
mod wizard;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::{EM_SETSEL, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use settings::Setting;
use pad::{Cmd, Dir};
use steps::{Ctx, Done, Kind, Shared, Step, WM_NEWS, Worker, lock};

/// Posted when the edit field lost the focus.
const WM_EDITED: u32 = WM_APP + 2;
static DONE: Mutex<Option<Done>> = Mutex::new(None);

/// The timers: what is looked at again each second, what moves on the screen, the controller.
const TICK: usize = 1;
pub const ANIM: usize = 2;
const PAD: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Root,
    Game,
    Cache,
    Data,
    Streamline,
    Base,
    Changes,
    /// Where a new installation goes.
    Install,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Page(usize),
    Run(Step),
    Stop,
    /// A setting: its next choice, or its value typed.
    Use(String),
    Turn(String, i32),
    Reset(String),
    Pick(Place),
    Clear(Place),
    Exe,
    Add,
    ResetAll,
    Logs,
    /// A page, or a program of Windows.
    Open(&'static str),
    /// A page found on the internet (only `https://`).
    Web(String),
    /// Ask the internet again what is new.
    Look,
    /// Whether the pipelines are made as soon as the title closes.
    AutoWarm,
    /// Something that only shows how it stands (choosing it does nothing).
    Info(String),
    /// An achievement (choosing it gives it a name).
    Trophy(String),
    /// Which achievements show: all, unlocked, under way.
    Filter(u8),
    /// B: the menu closes, or back to the main page.
    Back,
    /// ≡: the menu.
    Menu,
    /// The launcher full screen, or in a window.
    Window,
    Minimize,
    Quit,
    /// A file or folder, as if double-clicked.
    Show(PathBuf),
    /// A mod of the Mods tab (its place in the catalogue): installed, updated or removed.
    Mod(u16),
    /// PortWatch's catalogue asked again.
    ModsLook,
}

/// What the launcher remembers (`launcher.ini`).
#[derive(Clone, Default)]
pub struct Kept {
    root: String,
    exe: String,
    console: String,
    streamline: String,
    base: String,
    changes: String,
    warmed: String,
    install_to: String,
    /// "0": the pipelines of a game are not made when it closes.
    auto_warm: String,
    /// "1": the launcher in a window (else full screen, as a console's).
    window: String,
}

impl Kept {
    fn read(file: &Path) -> Kept {
        // Always the Series S profile (06/12: the S/X choice left the launcher; every measurement is on it).
        let mut k = Kept { console: "series-s".into(), auto_warm: "1".into(), ..Kept::default() };
        for line in settings::read(file).lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            let value = value.trim().to_owned();
            match name.trim() {
                "root" => k.root = value,
                "exe" => k.exe = value,
                "streamline" => k.streamline = value,
                "base" => k.base = value,
                "changes" => k.changes = value,
                "warmed" => k.warmed = value,
                "install_to" => k.install_to = value,
                "auto_pipelines" if value == "0" => k.auto_warm = value,
                "janela" if value == "1" => k.window = value,
                _ => {}
            }
        }
        k
    }
    fn write(&self, file: &Path) {
        let mut text = String::new();
        for (n, v) in [
            ("root", &self.root),
            ("exe", &self.exe),
            ("console", &self.console),
            ("streamline", &self.streamline),
            ("base", &self.base),
            ("changes", &self.changes),
            ("warmed", &self.warmed),
            ("install_to", &self.install_to),
            ("auto_pipelines", &self.auto_warm),
            ("janela", &self.window),
        ] {
            text += &format!("{n}={v}\r\n");
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, text);
    }
}

pub enum Editing {
    Setting(String),
    Add,
    /// An achievement's name.
    Name(String),
}

pub struct App {
    pub hwnd: HWND,
    pub scale: f32,
    pub state_dir: PathBuf,
    pub root: PathBuf,
    pub kept: Kept,
    pub card: pc::Card,
    pub base: Vec<Setting>,
    /// The names in the project's own settings (`scripts\ajustes.cmd`, which comes with the engine): what Ajustes
    /// shows of a file of the player's own (a `config.cmd`) and of the changes, with any `LARP_*`.
    pub project: Vec<String>,
    pub over: BTreeMap<String, String>,
    pub ctx: Ctx,
    pub ready: Ready,
    pub page: usize,
    pub scroll: [f32; ui::PAGES],
    pub hits: Vec<ui::Hit>,
    pub focus: Option<Act>,
    pub hover: Option<Act>,
    pub edit: Option<(HWND, Editing)>,
    pub shared: Arc<Shared>,
    pub fonts: ui::Fonts,
    /// The project's version here (empty: it does not say), whether it is a clone of git, what was updated.
    pub version: String,
    pub git: bool,
    pub history: Vec<String>,
    /// The DLSS library's version, where Streamline is.
    pub dlss: String,
    /// The screen's modes, as Windows lists them.
    pub modes: pc::Modes,
    /// Whether RivaTuner runs (closing it with the title open brings the title down).
    pub rtss: bool,
    /// What only the window keeps: the copy's look, the achievements, the menu, the animations.
    pub view: ui::View,
    pub pads: pad::Pads,
    /// The engine's own options (what its F1 menu had), shown in Ajustes.
    pub options: opcoes::Options,
}

/// What is prepared, looked at now and then.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Ready {
    pub project: bool,
    /// Whether the settings file has any.
    pub settings: bool,
    pub configured: bool,
    /// Whether the engine is there.
    pub built: bool,
    pub known: bool,
    pub warm: bool,
    /// Whether the engine has its replacement shaders (larp's, taken from larp's release on this PC).
    pub larp: bool,
    /// Whether Steam is here, and whether the launcher is in its library ([`steam::state`]).
    pub steam: Option<bool>,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

impl App {
    fn toml(&self, name: &str) -> String {
        let text = settings::read(&self.root.join("victory.toml"));
        for line in text.lines() {
            let Some((n, v)) = line.split_once('=') else { continue };
            if n.trim() != name {
                continue;
            }
            let v = v.trim();
            if let Some(v) = v.strip_prefix('\'').and_then(|v| v.split('\'').next()) {
                return v.to_owned();
            }
            if let Some(v) = v.strip_prefix('"').and_then(|v| v.split('"').next()) {
                return v.replace("\\\\", "\\");
            }
        }
        String::new()
    }

    pub fn base_file(&self) -> PathBuf {
        if self.kept.base.is_empty() { self.root.join(r"scripts\ajustes.cmd") } else { PathBuf::from(&self.kept.base) }
    }
    pub fn changes_file(&self) -> PathBuf {
        if self.kept.changes.is_empty() { self.state_dir.join("mudancas.cmd") } else { PathBuf::from(&self.kept.changes) }
    }
    pub fn place(&self, place: Place) -> PathBuf {
        match place {
            Place::Root => self.root.clone(),
            Place::Game => self.ctx.game.clone(),
            Place::Cache => self.ctx.cache.clone(),
            Place::Data => self.ctx.data.clone(),
            Place::Streamline => PathBuf::from(&self.kept.streamline),
            Place::Base => self.base_file(),
            Place::Changes => self.changes_file(),
            Place::Install => self.install_to(),
        }
    }
    pub fn install_to(&self) -> PathBuf {
        PathBuf::from(if self.kept.install_to.is_empty() { update::DEFAULT_DIR } else { &self.kept.install_to })
    }
    /// Whether the launcher is full screen (else a window).
    pub fn full(&self) -> bool {
        self.kept.window != "1"
    }

    /// Reads everything again: the files may have been changed by the title's own menu or by hand.
    pub fn refresh(&mut self) {
        let before = (self.ready, self.over.clone(), self.base.len(), self.ctx.sdk.clone());
        self.base = settings::parse(&settings::read(&self.base_file()));
        let project = self.root.join(r"scripts\ajustes.cmd");
        self.project = if project == self.base_file() {
            self.base.iter().map(|s| s.name.clone()).collect()
        } else {
            settings::parse(&settings::read(&project)).into_iter().map(|s| s.name).collect()
        };
        self.over = settings::changes(&settings::read(&self.changes_file()));
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("victory");
        let or = |v: String, d: PathBuf| if v.is_empty() { d } else { PathBuf::from(v) };
        let game = or(self.toml("game_dir"), PathBuf::new());
        let mut exe = PathBuf::from(&self.kept.exe);
        if !game.as_os_str().is_empty() && !(exe.is_file() && steps::inside(&exe, &game)) {
            let all = steps::find_exes(&game);
            exe = if all.len() == 1 { all[0].clone() } else { PathBuf::new() };
        }
        let sdk = Some(PathBuf::from(&self.kept.streamline)).filter(|p| p.join("sl.interposer.dll").is_file());
        self.ctx = Ctx {
            root: self.root.clone(),
            state_dir: self.state_dir.clone(),
            card: self.card.clone(),
            game,
            cache: or(self.toml("cache_dir"), local.join("cache")),
            data: or(self.toml("data_dir"), local.join("data")),
            exe,
            console: settings::console_of(&self.value(settings::PRESET).0).to_owned(),
            changes: self.changes_file(),
            base_file: self.base_file(),
            own_base: !self.kept.base.is_empty(),
            base: self.base.clone(),
            over: self.over.clone(),
            sdk,
            all: BTreeMap::new(),
            warmed: self.kept.warmed.clone(),
            install_to: self.install_to(),
            auto_warm: self.kept.auto_warm != "0",
        };
        if before.3 != self.ctx.sdk {
            self.dlss = self.ctx.sdk.as_ref().and_then(|d| pc::file_version(&d.join("nvngx_dlss.dll"))).unwrap_or_default();
        }
        self.version = update::installed(&self.root).map(|i| i.tag).unwrap_or_default();
        self.git = self.root.join(".git").exists();
        self.history = update::history(&self.state_dir);
        self.rtss = !pc::running(&["RTSS.exe"]).is_empty();
        self.ctx.settle();
        self.ready = Ready {
            project: self.root.join(".victory-root").is_file(),
            settings: self.ctx.settings_missing().is_none(),
            configured: self.ctx.configured(),
            built: self.ctx.engine_ready(),
            known: self.ctx.known(),
            warm: self.ctx.warm_ready(),
            larp: self.ctx.shaders_there(),
            steam: steam::state(&self.root.join("WelcomeToVice.exe")),
        };
        let title = self.view.look.title.clone();
        self.view.look.read(&self.ctx.game);
        let trophies = self.view.trophies.read(&self.ctx.data);
        let all = self.ctx.play_env();
        let options = self.options.read(&self.ctx.engine(), &self.ctx.game, &self.ctx.data, &all);
        if trophies || options || title != self.view.look.title || before != (self.ready, self.over.clone(), self.base.len(), self.ctx.sdk.clone()) {
            self.redraw();
        }
    }
    fn keep(&self) {
        self.kept.write(&self.state_dir.join("launcher.ini"));
    }
    pub fn redraw(&self) {
        // SAFETY: the window is this thread's.
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    /// The value a setting has now, and whether the player changed it.
    pub fn value(&self, name: &str) -> (String, bool) {
        // (The engine's options: what it says, changed when not its first value.)
        if opcoes::is_option(name) {
            return self.options.row(name).map(|r| (r.value.clone(), r.at != 0)).unwrap_or_default();
        }
        // (The page Imagem's rows that are not keys: what the keys and the engine's folder say.)
        match name {
            settings::UPSCALE => {
                let now = settings::upscale_of(&self.value("VICTORY_UPSCALER").0, &self.value("VICTORY_FFX_SCALE").0);
                return (now.to_owned(), false);
            }
            settings::MFG => return ((if self.mfg_on() { "1" } else { "0" }).to_owned(), false),
            _ => {}
        }
        let base = self.base.iter().find(|s| s.name == name).map(|s| s.value.clone());
        match self.over.get(name) {
            Some(v) => (v.clone(), base.as_ref() != Some(v)),
            None => (base.unwrap_or_default(), false),
        }
    }
    fn put(&mut self, name: &str, value: &str) {
        // (The engine's options are not variables: they change through the engine only.)
        if opcoes::is_option(name) {
            return;
        }
        let base = self.base.iter().find(|s| s.name == name).map(|s| s.value.clone());
        // (Nothing set and none in the file are the same: no line.)
        let same = base.as_deref() == Some(value) || (base.is_none() && value.is_empty());
        self.write_change(name, if same { None } else { Some(value) });
    }
    /// The values a setting goes through: the file's, or for the screen's, what this screen has ("" is the default).
    pub fn choices(&self, name: &str) -> Vec<String> {
        if opcoes::is_option(name) {
            return self.options.row(name).map(|r| r.values.clone()).unwrap_or_default();
        }
        let default = std::iter::once(String::new());
        match name {
            "VICTORY_WINDOW_MODE" => default.chain(settings::WINDOW_MODES.iter().map(|m| m.0.to_owned())).collect(),
            "VICTORY_RESOLUTION" => default.chain(self.modes.all.iter().map(|m| format!("{}x{}", m.0, m.1))).collect(),
            settings::PRESET => settings::PRESETS.iter().map(|p| p.value.to_owned()).collect(),
            settings::GRAPHICS_TAB | settings::FRAMEGEN | settings::MFG => vec!["0".to_owned(), "1".to_owned()],
            settings::UPSCALE => settings::UPSCALES.iter().map(|u| u.0.to_owned()).collect(),
            settings::DLSS_MODEL => settings::DLSS_MODELS.iter().map(|m| (*m).to_owned()).collect(),
            settings::FRAMEGEN_X => settings::FRAMEGEN_XS.iter().map(|x| x.0.to_owned()).collect(),
            "VICTORY_REFRESH" => {
                default.chain(self.modes.rates(&self.value("VICTORY_RESOLUTION").0).iter().map(u32::to_string)).collect()
            }
            _ => self.base.iter().find(|s| s.name == name).map(|s| s.choices.clone()).unwrap_or_default(),
        }
    }
    fn write_change(&mut self, name: &str, value: Option<&str>) {
        let file = self.changes_file();
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = settings::changed(&settings::read(&file), name, value);
        if let Err(e) = std::fs::write(&file, text) {
            self.shared.say(Kind::Bad, format!("Não consegui gravar {}: {e}", file.display()));
        }
        self.refresh();
        self.redraw();
    }
    /// One of the engine's options to its value `to` (else the next by `by`), through the engine.
    fn turn_option(&mut self, name: &str, to: Option<usize>, by: i32) {
        let Some(row) = self.options.row(name).cloned() else { return };
        if !row.fixed.is_empty() {
            self.shared.say(Kind::Warn, format!("{}: quem decide é {} (tire de lá para mudar aqui).", row.label, row.fixed));
            return;
        }
        let n = row.values.len();
        if n < 2 {
            return;
        }
        let next = to.unwrap_or_else(|| (row.at as i32 + by).rem_euclid(n as i32) as usize).min(n - 1);
        if next == row.at {
            return;
        }
        let engine = self.ctx.engine();
        match self.options.choose(&engine, &self.ctx.play_env(), name, next) {
            Ok(()) => {
                let now = self.options.row(name).map(|r| r.value.clone()).unwrap_or_default();
                self.shared.say(Kind::Dim, format!("{}: {now}. Vale na próxima vez que abrir o jogo.", row.label));
            }
            Err(why) => self.shared.say(Kind::Bad, format!("{}: não mudou. {why}", row.label)),
        }
        self.redraw();
    }
    fn turn(&mut self, name: &str, by: i32) {
        if opcoes::is_option(name) {
            return self.turn_option(name, None, by);
        }
        let choices = self.choices(name);
        if choices.is_empty() {
            return;
        }
        let now = self.value(name).0;
        let at = choices.iter().position(|c| *c == now).unwrap_or(0) as i32;
        let next = choices[(at + by).rem_euclid(choices.len() as i32) as usize].clone();
        match name {
            settings::UPSCALE => return self.use_upscale(&next),
            settings::MFG => return self.set_mfg(next == "1"),
            _ => {}
        }
        self.put(name, &next);
        if name == settings::PRESET {
            self.use_preset(&next);
        }
        // (A rate the new size does not have goes back to the screen's own.)
        let hz = self.value("VICTORY_REFRESH").0;
        if name == "VICTORY_RESOLUTION" && !hz.is_empty() && !self.choices("VICTORY_REFRESH").contains(&hz) {
            self.write_change("VICTORY_REFRESH", None);
        }
    }
    /// A level of the preset: its settings written over the player's (the F1 menu can change each one later).
    fn use_preset(&mut self, value: &str) {
        let p = settings::preset(value);
        for (name, v) in p.sets {
            self.put(name, v);
        }
        self.use_upscale(p.upscale);
    }
    /// An upscaler's quality: DLSS on NVIDIA's cards, FSR on the others.
    fn use_upscale(&mut self, value: &str) {
        for (name, v) in settings::upscale_sets(value, self.card.nvidia) {
            self.put(name, v);
        }
    }
    /// The engine's folder, where the MFG Unlocker goes.
    fn mfg_at(&self) -> PathBuf {
        self.root.join("motor").join(settings::MFG_AS)
    }
    fn mfg_on(&self) -> bool {
        self.mfg_at().is_file()
    }
    /// The MFG Unlocker put beside the engine's executable, or taken away.
    fn set_mfg(&mut self, on: bool) {
        let to = self.mfg_at();
        let done = if on {
            let from = self.state_dir.join("mods").join(settings::MFG_FILE);
            if !from.is_file() {
                if let Some(dir) = from.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                self.shared.say(
                    Kind::Warn,
                    format!(
                        "Para ligar o MFG Unlocker, baixe-o antes na página Para jogar (ou ponha o {} em {}).",
                        settings::MFG_FILE,
                        from.parent().unwrap_or(&from).display()
                    ),
                );
                return self.redraw();
            }
            std::fs::copy(&from, &to).map(|_| "ligado")
        } else if !to.is_file() {
            return self.redraw();
        } else {
            std::fs::remove_file(&to).map(|()| "desligado")
        };
        match done {
            Ok(word) => self.shared.say(Kind::Good, format!("MFG Unlocker {word}: vale na próxima vez que abrir o jogo.")),
            Err(e) => self.shared.say(Kind::Bad, format!("Não consegui mudar o MFG Unlocker em {} (o jogo está aberto?): {e}", to.display())),
        }
        self.refresh();
        self.redraw();
    }
    /// Back to the default; the preset's settings with it.
    fn reset(&mut self, name: &str) {
        if opcoes::is_option(name) {
            return self.turn_option(name, Some(0), 0);
        }
        match name {
            settings::UPSCALE => return self.use_upscale("qualidade"),
            settings::MFG => return self.set_mfg(false),
            _ => {}
        }
        self.write_change(name, None);
        if name == settings::PRESET {
            let now = self.value(name).0;
            self.use_preset(&now);
        }
    }
    fn write_toml(&self, game: &Path, cache: &Path, data: &Path) -> std::io::Result<()> {
        let file = self.root.join("victory.toml");
        if file.is_file() {
            std::fs::create_dir_all(&self.state_dir)?;
            std::fs::copy(&file, self.state_dir.join("victory.toml.antes"))?;
        }
        // (Titles for tests named by hand stay.)
        let titles = settings::read(&file)
            .lines()
            .find(|l| l.trim().starts_with("test_titles") && l.contains(']'))
            .unwrap_or("test_titles = []")
            .to_owned();
        let mut text = "# Written by the launcher (victory.example.toml says what each one is).\r\n[paths]\r\n".to_owned();
        for (n, p) in [("game_dir", game), ("cache_dir", cache), ("data_dir", data)] {
            if !p.as_os_str().is_empty() {
                text += &format!("{n} = '{}'\r\n", p.display());
            }
        }
        std::fs::write(file, text + &titles + "\r\n")
    }
}

fn tell(text: &str) {
    if pc::testing() {
        app(|a| a.shared.say(Kind::Warn, text.replace('\n', " ")));
        return;
    }
    let owner = app(|a| a.hwnd).unwrap_or_default();
    // SAFETY: both texts end in zero.
    unsafe { MessageBoxW(owner, pc::wide(&lang::tr(text)).as_ptr(), pc::wide("WelcomeToVice").as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

fn ask(text: &str) -> bool {
    app(|a| a.shared.clone()).is_some_and(|s| s.ask(text))
}

/// The folder picker.
fn pick_folder(title: &str) -> Option<PathBuf> {
    pick_folder_in(app(|a| a.hwnd).unwrap_or_default(), title)
}

/// The folder picker over a window of one's own (the wizard's).
pub fn pick_folder_in(owner: HWND, title: &str) -> Option<PathBuf> {
    let title = pc::wide(&lang::tr(title));
    let mut name = [0u16; MAX_PATH as usize];
    // SAFETY: the buffers live through both calls; the list that comes back is freed.
    unsafe {
        let mut info: BROWSEINFOW = std::mem::zeroed();
        info.hwndOwner = owner;
        info.lpszTitle = title.as_ptr();
        info.pszDisplayName = name.as_mut_ptr();
        info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
        let list = SHBrowseForFolderW(&info);
        if list.is_null() {
            return None;
        }
        let got = SHGetPathFromIDListW(list, name.as_mut_ptr());
        CoTaskMemFree(list.cast());
        let end = name.iter().position(|c| *c == 0).unwrap_or(0);
        (got != 0 && end > 0).then(|| PathBuf::from(String::from_utf16_lossy(&name[..end])))
    }
}

/// The file picker; `new` takes a name that is not there yet.
fn pick_file(title: &str, filter: &str, dir: &Path, new: bool) -> Option<PathBuf> {
    let owner = app(|a| a.hwnd).unwrap_or_default();
    let (title, filter, dir) = (pc::wide(title), pc::wide(filter), pc::wide_path(dir));
    let mut name = [0u16; 1024];
    // SAFETY: the buffers live through the call.
    unsafe {
        let mut info: OPENFILENAMEW = std::mem::zeroed();
        info.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        info.hwndOwner = owner;
        info.lpstrTitle = title.as_ptr();
        info.lpstrFilter = filter.as_ptr();
        info.lpstrInitialDir = dir.as_ptr();
        info.lpstrFile = name.as_mut_ptr();
        info.nMaxFile = name.len() as u32;
        info.Flags = OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if new { OFN_PATHMUSTEXIST } else { OFN_FILEMUSTEXIST };
        if GetOpenFileNameW(&mut info) == 0 {
            return None;
        }
    }
    let end = name.iter().position(|c| *c == 0).unwrap_or(0);
    Some(PathBuf::from(String::from_utf16_lossy(&name[..end])))
}

const SETS: &str = "Arquivo de ajustes (*.cmd)\0*.cmd\0Todos\0*.*\0";

/// Where to install: a folder chosen gets one of its own inside, unless it is empty or already so called.
fn pick_install() {
    let Some(got) = pick_folder("Onde instalar o WelcomeToVice (1 GB livre basta)") else { return };
    let empty = std::fs::read_dir(&got).is_ok_and(|mut d| d.next().is_none());
    let named = got.file_name().is_some_and(|n| n.eq_ignore_ascii_case("WelcomeToVice"));
    let to = if empty || named { got } else { got.join("WelcomeToVice") };
    if let Some(why) = update::cannot_install(&to) {
        return tell(&why);
    }
    app(|a| {
        a.kept.install_to = to.display().to_string();
        a.keep();
        a.refresh();
        a.redraw();
    });
}

fn pick(place: Place) {
    if place == Place::Install {
        return pick_install();
    }
    let Some((root, now)) = app(|a| (a.root.clone(), a.place(place))) else { return };
    let dir = now.parent().map(Path::to_path_buf).unwrap_or_default();
    let got = match place {
        Place::Base => pick_file("Arquivo de ajustes", SETS, &dir, false),
        Place::Changes => pick_file("Arquivo das suas mudanças (o do menu F1)", SETS, &dir, true),
        Place::Root => pick_folder("Pasta do WelcomeToVice (a que tem o arquivo .victory-root)"),
        Place::Game => pick_folder("Pasta da SUA cópia do jogo"),
        Place::Cache => pick_folder("Pasta do cache (disco rápido, 30 GB ou mais)"),
        Place::Data => pick_folder("Pasta dos saves"),
        Place::Streamline => pick_folder("Pasta bin\\x64 do SDK do NVIDIA Streamline"),
        Place::Install => None,
    };
    let Some(got) = got else { return };
    match place {
        Place::Root if !got.join(".victory-root").is_file() => return tell("Essa não é a pasta do WelcomeToVice (falta o arquivo .victory-root)."),
        Place::Streamline if !got.join("sl.interposer.dll").is_file() => {
            return tell("Essa pasta não tem o sl.interposer.dll. É a pasta bin\\x64 do SDK.");
        }
        Place::Game | Place::Cache | Place::Data if steps::inside(&got, &root) => {
            return tell("Essa pasta tem de ficar FORA da pasta do projeto.");
        }
        Place::Game | Place::Cache | Place::Data if got.to_string_lossy().contains('\'') => {
            return tell("Uma pasta com apóstrofo no nome não serve. Escolha outra.");
        }
        Place::Game if steps::find_exes(&got).is_empty() => return tell("Não há nenhum executável nessa pasta."),
        _ => {}
    }
    let failed = app(|a| {
        let text = got.display().to_string();
        let mut written = Ok(());
        match place {
            Place::Root => {
                a.kept.root = text;
                a.root.clone_from(&got);
            }
            Place::Streamline => a.kept.streamline = text,
            Place::Base => a.kept.base = text,
            Place::Changes => a.kept.changes = text,
            Place::Install => a.kept.install_to = text,
            Place::Game | Place::Cache | Place::Data => {
                let mut to = [PathBuf::from(a.toml("game_dir")), PathBuf::from(a.toml("cache_dir")), PathBuf::from(a.toml("data_dir"))];
                to[match place {
                    Place::Game => 0,
                    Place::Cache => 1,
                    _ => 2,
                }] = got.clone();
                written = a.write_toml(&to[0], &to[1], &to[2]);
                if place == Place::Game {
                    a.kept.exe.clear();
                }
            }
        }
        a.keep();
        a.refresh();
        a.redraw();
        written.err()
    });
    if let Some(Some(e)) = failed {
        tell(&format!("Não consegui gravar o victory.toml: {e}"));
    }
    if place == Place::Game && app(|a| a.ctx.exe.as_os_str().is_empty()) == Some(true) {
        pick_exe();
    }
}

fn pick_exe() {
    let Some(game) = app(|a| a.ctx.game.clone()) else { return };
    if game.as_os_str().is_empty() {
        return tell("Escolha antes a pasta do jogo.");
    }
    if let Some(exe) = pick_file("O executável do jogo", "Executável (*.exe)\0*.exe\0", &game, false) {
        if !steps::inside(&exe, &game) {
            return tell("O executável tem de estar na pasta do jogo.");
        }
        app(|a| {
            a.kept.exe = exe.display().to_string();
            a.keep();
            a.refresh();
            a.redraw();
        });
    }
}

/// Opened by Steam's shortcut ([`steam::PLAY`]): it plays at once and closes when the game does.
static PLAY_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn start(step: Step) {
    let Some(shared) = app(|a| a.shared.clone()) else { return };
    if app(|a| a.ready.project) != Some(true) && !matches!(step, Step::Install(_) | Step::Setup) {
        return tell("Não achei a pasta do WelcomeToVice. Instale em Início, ou escolha a pasta em Pastas.");
    }
    if shared.busy.swap(true, SeqCst) {
        return;
    }
    shared.stopped.store(false, SeqCst);
    *lock(&shared.task) = Some((step.name().into(), Instant::now(), true));
    let ctx = app(|a| {
        a.refresh();
        // (What runs is followed on the main page too.)
        if a.page != ui::HOME && step != Step::Play && !matches!(step, Step::Mod(..)) {
            a.scroll[ui::LOG] = 0.0;
            ui::open(a, ui::LOG);
        }
        a.redraw();
        a.ctx.clone()
    });
    let Some(ctx) = ctx else { return };
    std::thread::spawn(move || {
        let mut w = Worker { ctx, shared: shared.clone(), done: Done::default() };
        let ok = w.step(step);
        w.done.played = ok && step == Step::Play;
        *lock(&DONE) = Some(w.done);
        *lock(&shared.task) = None;
        shared.busy.store(false, SeqCst);
        shared.say(Kind::Dim, "");
    });
}

/// As if double-clicked.
fn open(what: &Path) {
    let (verb, what) = (pc::wide("open"), pc::wide_path(what));
    // SAFETY: both texts end in zero.
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), what.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

fn act(what: Act) {
    // (Anything chosen in the menu closes it.)
    if !matches!(what, Act::Menu | Act::Back) {
        app(|a| ui::menu(a, false));
    }
    match what {
        Act::Page(n) => {
            end_edit(true);
            app(|a| ui::open(a, n));
            if n == ui::MODS && app(|a| lock(&a.shared.mods).list.is_none()) == Some(true) {
                look_mods();
            }
        }
        Act::ModsLook => look_mods(),
        Act::Mod(at) => mod_chosen(at),
        Act::Info(_) => {}
        Act::Trophy(id) => begin_edit(Editing::Name(id)),
        Act::Filter(n) => drop(app(|a| {
            a.view.filter = n;
            a.scroll[ui::TROPHIES] = 0.0;
            a.redraw();
        })),
        Act::Back => {
            if app(|a| a.edit.is_some()) == Some(true) {
                return end_edit(false);
            }
            app(ui::back);
        }
        Act::Menu => drop(app(|a| ui::menu(a, !a.view.menu))),
        Act::Window => {
            let full = app(|a| a.full()).unwrap_or(true);
            set_window(!full);
        }
        Act::Minimize => {
            if let Some(hwnd) = app(|a| a.hwnd) {
                // SAFETY: the window is this thread's.
                unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
            }
        }
        Act::Quit => {
            if let Some(hwnd) = app(|a| a.hwnd) {
                // SAFETY: a message to this thread's own window (it asks first if something runs).
                unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            }
        }
        Act::Show(path) => {
            if path.exists() {
                open(&path);
            }
        }
        Act::Run(step) => start(step),
        Act::Stop => {
            if ask("Parar o que está rodando?") {
                app(|a| a.shared.stop());
            }
        }
        Act::Use(name) => {
            let choices = app(|a| a.choices(&name).len()).unwrap_or(0);
            if choices > 1 {
                app(|a| a.turn(&name, 1));
            } else {
                begin_edit(Editing::Setting(name));
            }
        }
        Act::Turn(name, by) => drop(app(|a| a.turn(&name, by))),
        Act::Reset(name) => drop(app(|a| a.reset(&name))),
        Act::Pick(place) => pick(place),
        Act::Clear(place) => drop(app(|a| {
            match place {
                Place::Streamline => a.kept.streamline.clear(),
                Place::Base => a.kept.base.clear(),
                Place::Changes => a.kept.changes.clear(),
                _ => {}
            }
            a.keep();
            a.refresh();
            a.redraw();
        })),
        Act::Exe => pick_exe(),
        Act::Add => begin_edit(Editing::Add),
        Act::ResetAll => {
            let Some(file) = app(|a| a.changes_file()) else { return };
            if ask(&format!("Voltar todos os ajustes ao padrão?\n\nAs suas mudanças ficam guardadas em {}.antes", file.display())) {
                let mut kept = file.clone().into_os_string();
                kept.push(".antes");
                if file.is_file() && std::fs::rename(&file, kept).is_err() {
                    tell("Não consegui guardar o arquivo das mudanças.");
                }
                app(|a| {
                    a.refresh();
                    a.redraw();
                });
            }
        }
        Act::Logs => {
            let Some(dir) = app(|a| a.state_dir.join("logs")) else { return };
            let _ = std::fs::create_dir_all(&dir);
            open(&dir);
        }
        Act::Open(what) => open(Path::new(what)),
        Act::Web(url) => {
            if url.starts_with("https://") && !url.contains(['"', ' ']) {
                open(Path::new(&url));
            }
        }
        Act::Look => look_news(),
        Act::AutoWarm => drop(app(|a| {
            a.kept.auto_warm = if a.kept.auto_warm == "0" { "1".into() } else { "0".into() };
            a.keep();
            a.refresh();
            a.redraw();
        })),
    }
}

/// PortWatch's catalogue of mods, on a thread of its own.
fn look_mods() {
    if let Some((shared, state)) = app(|a| (a.shared.clone(), a.state_dir.clone())) {
        std::thread::spawn(move || shared.look_mods(&state));
    }
}

/// A mod chosen: installed if it is not (or is older), else removed once the player says so.
fn mod_chosen(at: u16) {
    let Some((m, have)) = app(|a| {
        let c = lock(&a.shared.mods);
        let m = c.list.as_ref()?.as_ref().ok()?.get(usize::from(at))?.clone();
        let have = c.installed.get(&m.id).cloned();
        if have.is_none() && c.blocked.contains(&m.id) {
            return None;
        }
        Some((m, have))
    })
    .flatten() else {
        return;
    };
    // (Asked out of the window's state: the question's own loop paints the window meanwhile.)
    let Some(shared) = app(|a| a.shared.clone()) else { return };
    match have {
        Some(v) if v == m.version => {
            let ask = format!("Remover o mod {} da pasta de mods do motor?", m.name);
            if shared.ask(&ask) {
                start(Step::Mod(at, false));
            }
        }
        _ => {
            let ask = format!(
                "Instalar o mod {} ({}, de {})?\n\nÉ um código de terceiros, baixado do GitHub do autor. O launcher confere que o arquivo é o do autor, mas não o que ele faz.",
                m.name, m.version, m.author
            );
            if shared.ask(&ask) {
                start(Step::Mod(at, true));
            }
        }
    }
}

/// What is new on the internet, on a thread of its own.
fn look_news() {
    if let Some((shared, card)) = app(|a| (a.shared.clone(), a.card.clone())) {
        std::thread::spawn(move || shared.look_news(&card));
    }
}

/// A text field over the setting's value (or over the line that adds one, or an achievement's name).
fn begin_edit(what: Editing) {
    end_edit(true);
    let placed = app(|a| {
        let want = match &what {
            Editing::Setting(n) => Act::Use(n.clone()),
            Editing::Add => Act::Add,
            Editing::Name(id) => Act::Trophy(id.clone()),
        };
        let hit = a.hits.iter().find(|h| h.act == want)?;
        let text = match &what {
            Editing::Setting(n) => a.value(n).0,
            Editing::Add => "VICTORY_".into(),
            Editing::Name(id) => a.view.trophies.names.get(id).cloned().unwrap_or_default(),
        };
        Some((a.hwnd, hit.rect, hit.edit_from, text, a.fonts.get(ui::F::Text, 20.0), a.scale))
    });
    let Some(Some((hwnd, r, from, text, font, scale))) = placed else { return };
    let pad = (10.0 * scale) as i32;
    let tall = (34.0 * scale) as i32;
    // SAFETY: a child of this thread's window, made and used on this thread.
    unsafe {
        let edit = CreateWindowExW(
            0,
            pc::wide("EDIT").as_ptr(),
            pc::wide(&text).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            from,
            (r.top + r.bottom - tall) / 2,
            r.right - from - pad * 2,
            tall,
            hwnd,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if edit.is_null() {
            return;
        }
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        let start = if matches!(what, Editing::Add) { text.encode_utf16().count() } else { 0 };
        SendMessageW(edit, EM_SETSEL, start, -1);
        app(|a| {
            a.edit = Some((edit, what));
            // (The row shows that it is being written.)
            a.redraw();
        });
        SetFocus(edit);
    }
}

fn end_edit(take: bool) {
    let Some(Some((edit, what))) = app(|a| a.edit.take()) else { return };
    let mut text = [0u16; 512];
    // SAFETY: `edit` is the field made in `begin_edit`.
    let n = unsafe {
        let n = GetWindowTextW(edit, text.as_mut_ptr(), text.len() as i32);
        DestroyWindow(edit);
        n
    };
    let text = String::from_utf16_lossy(&text[..n as usize]).trim().to_owned();
    let Some(hwnd) = app(|a| a.hwnd) else { return };
    // SAFETY: the window is this thread's.
    unsafe { SetFocus(hwnd) };
    if take {
        match what {
            Editing::Setting(name) => drop(app(|a| a.put(&name, &text))),
            Editing::Add => {
                if let Some((name, value)) = text.split_once('=') {
                    let (name, value) = (name.trim().to_uppercase(), value.trim());
                    let well = name.len() > 8 && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
                    if well && name.starts_with("VICTORY_") && !settings::PATHS.contains(&name.as_str()) {
                        app(|a| a.put(&name, value));
                    } else {
                        tell("O nome tem de ser VICTORY_ALGUMA_COISA (as pastas são em Pastas).");
                    }
                } else if text.len() > 8 {
                    tell("Escreva assim: VICTORY_NOME=valor");
                }
            }
            Editing::Name(id) => {
                if let Some(Err(e)) = app(|a| a.view.trophies.set_name(&id, &text)) {
                    tell(&format!("Não consegui gravar o nome: {e}"));
                }
                app(|a| a.refresh());
            }
        }
    }
    app(|a| a.redraw());
}

fn scroll(by: f32) {
    app(|a| ui::scroll(a, by));
}

/// The launcher full screen (a window without borders over the whole screen, as a console's) or in a window.
fn set_window(full: bool) {
    let Some(hwnd) = app(|a| {
        a.kept.window = if full { String::new() } else { "1".into() };
        a.keep();
        a.hwnd
    }) else {
        return;
    };
    end_edit(true);
    let (style, x, y, w, h) = placement(hwnd, full);
    // SAFETY: the window is this thread's.
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, (style | WS_VISIBLE) as isize);
        SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    if !full {
        ui::dark_title(hwnd);
    }
    app(|a| a.redraw());
}

/// The window's style and place: the whole screen it is on, or a window of 16:9 in its middle. (In the tests, out of
/// the screen.)
fn placement(hwnd: HWND, full: bool) -> (u32, i32, i32, i32, i32) {
    // SAFETY: plain structures for the calls to fill.
    let (screen, work) = unsafe {
        let monitor = if hwnd.is_null() {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
        };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut info);
        (info.rcMonitor, info.rcWork)
    };
    let testing = pc::testing();
    if full {
        let style = WS_POPUP | WS_CLIPCHILDREN;
        return if testing {
            (style, -4000, 0, 1920, 1080)
        } else {
            (style, screen.left, screen.top, screen.right - screen.left, screen.bottom - screen.top)
        };
    }
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    if testing {
        return (style, -4000, 0, 1600, 940);
    }
    let (ww, wh) = (work.right - work.left, work.bottom - work.top);
    let w = (ww * 4 / 5).min(wh * 4 / 5 * 16 / 9).max(960);
    let h = w * 9 / 16 + 32;
    (style, work.left + (ww - w).max(0) / 2, work.top + (wh - h).max(0) / 2, w, h)
}

/// What the keyboard and the controller both ask for, where the choice is.
fn command(cmd: Cmd) {
    let (focus, editing) = app(|a| (a.focus.clone(), a.edit.is_some())).unwrap_or((None, false));
    if editing {
        match cmd {
            Cmd::Select => end_edit(true),
            Cmd::Back => end_edit(false),
            _ => {}
        }
        return;
    }
    match cmd {
        Cmd::Move(d @ (Dir::Left | Dir::Right)) => {
            let by = if d == Dir::Left { -1 } else { 1 };
            match focus {
                Some(Act::Use(name)) if app(|a| a.choices(&name).len()).unwrap_or(0) > 1 => act(Act::Turn(name, by)),
                Some(Act::Window) if app(|a| a.page == ui::DISPLAY) == Some(true) => act(Act::Window),
                _ => drop(app(|a| ui::go(a, d))),
            }
        }
        Cmd::Move(d) => drop(app(|a| ui::go(a, d))),
        Cmd::Select => {
            if let Some(f) = focus {
                act(f);
            }
        }
        Cmd::Back => act(Act::Back),
        Cmd::Reset => {
            if let Some(Act::Use(name)) = focus {
                act(Act::Reset(name));
            }
        }
        Cmd::Write => match focus {
            Some(Act::Use(name)) => begin_edit(Editing::Setting(name)),
            Some(Act::Trophy(id)) => begin_edit(Editing::Name(id)),
            _ => {}
        },
        Cmd::Tab(by) => {
            end_edit(true);
            app(|a| {
                if !a.view.menu {
                    ui::tab(a, by);
                }
            });
        }
        Cmd::Menu => act(Act::Menu),
        Cmd::Scroll(by) => scroll(by * 600.0),
        Cmd::Window => act(Act::Window),
    }
}

fn key(vk: u16) {
    // SAFETY: plain questions about the keyboard.
    let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
    let cmd = match vk {
        VK_UP | 0x57 => Cmd::Move(Dir::Up),
        VK_DOWN | 0x53 => Cmd::Move(Dir::Down),
        VK_LEFT | 0x41 => Cmd::Move(Dir::Left),
        VK_RIGHT | 0x44 => Cmd::Move(Dir::Right),
        VK_RETURN | VK_SPACE => Cmd::Select,
        VK_ESCAPE | VK_BACK => Cmd::Back,
        VK_DELETE => Cmd::Reset,
        VK_F2 => Cmd::Write,
        0x51 => Cmd::Tab(-1),
        0x45 => Cmd::Tab(1),
        VK_TAB => Cmd::Tab(if shift { -1 } else { 1 }),
        VK_F1 | VK_APPS => Cmd::Menu,
        VK_F11 => Cmd::Window,
        VK_PRIOR => Cmd::Scroll(-1.0),
        VK_NEXT => Cmd::Scroll(1.0),
        0x31..=0x39 if usize::from(vk - 0x31) < ui::TABS => {
            end_edit(true);
            return act(Act::Page(usize::from(vk - 0x31)));
        }
        _ => return,
    };
    app(|a| a.view.pad = false);
    command(cmd);
}

/// The edit field's colors: the window's own.
fn edit_brush() -> HBRUSH {
    static BRUSH: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    // SAFETY: one brush for the whole run.
    *BRUSH.get_or_init(|| unsafe { CreateSolidBrush(ui::CARD_LIT) } as isize) as HBRUSH
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32);
    match msg {
        WM_PAINT => {
            // SAFETY: between BeginPaint and EndPaint of this window.
            unsafe {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                app(|a| ui::paint(a, dc));
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_PRINTCLIENT => {
            app(|a| ui::paint(a, w as HDC));
            0
        }
        WM_ERASEBKGND => 1,
        WM_DISPLAYCHANGE => {
            app(|a| {
                a.modes = pc::modes();
                a.redraw();
            });
            0
        }
        WM_SIZE => {
            end_edit(true);
            app(|a| a.redraw());
            0
        }
        WM_GETMINMAXINFO => {
            // SAFETY: `l` is this message's structure.
            unsafe {
                let info = l as *mut MINMAXINFO;
                (*info).ptMinTrackSize = POINT { x: 960, y: 560 };
            }
            0
        }
        WM_DPICHANGED => {
            // (Everything is drawn to the window's size: only a window moves to the size Windows proposes.)
            if app(|a| a.full()) == Some(false) {
                // SAFETY: `l` is this message's rectangle.
                unsafe {
                    let r = &*(l as *const RECT);
                    SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = at();
            // What is under the mouse is what is chosen (one choice for the mouse, the keyboard and the controller).
            app(|a| {
                if a.view.mouse == (x, y) {
                    return;
                }
                a.view.mouse = (x, y);
                a.view.pad = false;
                match ui::hit(a, x, y).cloned() {
                    Some(h) if h.focus => {
                        a.hover = None;
                        if a.focus.as_ref() != Some(&h.act) {
                            ui::set_focus(a, Some(h.act));
                        }
                    }
                    Some(h) => {
                        if let Act::Turn(name, _) = &h.act {
                            let row = Act::Use(name.clone());
                            if a.focus.as_ref() != Some(&row) {
                                ui::set_focus(a, Some(row));
                            }
                        }
                        if a.hover.as_ref() != Some(&h.act) {
                            a.hover = Some(h.act);
                            a.redraw();
                        }
                    }
                    None => {
                        if a.hover.take().is_some() {
                            a.redraw();
                        }
                    }
                }
            });
            // SAFETY: a plain structure for this window.
            unsafe {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            0
        }
        WM_MOUSELEAVE => {
            app(|a| {
                if a.hover.take().is_some() {
                    a.redraw();
                }
            });
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            end_edit(true);
            match app(|a| ui::hit(a, x, y).map(|h| h.act.clone())).flatten() {
                Some(what) => act(what),
                // (A click beside the menu closes it.)
                None => drop(app(|a| ui::menu(a, false))),
            }
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = at();
            if let Some(Some(Act::Use(name) | Act::Turn(name, _))) = app(|a| ui::hit(a, x, y).map(|h| h.act.clone())) {
                act(Act::Reset(name));
            }
            0
        }
        // (A double click is two clicks: the second comes as its button going up.)
        WM_LBUTTONDBLCLK => 0,
        WM_MOUSEWHEEL => {
            end_edit(true);
            scroll(-(((w >> 16) & 0xFFFF) as i16 as f32) / 120.0 * 90.0);
            0
        }
        WM_KEYDOWN => {
            key(w as u16);
            0
        }
        // Alt+Enter: the window or the whole screen; F10: the menu. (Alt+F4 and the rest as Windows does them.)
        WM_SYSKEYDOWN if w as u16 == VK_RETURN || w as u16 == VK_F10 => {
            app(|a| a.view.pad = false);
            command(if w as u16 == VK_RETURN { Cmd::Window } else { Cmd::Menu });
            0
        }
        WM_CTLCOLOREDIT => {
            // SAFETY: `w` is the field's context for this message.
            unsafe {
                SetTextColor(w as HDC, ui::TEXT);
                SetBkColor(w as HDC, ui::CARD_LIT);
            }
            edit_brush() as LRESULT
        }
        WM_ACTIVATE => {
            // The controller is read often only while the launcher is in front.
            let front = (w & 0xFFFF) as u32 != WA_INACTIVE;
            // SAFETY: the window is this thread's.
            unsafe { SetTimer(hwnd, PAD, if front { 16 } else { 1000 }, None) };
            // SAFETY: the rest as Windows does it.
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_COMMAND if (w >> 16) as u32 == EN_KILLFOCUS => {
            // SAFETY: a message to this thread's own window.
            unsafe { PostMessageW(hwnd, WM_EDITED, 0, l) };
            0
        }
        WM_EDITED => {
            if app(|a| a.edit.as_ref().is_some_and(|e| e.0 as isize == l)) == Some(true) {
                end_edit(true);
            }
            0
        }
        WM_NEWS => {
            if let Some(mut done) = lock(&DONE).take() {
                // (Opened by Steam to play: the game closed, and so does the launcher, for Steam to see the end.)
                if done.played && PLAY_NOW.load(SeqCst) {
                    // SAFETY: the window is this thread's.
                    unsafe { DestroyWindow(hwnd) };
                    return 0;
                }
                let relaunch = done.relaunch.take();
                app(|a| {
                    if done.played {
                        // (The game just played, in the diary.)
                        a.view.diary = diario::load();
                    }
                    if let Some(root) = done.root.take() {
                        a.kept.root = root.display().to_string();
                        a.root = root;
                    }
                    if let Some(dir) = done.sdk {
                        a.kept.streamline = dir.display().to_string();
                    }
                    if let Some(k) = done.warmed {
                        a.kept.warmed = k;
                    }
                    // (What was made for the part of the cache deleted is to be made again.)
                    match done.wiped {
                        Some(steps::Wipe::Pipelines | steps::Wipe::All) => a.kept.warmed.clear(),
                        Some(steps::Wipe::Shaders) | None => {}
                    }
                    a.keep();
                    a.refresh();
                });
                // The launcher just installed or updated opens, and this one ends.
                if let Some((exe, args)) = relaunch {
                    if pc::testing() && pc::sha256(&exe).ok() != pc::own_sha() {
                        app(|a| a.shared.say(Kind::Dim, format!("(teste) {} é outro launcher: não reabri.", exe.display())));
                        return 0;
                    }
                    match std::process::Command::new(&exe).args(&args).spawn() {
                        // SAFETY: the window is this thread's.
                        Ok(_) => unsafe {
                            DestroyWindow(hwnd);
                        },
                        Err(e) => tell(&format!("Não consegui abrir {}: {e}\n\nAbra por ele mesmo.", exe.display())),
                    }
                    return 0;
                }
            }
            app(|a| a.redraw());
            0
        }
        WM_TIMER if w == ANIM => {
            app(|a| {
                a.redraw();
                if !ui::moving(a) {
                    // SAFETY: the window is this thread's.
                    unsafe { KillTimer(hwnd, ANIM) };
                }
            });
            0
        }
        WM_TIMER if w == PAD => {
            // SAFETY: a plain question.
            let front = unsafe { GetForegroundWindow() } == hwnd;
            let Some((cmds, changed)) = app(|a| a.pads.poll(front)) else { return 0 };
            if changed {
                app(|a| a.redraw());
            }
            for cmd in cmds {
                app(|a| a.view.pad = true);
                command(cmd);
            }
            0
        }
        WM_TIMER => {
            // SAFETY: a plain question.
            let front = unsafe { GetForegroundWindow() } == hwnd;
            app(|a| {
                let minute = pc::hour_minute().1;
                if minute != a.view.minute {
                    a.view.minute = minute;
                    a.redraw();
                }
                if a.shared.busy.load(SeqCst) {
                    // (Not each second behind the title while it is played.)
                    let playing = lock(&a.shared.task).as_ref().is_some_and(|t| t.0 == "Jogando");
                    if front || !playing {
                        a.redraw();
                    }
                } else if a.edit.is_none() {
                    a.refresh();
                }
            });
            0
        }
        WM_CLOSE => {
            let stoppable = app(|a| lock(&a.shared.task).as_ref().is_some_and(|t| t.2)).unwrap_or(false);
            if stoppable && !ask("Ainda está preparando.\n\nParar e sair?") {
                return 0;
            }
            if stoppable {
                app(|a| a.shared.stop());
            }
            // SAFETY: the window is this thread's.
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: the rest as Windows does it.
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// A yes or no before any window.
fn ask_alone(text: &str) -> bool {
    if pc::testing() {
        return true;
    }
    // SAFETY: both texts end in zero.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), pc::wide(&lang::tr(text)).as_ptr(), pc::wide("WelcomeToVice").as_ptr(), MB_YESNO | MB_ICONQUESTION)
            == IDYES
    }
}

fn tell_alone(text: &str) {
    if pc::testing() {
        update::note(&std::env::temp_dir(), &format!("(teste) {}", text.replace('\n', " ")));
        return;
    }
    // SAFETY: both texts end in zero.
    unsafe { MessageBoxW(std::ptr::null_mut(), pc::wide(&lang::tr(text)).as_ptr(), pc::wide("WelcomeToVice").as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

/// `--desinstalar` (Windows' list of programs): what goes and what stays, then a copy of this program out of the
/// folder does it, since a program that runs cannot be deleted.
fn ask_uninstall(root: Option<&Path>, state: &Path) {
    let Some(root) = root.filter(|r| update::installed(r).is_some()) else {
        return tell_alone("Esta pasta não foi instalada pelo launcher: não há o que desinstalar daqui.");
    };
    let text = format!(
        "Desinstalar o WelcomeToVice de {}?\n\nSaem: o motor, os ajustes do projeto, o programa que versões antigas \
         compilavam (pasta target), o launcher, os atalhos e a entrada em Aplicativos.\n\nFicam: a sua cópia do jogo, os \
         saves, o cache de shaders e pipelines, as suas mudanças ({}) e qualquer arquivo seu na pasta (como o \
         victory.toml).",
        root.display(),
        state.display()
    );
    if !ask_alone(&text) {
        return;
    }
    let copy = std::env::temp_dir().join(format!("wtv-desinstalar-{}.exe", std::process::id()));
    let started = std::env::current_exe()
        .and_then(|me| std::fs::copy(me, &copy))
        .and_then(|_| std::process::Command::new(&copy).arg("--apagar").arg(root).spawn());
    if let Err(e) = started {
        tell_alone(&format!("Não consegui desinstalar: {e}"));
    }
}

/// `--apagar <folder>`: the work of [`ask_uninstall`], from the copy; then the copy goes too.
fn erase_installation(root: &Path, state: &Path) {
    let result = update::uninstall(root);
    if result.is_ok() {
        update::remove_shortcuts();
        update::unregister();
        update::note(state, &format!("desinstalado de {}", root.display()));
    }
    match result {
        Ok(true) => tell_alone("WelcomeToVice desinstalado."),
        Ok(false) => tell_alone(&format!(
            "WelcomeToVice desinstalado.\n\nFicaram em {} arquivos que não vieram com ele (os seus, como o victory.toml).",
            root.display()
        )),
        Err(e) => tell_alone(&format!("Não desinstalei: {e}")),
    }
    if let Some(me) = std::env::current_exe().ok().filter(|me| me.starts_with(std::env::temp_dir())) {
        use std::os::windows::process::CommandExt;
        let line = format!("/C ping -n 3 127.0.0.1 >NUL & del /F /Q \"{}\"", me.display());
        let _ = std::process::Command::new(pc::system("cmd.exe"))
            .raw_arg(line)
            .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
            .spawn();
    }
}

/// The folder with `.victory-root`, from `from` upwards.
fn find_root(from: &Path) -> Option<PathBuf> {
    from.ancestors().find(|p| p.join(".victory-root").is_file()).map(Path::to_path_buf)
}

fn main() {
    let mut state_dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("WelcomeToVice");
    let mut kept = Kept::read(&state_dir.join("launcher.ini"));
    let mut args = std::env::args_os().skip(1);
    let mut root = None;
    let mut quiet = false;
    let (mut installed, mut updated, mut uninstall, mut erase) = (false, None, false, None);
    while let Some(a) = args.next() {
        if a == "--raiz" {
            root = args.next().map(PathBuf::from);
        } else if a == "--estado" {
            // (For a test: the launcher's own files somewhere else than the player's.)
            if let Some(dir) = args.next() {
                state_dir = PathBuf::from(dir);
                kept = Kept::read(&state_dir.join("launcher.ini"));
            }
        } else if a == "--sem-foco" {
            quiet = true;
        } else if a == "--instalado" {
            installed = true;
        } else if a == "--atualizado" {
            updated = Some(args.next().map(|v| v.to_string_lossy().into_owned()).unwrap_or_default());
        } else if a == "--desinstalar" {
            uninstall = true;
        } else if a == "--apagar" {
            erase = args.next().map(PathBuf::from);
        } else if a == steam::PLAY {
            PLAY_NOW.store(true, SeqCst);
        }
    }
    if pc::testing() {
        let _ = pc::own_sha();
    }
    if let Some(dir) = erase {
        return erase_installation(&dir, &state_dir);
    }
    let own = std::env::current_exe().ok().and_then(|e| find_root(&e));
    if uninstall {
        return ask_uninstall(own.as_deref(), &state_dir);
    }
    let root = root
        .or(own)
        .or_else(|| Some(PathBuf::from(&kept.root)).filter(|p| p.join(".victory-root").is_file()))
        .or_else(|| std::env::current_dir().ok().and_then(|d| find_root(&d)))
        .unwrap_or_default();
    // The launcher an update replaced goes once it has closed.
    let old = root.join("WelcomeToVice.exe.velho");
    if old.is_file() {
        std::thread::spawn(move || {
            for _ in 0..40 {
                if std::fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
    }
    // SAFETY: the window, its class and its messages are all this thread's.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        // Out of any project: Windows' own wizard installs, and the window opens only in the folder installed (unless
        // the wizard cannot open: then the window's own installer page).
        if !root.join(".victory-root").is_file() && wizard::run(&state_dir, &kept) {
            return;
        }
        let class = pc::wide("WelcomeToVice");
        let instance = GetModuleHandleW(std::ptr::null());
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(window);
        c.hInstance = instance;
        c.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        // (Its number in `build.rs`.)
        c.hIcon = LoadIconW(instance, std::ptr::without_provenance(1));
        c.lpszClassName = class.as_ptr();
        c.style = CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS;
        RegisterClassW(&c);
        gfx::start();
        let full = kept.window != "1";
        let (style, x, y, w, h) = placement(std::ptr::null_mut(), full);
        let scale = h as f32 / ui::UNITS;
        let title = pc::wide("WelcomeToVice");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        let shared = Arc::new(Shared::default());
        shared.window.store(hwnd as isize, SeqCst);
        let mut a = App {
            hwnd,
            scale,
            state_dir,
            root,
            kept,
            card: pc::card(),
            base: Vec::new(),
            project: Vec::new(),
            over: BTreeMap::new(),
            ctx: Ctx::default(),
            ready: Ready::default(),
            page: 0,
            scroll: [0.0; ui::PAGES],
            hits: Vec::new(),
            focus: None,
            hover: None,
            edit: None,
            shared,
            fonts: ui::Fonts::new(scale),
            version: String::new(),
            git: false,
            history: Vec::new(),
            dlss: String::new(),
            modes: pc::modes(),
            rtss: false,
            view: ui::View::with_diary(),
            pads: pad::Pads::default(),
            options: opcoes::Options::default(),
        };
        a.refresh();
        let shared = a.shared.clone();
        let engine = (a.card.nvidia && a.ready.built).then(|| a.ctx.engine());
        std::thread::spawn(move || {
            shared.look();
            if let Some(engine) = engine {
                shared.look_heap(&engine);
            }
        });
        // (The main page unless the folders are still to be said; out of a project, the installer.)
        a.page = if a.ready.project && !a.ready.configured { ui::FOLDERS } else { ui::HOME };
        if installed {
            a.shared.say(Kind::Good, format!("WelcomeToVice instalado em {}.", a.root.display()));
            a.shared.say(Kind::Plain, "Agora diga onde está a sua cópia do jogo (Pastas) e use Preparar tudo.");
        }
        if let Some(from) = &updated {
            a.page = ui::HOME;
            let now = if a.version.is_empty() { "a versão nova".to_owned() } else { a.version.clone() };
            a.shared.say(Kind::Good, format!("Atualizado: {from} → {now}."));
        }
        APP.with(|slot| *slot.borrow_mut() = Some(a));
        look_news();
        if !full {
            ui::dark_title(hwnd);
        }
        ShowWindow(hwnd, if quiet || pc::testing() { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
        SetTimer(hwnd, TICK, 1000, None);
        SetTimer(hwnd, PAD, 1000, None);
        // From Steam's shortcut: straight into the game; the launcher closes with it.
        if PLAY_NOW.load(SeqCst) {
            start(Step::Play);
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            let editing = app(|a| a.edit.as_ref().is_some_and(|e| e.0 == m.hwnd)) == Some(true);
            if editing && m.message == WM_KEYDOWN && (m.wParam as u16 == VK_RETURN || m.wParam as u16 == VK_ESCAPE) {
                end_edit(m.wParam as u16 == VK_RETURN);
                continue;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
