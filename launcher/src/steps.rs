//! What the launcher does: each step runs on a thread of its own and writes what it does into [`Shared`].

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::Image;
use crate::{gtavi, mods, pc, settings, update};

/// NVIDIA's SDK, from NVIDIA's own release: the one version `streamline.rs` knows the structures of.
const SDK_FROM: &str = "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip";
const SDK_SIZE: u64 = 276_016_170;
const SDK_SHA256: &str = "32041e51db0cab709a271b72a352281b690c2abbd669a827809401a5dd23956b";
/// AMD's FidelityFX for the PC, from AMD's own repository at the FSR SDK 2.4.0 (the release has no archive of its
/// own): name, address, size, SHA-256 (checked against the copy used since 05/12).
const FFX_FILES: [(&str, &str, u64, &str); 3] = [
    (
        "amd_fidelityfx_loader_dx12.dll",
        concat!("https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/", "signedbin/amd_fidelityfx_loader_dx12.dll"),
        39_184,
        "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb",
    ),
    (
        "amd_fidelityfx_upscaler_dx12.dll",
        concat!("https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/", "signedbin/amd_fidelityfx_upscaler_dx12.dll"),
        57_664_272,
        "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",
    ),
    (
        "license.md",
        concat!("https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/", "docs/license.md"),
        65_770,
        "32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb",
    ),
];
/// The MFG Unlocker's release (zip: name, address, size, SHA-256 as the release gives it), its DLL inside and the
/// licence at that version.
const MFG_VERSION: &str = "v1.7.3";
const MFG_ZIP: (&str, &str, u64, &str) = (
    "MFGUnlocker-v1.7.3.zip",
    "https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.7.3/MFGUnlocker-v1.7.3.zip",
    5_365_303,
    "004a22747fd00aa0ea906b5d9a6f2f7ef35578631b7f3849da73cba811cd1222",
);
const MFG_DLL_SHA256: &str = "ae31d1d40ad47c017e7a61c94b40ee828475ebc544bf4a84711c70b7fa46db7c";
const MFG_LICENSE: (&str, u64, &str) = (
    "https://raw.githubusercontent.com/dashdogy/MFG-Unlocker/v1.7.3/LICENSE",
    1_071,
    "433da96087fd9b91afd44c6350ca92da53167c9636a0a71e428f71036d8c372f",
);

/// The bytes of the files under a folder.
fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| {
        let path = e.path();
        if path.is_dir() { folder_bytes(&path) } else { pc::file_size(&path) }
    }).sum()
}

/// The files under `dir` as one SHA-256, and how many they are: a line each, "path sha256" (the path in `dir`, with
/// `/`), in the paths' order.
pub fn folder_set(dir: &Path) -> Option<(usize, String)> {
    let mut all = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).ok()? {
            let path = e.ok()?.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let rel = path.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/");
                all.push((rel, pc::sha256(&path).ok()?));
            }
        }
    }
    all.sort();
    let text: String = all.iter().map(|(rel, sum)| format!("{rel} {sum}\n")).collect();
    Some((all.len(), pc::sha256_of(&mut text.as_bytes()).ok()?))
}

/// A size for the player: "17 MB".
fn mb(bytes: u64) -> String {
    format!("{} MB", (bytes + (1 << 19)) >> 20)
}

/// What is taken out of it: the libraries a player needs, with their licences.
const SDK_FILES: [&str; 20] = [
    "license.txt",
    "bin/x64/nis.license.txt",
    "bin/x64/nvngx_dlss.license.txt",
    "bin/x64/reflex.license.txt",
    "bin/x64/NvLowLatencyVk.dll",
    "bin/x64/nvngx_deepdvc.dll",
    "bin/x64/nvngx_dlss.dll",
    "bin/x64/nvngx_dlssd.dll",
    "bin/x64/nvngx_dlssg.dll",
    "bin/x64/sl.common.dll",
    "bin/x64/sl.deepdvc.dll",
    "bin/x64/sl.directsr.dll",
    "bin/x64/sl.dlss.dll",
    "bin/x64/sl.dlss_d.dll",
    "bin/x64/sl.dlss_g.dll",
    "bin/x64/sl.interposer.dll",
    "bin/x64/sl.nis.dll",
    "bin/x64/sl.nvperf.dll",
    "bin/x64/sl.pcl.dll",
    "bin/x64/sl.reflex.dll",
];
/// What Windows ought to have to give, RAM and paging file, in GB.
pub const COMMIT: f64 = 56.0;
/// The oldest Windows the title runs on: 10, version 2004.
pub const MIN_BUILD: u32 = 19041;

/// Posted to the window when there is something new to draw.
pub const WM_NEWS: u32 = WM_APP + 1;
const LINES: usize = 4000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Plain,
    Head,
    Good,
    Warn,
    Bad,
    Dim,
}

#[derive(Default)]
pub struct Shared {
    pub log: Mutex<Vec<(Kind, String)>>,
    /// What runs now, and since when; whether it may be stopped.
    pub task: Mutex<Option<(String, Instant, bool)>>,
    /// How far it is: done and all.
    pub progress: Mutex<Option<(u64, u64)>>,
    pub busy: AtomicBool,
    pub stopped: AtomicBool,
    job: AtomicIsize,
    /// The card's highest Direct3D 12 level (outer none: not asked yet; inner none: no Direct3D 12).
    pub dx12: Mutex<Option<Option<&'static str>>>,
    /// What is new on the internet: versions, the driver.
    pub news: Mutex<News>,
    /// NVIDIA's shader heap for `GTAVI.exe`, in MiB, as the driver's profiles say it (512: the driver's own; none:
    /// not looked yet, or no NVIDIA driver, or no engine of the new base).
    pub heap: Mutex<Option<u32>>,
    pub window: AtomicIsize,
    /// The Mods tab: PortWatch's catalogue and what is installed ([`mods`]).
    pub mods: Mutex<mods::Catalog>,
    /// The mods' logos (by the mod's id) and the pictures of the page open (by address); none: it has none to show.
    pub logos: Mutex<BTreeMap<String, Option<Image>>>,
    pub shots: Mutex<BTreeMap<String, Option<Image>>>,
}

/// What [`Shared::look_news`] found (none: not looked yet).
#[derive(Clone, Default)]
pub struct News {
    pub looking: bool,
    pub releases: Option<Result<Vec<update::Release>, String>>,
    pub driver: Option<Result<update::Driver, String>>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn hwnd(&self) -> HWND {
        self.window.load(SeqCst) as HWND
    }
    pub fn news(&self) {
        // SAFETY: posting to a window that is gone fails and does nothing.
        unsafe { PostMessageW(self.hwnd(), WM_NEWS, 0, 0) };
    }
    pub fn say(&self, kind: Kind, text: impl Into<String>) {
        let mut log = lock(&self.log);
        log.push((kind, text.into()));
        if log.len() > LINES {
            log.drain(..LINES / 4);
        }
        drop(log);
        self.news();
    }
    /// Ends what runs now, with all it started.
    pub fn stop(&self) {
        self.stopped.store(true, SeqCst);
        let job = self.job.load(SeqCst);
        if job != 0 {
            // SAFETY: a job handle of `run`, which closes it only after taking it out of here.
            unsafe { TerminateJobObject(job as HANDLE, 1) };
        }
    }
    /// Asks Direct3D what the card can (that loads the card's driver, so not while painting).
    pub fn look(&self) {
        *lock(&self.dx12) = Some(pc::dx12());
        self.news();
    }
    /// NVIDIA's shader heap for `GTAVI.exe`, asked of the engine (`nv-profile`, which only reads without `--mb`).
    pub fn look_heap(&self, engine: &Path) -> Option<u32> {
        let mb = heap_of(engine);
        *lock(&self.heap) = mb;
        self.news();
        mb
    }
    /// The project's versions on GitHub and the card's newest driver (on a thread: it asks the internet).
    pub fn look_news(&self, card: &pc::Card) {
        {
            let mut n = lock(&self.news);
            if n.looking {
                return;
            }
            n.looking = true;
        }
        self.news();
        let releases = update::releases();
        lock(&self.news).releases = Some(releases);
        self.news();
        let driver = (card.nvidia && !card.name.is_empty()).then(|| update::nvidia_latest(&card.name));
        let mut n = lock(&self.news);
        (n.driver, n.looking) = (driver, false);
        drop(n);
        self.news();
    }
    /// PortWatch's catalogue of mods and what each release has (on a thread: it asks the internet).
    pub fn look_mods(&self, state_dir: &Path) {
        {
            let mut m = lock(&self.mods);
            if m.looking {
                return;
            }
            m.looking = true;
            m.seen = (0, 0);
            lock(&self.logos).retain(|_, logo| logo.is_some());
            m.installed = mods::installed(state_dir);
            m.blocked = mods::blocked(state_dir);
        }
        self.news();
        let list = mods::look(state_dir, &|done, all| {
            lock(&self.mods).seen = (done, all);
            if done % 8 == 0 || done == all {
                self.news();
            }
        });
        let mut m = lock(&self.mods);
        (m.list, m.looking) = (Some(list), false);
        m.installed = mods::installed(state_dir);
        m.blocked = mods::blocked(state_dir);
        let list = m.list.as_ref().and_then(|l| l.as_ref().ok()).cloned().unwrap_or_default();
        drop(m);
        self.news();
        self.look_logos(state_dir, &list);
    }
    /// The logos not looked at yet, six at a time: each mod's first picture that comes and can be shown.
    fn look_logos(&self, state_dir: &Path, list: &[mods::Mod]) {
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| {
                    while let Some(m) = list.get(next.fetch_add(1, SeqCst)) {
                        if lock(&self.logos).contains_key(&m.id) {
                            continue;
                        }
                        let logo = m.logos.iter().find_map(|url| Image::load_within(&mods::picture(state_dir, url)?, 480, 330));
                        lock(&self.logos).insert(m.id.clone(), logo);
                        self.news();
                    }
                });
            }
        });
    }
    /// The pictures of a mod's page (those of the page before are let go).
    pub fn look_shots(&self, state_dir: &Path, urls: &[String]) {
        lock(&self.shots).retain(|url, _| urls.contains(url));
        std::thread::scope(|s| {
            for url in urls {
                s.spawn(move || {
                    if lock(&self.shots).contains_key(url) {
                        return;
                    }
                    let shot = mods::picture(state_dir, url).and_then(|f| Image::load_within(&f, 1280, 720));
                    lock(&self.shots).insert(url.clone(), shot);
                    self.news();
                });
            }
        });
    }
    /// A yes or no of the player's, from any thread.
    pub fn ask(&self, text: &str) -> bool {
        if pc::testing() {
            self.say(Kind::Dim, format!("(teste) pergunta respondida com não: {}", text.replace('\n', " ")));
            return false;
        }
        // SAFETY: both texts end in zero.
        unsafe {
            MessageBoxW(
                self.hwnd(),
                pc::wide(&crate::lang::tr(text)).as_ptr(),
                pc::wide("WelcomeToVice").as_ptr(),
                MB_YESNO | MB_ICONQUESTION,
            ) == IDYES
        }
    }
}

/// Everything a step needs to know; made anew for each.
#[derive(Clone, Default)]
pub struct Ctx {
    pub root: PathBuf,
    pub state_dir: PathBuf,
    pub card: pc::Card,
    pub game: PathBuf,
    pub cache: PathBuf,
    pub data: PathBuf,
    pub exe: PathBuf,
    pub console: String,
    pub changes: PathBuf,
    /// Where the settings are read from, and whether the player chose that file.
    pub base_file: PathBuf,
    pub own_base: bool,
    /// The settings, the player's changes and where Streamline is, which `all` is made of.
    pub base: Vec<settings::Setting>,
    pub over: BTreeMap<String, String>,
    pub sdk: Option<PathBuf>,
    pub all: BTreeMap<String, String>,
    pub warmed: String,
    /// Where a new installation goes.
    pub install_to: PathBuf,
    /// Whether the pipelines of a game just played are made as soon as it closes.
    pub auto_warm: bool,
}

/// The engine: the DLL of the eleven the title imports that runs it all (`motor\d3d12_xs.dll`).
pub const ENGINE: &str = "d3d12_xs.dll";
/// What runs the title, to wait for it or not to start a second: its own program, copied as `GTAVI.exe`.
const RUNNING: [&str; 1] = [gtavi::NAME];
/// What the engine reads beside `GTAVI.exe`.
const NATIVE_INI: &str = "nativo.ini";
/// Where a version's package puts the engine, ready.
pub const ENGINE_DIR: &str = "motor";
/// The engine's replacement shaders, beside it (the new base does not open without them), and what says where they
/// came from.
pub const SHADERS_DIR: &str = "shader-replace";
const SHADERS_MARK: &str = "shader-replace.origem";
/// Where larp's releases are: the only place the engine's note may send the launcher for its shaders.
const LARP_RELEASES: &str = "https://github.com/larpcity/larp/releases/download/";
/// (1.0.5: the engine is VODKA's, a fork of larp, whose releases carry its shaders.)
const VODKA_RELEASES: &str = "https://github.com/skuza-oss/vodka/releases/download/";

/// larp's replacement shaders, as the engine's note (`motor\motor.txt`) names them. They are the title's own programs
/// written again (larp's work, GPL-3.0), so the project does not hand them out: each player's launcher takes them
/// from the package of larp's own release, checked by its SHA-256, and checks the folder taken out of it by the set
/// of its files ([`folder_set`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LarpShaders {
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// The folder in the package (`Larp/bin/shader-replace`).
    pub inside: String,
    /// [`folder_set`] of that folder.
    pub set: String,
}

impl LarpShaders {
    /// From the note's `shaders_url`, `shaders_tamanho`, `shaders_sha256`, `shaders_pasta` and `shaders_conjunto`;
    /// none unless the address is a file of larp's or VODKA's releases and the rest is as it should be.
    pub fn from_note(note: &BTreeMap<String, String>) -> Option<Self> {
        let get = |name: &str| note.get(name).map(|v| v.trim().to_owned());
        let url = get("shaders_url")?;
        let size = get("shaders_tamanho")?.parse().ok().filter(|s| *s > 0)?;
        let sha256 = get("shaders_sha256")?.to_ascii_lowercase();
        let inside = get("shaders_pasta")?.trim_matches('/').to_owned();
        let set = get("shaders_conjunto")?.to_ascii_lowercase();
        let hex = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
        let file = url.strip_prefix(LARP_RELEASES).or_else(|| url.strip_prefix(VODKA_RELEASES))?;
        let file_fine = file.split('/').count() == 2 && file.ends_with(".zip") && !file.contains("..") && !file.contains('?');
        let inside_fine = !inside.is_empty()
            && !inside.contains(['\\', ':', '*', '?'])
            && inside.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
        (hex(&sha256) && hex(&set) && file_fine && inside_fine).then_some(Self { url, size, sha256, inside, set })
    }
    /// Whose releases they come from, for the player.
    pub fn origin(&self) -> &'static str {
        if self.url.starts_with(VODKA_RELEASES) { "VODKA" } else { "larp" }
    }
    /// The package's own name.
    fn file(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or("larp.zip")
    }
}

impl Ctx {
    /// The engine: `motor\d3d12_xs.dll`.
    pub fn engine(&self) -> PathBuf {
        self.root.join(ENGINE_DIR).join(ENGINE)
    }
    /// Whether the engine is there.
    pub fn engine_ready(&self) -> bool {
        self.engine().is_file()
    }
    pub fn settle(&mut self) {
        self.all = settings::effective(&self.base, &self.over, self.card.nvidia, self.sdk.as_deref());
    }
    /// What the game is started with: the settings, the file the menu writes, and the folders (the engine of the
    /// new base reads them from here, not from `victory.toml`).
    pub fn play_env(&self) -> BTreeMap<String, String> {
        let mut all = self.all.clone();
        all.insert("VICTORY_MENU_FILE".into(), self.changes.display().to_string());
        for (name, dir) in [("VICTORY_DATA_DIR", &self.data), ("VICTORY_CACHE_DIR", &self.cache), ("VICTORY_GAME_DIR", &self.game)] {
            if !dir.as_os_str().is_empty() {
                all.insert(name.into(), dir.display().to_string());
            }
        }
        // The MFG Unlocker the page Imagem put beside the engine: the engine of 1.0 loads it when told where it is.
        let mfg = self.root.join(ENGINE_DIR).join(settings::MFG_AS);
        if mfg.is_file() {
            all.entry("LARP_MFG_UNLOCKER_DLL".into()).or_insert_with(|| mfg.display().to_string());
        }
        all
    }
    /// larp's shaders the engine asks for, if its note names them (an engine built here has its own beside it).
    pub fn larp_shaders(&self) -> Option<LarpShaders> {
        LarpShaders::from_note(&settings::engine_note(&self.root))
    }
    /// Whether the engine has its replacement shaders: those its note names, taken from larp's package, or, if it
    /// names none, a folder of them. (The old engine has none.)
    pub fn shaders_there(&self) -> bool {
        let motor = self.root.join(ENGINE_DIR);
        let dir = motor.join(SHADERS_DIR).is_dir();
        match self.larp_shaders() {
            Some(want) => dir && settings::read(&motor.join(SHADERS_MARK)).lines().next().map(str::trim) == Some(want.sha256.as_str()),
            None => dir,
        }
    }
    /// The list of the pipelines the title made.
    fn list(&self) -> PathBuf {
        self.cache.join(r"nucleo\pipelines\created-pipelines.bin")
    }
    pub fn known(&self) -> bool {
        self.list().is_file()
    }
    pub fn configured(&self) -> bool {
        !self.game.as_os_str().is_empty() && self.game.is_dir() && self.exe.is_file()
    }
    /// Why the title cannot be given its settings, if it cannot: without them it goes without DLSS and the
    /// project's fixes (a player who put a new launcher into a folder of the project from before its settings
    /// file, 01/12, lost the title after half a minute).
    pub fn settings_missing(&self) -> Option<String> {
        if !self.base.is_empty() {
            return None;
        }
        Some(if self.own_base {
            format!("O arquivo de ajustes escolhido em Pastas não tem nenhum ajuste: {}.", self.base_file.display())
        } else {
            format!(
                "Faltam os ajustes do projeto ({}): esta pasta é antiga ou está incompleta. \
                 Use Atualizar, em Início, ou instale de novo.",
                self.base_file.display()
            )
        })
    }
    fn when(path: &Path) -> u128 {
        let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis())
    }
    /// What the pipelines were made for: the driver, what runs drew with until then, and the above.
    pub fn warm_key(&self) -> String {
        // (What the title makes while it is played is kept at once: only a new driver, engine or copy asks for all
        // of it again.)
        let dll = self.engine();
        let (dll_size, exe_size) = (pc::file_size(&dll), pc::file_size(&self.exe));
        format!(
            "nativo|{}|{dll_size}/{}|{}/{exe_size}/{}|{}",
            self.card.driver,
            Self::when(&dll),
            self.exe.display(),
            Self::when(&self.exe),
            self.cache.display()
        )
    }
    /// Whether the engine can be run only to make the pipelines and leave (`preparo=1` in its `motor.txt`). The
    /// VODKA one cannot (19/12): it knows neither `LARP_PRELOAD=1` alone nor `VICTORY_PREPARO`, so "preparing" opened
    /// a whole game, and closing it opened the real one, at every Jogar. It makes them itself as it opens.
    pub fn prepares(&self) -> bool {
        settings::engine_note(&self.root).get("preparo").is_some_and(|v| v == "1")
    }
    pub fn warm_ready(&self) -> bool {
        self.known() && (!self.prepares() || self.warmed == self.warm_key())
    }
}

/// Executables a copy names itself (its GDK manifest), else those in its folder.
pub fn find_exes(game: &Path) -> Vec<PathBuf> {
    let manifest = settings::read(&game.join("MicrosoftGame.Config"));
    let named: Vec<PathBuf> = manifest
        .split("<Executable ")
        .skip(1)
        .filter_map(|t| t.split('>').next()?.split_once("Name=\"")?.1.split('"').next().map(|n| game.join(n)))
        .filter(|p| p.is_file())
        .collect();
    if !named.is_empty() {
        return named;
    }
    let Ok(dir) = std::fs::read_dir(game) else { return Vec::new() };
    let mut all: Vec<PathBuf> = dir
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")))
        .collect();
    all.sort();
    all
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Dlss,
    /// AMD's FidelityFX for the PC, beside the engine: only on cards that are not NVIDIA's (the user, 06/12).
    Fsr,
    /// The MFG Unlocker, into the launcher's `mods`: only on NVIDIA's RTX cards; the page Imagem turns it on.
    Mfg,
    /// larp's replacement shaders, beside the engine of the new base ([`LarpShaders`]): the title does not open
    /// without them; Jogar and Preparar take them too.
    Shaders,
    /// NVIDIA's shader heap at [`HEAP_MB`] for `GTAVI.exe` (the user, 07/12): set by the engine's `nv-profile`, as
    /// Administrator (the driver saves its profiles only so). Not a download: nothing comes from the internet.
    Heap,
    /// Welcome to Vice in the player's Steam library, as a game that is not Steam's ([`crate::steam`]).
    Steam,
}

/// The shader heap the title wants, MiB: the driver keeps every pipeline's code in 512 MiB unless told; with less
/// than this the title may end in `0x887A0005` (Device Lost).
pub const HEAP_MB: u32 = 2048;

/// `rundll32.exe`, which runs the engine's tools: the engine is a DLL, and the title's program takes no command.
pub fn rundll32() -> PathBuf {
    pc::system("rundll32.exe")
}

/// What `rundll32` is given for one of the engine's tools (`wtv_comando`): what the tool says goes to `log`.
pub fn tool_line(engine: &Path, log: &Path, rest: &str) -> String {
    format!("\"{}\",wtv_comando --log \"{}\" {rest}", engine.display(), log.display())
}

/// A file of its own for what a tool says.
pub fn tool_log(what: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, SeqCst);
    std::env::temp_dir().join(format!("wtv-{what}-{}-{n}.log", std::process::id()))
}

/// `GTAVI.exe`'s shader heap, MiB, from the engine's `nv-profile --exe GTAVI.exe` (only reads; no Administrator):
/// the line `GTAVI.exe: ... shader heap 2048 MiB (...)`, or `... shader heap not set (the driver's 512 MiB)`.
pub fn heap_of(engine: &Path) -> Option<u32> {
    if !engine.is_file() {
        return None;
    }
    let log = tool_log("nv");
    let mut c = Command::new(rundll32());
    c.raw_arg(tool_line(engine, &log, &format!("nv-profile --exe {}", gtavi::NAME)));
    if let Some(dir) = engine.parent() {
        c.current_dir(dir);
    }
    let ran = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).status();
    let text = std::fs::read_to_string(&log);
    let _ = std::fs::remove_file(&log);
    ran.ok()?;
    heap_in(&text.ok()?)
}

fn heap_in(text: &str) -> Option<u32> {
    let want = format!("{}:", gtavi::NAME.to_ascii_lowercase());
    let line = text.lines().find(|l| l.trim_start().to_ascii_lowercase().starts_with(&want))?;
    let after = line.split("shader heap ").nth(1)?;
    match after.split_whitespace().next()?.parse() {
        Ok(mb) => Some(mb),
        Err(_) => after.contains("512 MiB").then_some(512),
    }
}

/// Runs `program` with `params` as Administrator (Windows asks the player first) and waits for it: its exit code;
/// a refusal, or no start, is the error.
fn run_as_admin(owner: HWND, program: &Path, params: &str) -> Result<u32, String> {
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    let (verb, file, params) = (pc::wide("runas"), pc::wide_path(program), pc::wide(params));
    let dir = program.parent().map(pc::wide_path);
    // SAFETY: plain data; zero is its "nothing" for every field.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.hwnd = owner;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.lpDirectory = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
    info.nShow = SW_HIDE;
    // SAFETY: the texts end in zero and live through the call.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        // SAFETY: no arguments.
        let error = unsafe { GetLastError() };
        return Err(if error == ERROR_CANCELLED {
            "Você não aprovou o pedido de administrador do Windows: nada mudou.".into()
        } else {
            format!("O Windows não abriu o ajuste como administrador (erro {error}).")
        });
    }
    if info.hProcess.is_null() {
        return Err("O Windows não devolveu o ajuste aberto como administrador.".into());
    }
    let mut code = 1u32;
    // SAFETY: the process handle SEE_MASK_NOCLOSEPROCESS gave, closed here once.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(code)
}

/// What of the cache a wipe takes (the user, 06/12): its folders, never the rest of the folder chosen for it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wipe {
    Pipelines,
    Shaders,
    All,
}

impl Wipe {
    fn name(self) -> &'static str {
        match self {
            Wipe::Pipelines => "as pipelines",
            Wipe::Shaders => "os shaders",
            Wipe::All => "todo o cache (pipelines, shaders e imagens)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    All,
    Check,
    Install(Part),
    /// Part of the cache deleted.
    Wipe(Wipe),
    /// The title run once to make the pipelines its list names; it leaves at the menu.
    Preload,
    Play,
    /// The newest version (launcher, engine and settings) into a new folder.
    Setup,
    /// The folder to the newest version; also brings back an engine gone missing.
    Update,
    /// A mod of the Mods tab (its place in the catalogue): installed (or updated), or removed.
    Mod(u16, bool),
}

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::All => "Preparar tudo",
            Step::Check => "Verificar o PC",
            Step::Install(Part::Dlss) => "Instalar o DLSS",
            Step::Install(Part::Fsr) => "Instalar o FSR da AMD",
            Step::Install(Part::Mfg) => "Instalar o MFG Unlocker",
            Step::Install(Part::Shaders) => "Baixar os shaders de troca",
            Step::Install(Part::Heap) => "Memória de shaders da NVIDIA",
            Step::Install(Part::Steam) => "Adicionar à Steam",
            Step::Wipe(_) => "Apagar do cache",
            Step::Preload => "Preparar as pipelines",
            Step::Play => "Jogar",
            Step::Setup => "Instalar o WelcomeToVice",
            Step::Update => "Atualizar",
            Step::Mod(_, true) => "Instalar um mod",
            Step::Mod(_, false) => "Remover um mod",
        }
    }
}

/// What a finished step leaves to be remembered.
#[derive(Default)]
pub struct Done {
    pub sdk: Option<PathBuf>,
    pub warmed: Option<String>,
    /// Part of the cache deleted: what was made for it is to be made again.
    pub wiped: Option<Wipe>,
    /// The project's folder, newly installed.
    pub root: Option<PathBuf>,
    /// The launcher to open in place of this one, and what it is told.
    pub relaunch: Option<(PathBuf, Vec<String>)>,
    /// A game was played to its end (Steam's `--jogar` closes the launcher then).
    pub played: bool,
}

pub struct Worker {
    pub ctx: Ctx,
    pub shared: Arc<Shared>,
    pub done: Done,
}

impl Worker {
    pub(crate) fn say(&self, kind: Kind, text: impl Into<String>) {
        self.shared.say(kind, text);
    }
    pub(crate) fn bad(&self, text: impl Into<String>) -> bool {
        self.say(Kind::Bad, text);
        false
    }

    pub fn step(&mut self, step: Step) -> bool {
        if self.shared.stopped.load(SeqCst) {
            return false;
        }
        self.say(Kind::Head, step.name());
        *lock(&self.shared.task) = Some((step.name().into(), Instant::now(), true));
        match step {
            Step::All => self.all(),
            Step::Check => self.check(),
            Step::Install(Part::Dlss) => self.dlss(),
            Step::Install(Part::Fsr) => self.fsr(),
            Step::Install(Part::Mfg) => self.mfg(),
            Step::Install(Part::Shaders) => {
                if self.ctx.shaders_there() {
                    self.say(Kind::Good, "Os shaders de troca do motor já estão prontos.");
                    return true;
                }
                self.larp_shaders()
            }
            Step::Install(Part::Heap) => self.heap(),
            Step::Install(Part::Steam) => self.steam(),
            Step::Wipe(what) => self.wipe(what),
            Step::Preload => self.preload(),
            Step::Play => self.play(),
            Step::Setup => self.setup(),
            Step::Update => self.update(),
            Step::Mod(at, true) => self.mod_install(at),
            Step::Mod(at, false) => self.mod_remove(at),
        }
    }

    fn all(&mut self) -> bool {
        if !self.step(Step::Check) || !self.ready() {
            return false;
        }
        if !self.built() {
            return false;
        }
        // (Asked before the first game only; afterwards it is there or was not wanted.)
        if self.ctx.card.rtx() && self.ctx.sdk.is_none() && !self.ctx.known() {
            self.step(Step::Install(Part::Dlss));
        }
        self.heap_if_needed();
        if !self.larp_shaders() {
            return false;
        }
        if self.ctx.known() && self.ctx.warm_ready() {
            self.say(Kind::Good, "Pipelines: já prontas para este driver e este motor.");
        } else if self.ctx.known() && !self.step(Step::Preload) {
            return false;
        }
        let first = if self.ctx.known() { "" } else { " É a primeira partida: ela é lenta e serve para anotar as pipelines." };
        self.say(Kind::Good, "Tudo preparado.");
        if self.shared.ask(&format!("Tudo preparado.{first}\n\nAbrir o jogo agora?")) {
            return self.step(Step::Play);
        }
        true
    }

    /// What the title needs, said one by one; whether all of it is there.
    fn check(&mut self) -> bool {
        let card = self.ctx.card.clone();
        let family = card.family();
        let family = if family.is_empty() { String::new() } else { format!(", {family}") };
        self.say(Kind::Plain, format!("Placa: {}{family} (driver {})", card.name, card.driver));
        let mut fine = true;
        let build = pc::windows_build();
        if build >= MIN_BUILD {
            self.say(Kind::Good, format!("Windows {} de 64 bits (build {build}).", if build >= 22000 { 11 } else { 10 }));
        } else {
            fine = self.bad(format!("Windows antigo (build {build}): o jogo pede o Windows 10 2004 ou mais novo, ou o 11."));
        }
        let level = pc::dx12();
        *lock(&self.shared.dx12) = Some(level);
        match level {
            Some(l @ ("12_2" | "12_1")) => self.say(Kind::Good, format!("DirectX 12, nível {l}.")),
            Some(l) => self.say(Kind::Warn, format!("DirectX 12 só no nível {l}: o jogo pode não abrir nesta placa.")),
            None => fine = self.bad("A placa (ou o driver dela) não tem DirectX 12: o jogo não abre."),
        }
        if self.ctx.engine_ready() {
            self.say(Kind::Good, format!("Motor: {}", self.ctx.engine().display()));
        } else {
            fine = self.bad("Falta o motor (a pasta motor do WelcomeToVice). Use Atualizar, em Início, para baixá-lo de novo.");
        }
        if self.ctx.shaders_there() {
            self.say(Kind::Good, "Shaders de troca do motor: prontos.");
        } else if let Some(want) = self.ctx.larp_shaders() {
            self.say(
                Kind::Plain,
                format!("Shaders de troca do motor: faltam; Jogar e Preparar baixam do GitHub do {} ({}).", want.origin(), mb(want.size)),
            );
        } else {
            fine = self.bad("Faltam os shaders de troca do motor (motor\\shader-replace): sem eles o jogo não abre. Use Atualizar.");
        }
        if card.rtx() {
            match &self.ctx.sdk {
                Some(dir) => self.say(Kind::Good, format!("DLSS instalado em {}.", dir.display())),
                None => self.say(Kind::Plain, "DLSS não instalado (opcional; página Para jogar)."),
            }
        }
        let (ram, commit) = pc::memory();
        self.say(Kind::Plain, format!("Memória: {ram:.0} GB de RAM, {commit:.0} GB com o arquivo de paginação."));
        if commit < COMMIT {
            self.say(Kind::Warn, "Aumente o arquivo de paginação do Windows (página Para jogar): o jogo chega a reservar 40 GB.");
        }
        for (what, dir) in [("cache", &self.ctx.cache), ("saves", &self.ctx.data)] {
            if let Some(free) = pc::free_gb(dir).filter(|f| *f < 30.0) {
                self.shared.say(Kind::Warn, format!("Só {free:.0} GB livres no disco da pasta de {what}."));
            }
        }
        // SAFETY: the call takes nothing.
        if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0 {
            self.say(Kind::Warn, "Aberto como administrador: o driver guarda o cache noutro lugar. Abra normalmente.");
        }
        fine
    }

    /// NVIDIA's Streamline SDK, from NVIDIA to the player's own folder, once the player said yes.
    fn dlss(&mut self) -> bool {
        if !self.ctx.card.rtx() {
            return self.bad("O DLSS é só para placas NVIDIA RTX.");
        }
        let dir = self.ctx.state_dir.join("streamline-2.14.16");
        if !whole(&dir) {
            if !self.shared.ask(&format!(
                "Instalar o DLSS (NVIDIA Streamline 2.14.16)?\n\nSão {} MB, baixados do GitHub da própria NVIDIA:\n\
                 github.com/NVIDIA-RTX/Streamline\n\nFicam em {}\n\nO DLSS é da NVIDIA e tem licença própria, que vem \
                 junto com ele: ao instalar, você concorda com ela.",
                SDK_SIZE >> 20,
                dir.display()
            )) {
                self.say(Kind::Dim, "DLSS não instalado. Dá para instalar depois, na página Para jogar.");
                return false;
            }
            match self.fetch_sdk(&dir) {
                Ok(()) => {}
                Err(_) if self.shared.stopped.load(SeqCst) => {
                    return self.bad("Parado. Se o download começou, da próxima vez continua de onde parou.");
                }
                Err(why) => return self.bad(format!("{why} Nada foi instalado.")),
            }
        }
        let x64 = dir.join(r"bin\x64");
        self.ctx.sdk = Some(x64.clone());
        self.ctx.settle();
        self.done.sdk = Some(x64);
        self.say(Kind::Good, "DLSS instalado. Liga e desliga em Jogar, e vale na próxima vez que abrir o jogo.");
        true
    }

    /// AMD's FidelityFX for the PC (FSR SDK 2.4.0): its two signed libraries and its licence, from AMD's own
    /// repository, checked, beside the engine's executable, where the engine looks for them (`fsr.rs`).
    fn fsr(&mut self) -> bool {
        if self.ctx.card.nvidia {
            return self.bad("O FSR da AMD é para placas que não são NVIDIA: nesta, quem aumenta a imagem é o DLSS.");
        }
        if !self.free() {
            return false;
        }
        let motor = self.ctx.root.join("motor");
        if !self.shared.ask(&format!(
            "Instalar o FSR da AMD (FidelityFX SDK 2.4.0)?\n\nSão {} MB, baixados do GitHub da própria AMD:\n\
             github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK\n\nFicam em {}\n\nO FidelityFX é da AMD e tem licença \
             própria, que vem junto com ele: ao instalar, você concorda com ela.",
            FFX_FILES.iter().map(|f| f.2).sum::<u64>() >> 20,
            motor.display()
        )) {
            self.say(Kind::Dim, "FSR não instalado. Dá para instalar depois, na página Para jogar.");
            return false;
        }
        for (name, from, size, sha) in FFX_FILES {
            let as_ = if name == "license.md" { "LICENCA-AMD-FidelityFX.md" } else { name };
            if let Err(why) = self.fetch_checked(from, &motor.join(as_), size, sha) {
                return self.bad(format!("{why} O FSR não ficou instalado."));
            }
        }
        self.say(Kind::Good, "FSR da AMD instalado ao lado do motor. Vale na próxima vez que abrir o jogo.");
        true
    }

    /// The MFG Unlocker (github.com/dashdogy/MFG-Unlocker, MIT) into the launcher's `mods`: the author's release,
    /// checked against the SHA-256 the release gives, and its licence. Turned on in the page Imagem.
    fn mfg(&mut self) -> bool {
        if !self.ctx.card.rtx() {
            return self.bad("O MFG Unlocker é só para placas NVIDIA RTX.");
        }
        let mods = self.ctx.state_dir.join("mods");
        if !self.shared.ask(&format!(
            "Baixar o MFG Unlocker {MFG_VERSION}?\n\nÉ um mod de terceiros (licença MIT, de github.com/dashdogy/MFG-Unlocker) \
             que libera a geração de vários quadros nas RTX antes da série 50. Não é da NVIDIA nem do WelcomeToVice: \
             use por sua conta.\n\nSão {} MB, conferidos pela soma que o autor publica. Ficam em {}\n\nDepois, ligue-o na \
             página Imagem.",
            MFG_ZIP.2 >> 20,
            mods.display()
        )) {
            self.say(Kind::Dim, "MFG Unlocker não baixado.");
            return false;
        }
        let zip = mods.join(MFG_ZIP.0);
        let fetched = self.fetch_checked(MFG_ZIP.1, &zip, MFG_ZIP.2, MFG_ZIP.3).and_then(|()| {
            self.fetch_checked(MFG_LICENSE.0, &mods.join("LICENCA-MFG-Unlocker.txt"), MFG_LICENSE.1, MFG_LICENSE.2)
        });
        if let Err(why) = fetched {
            return self.bad(format!("{why} O MFG Unlocker não foi baixado."));
        }
        let (from, to) = (zip.display().to_string(), mods.display().to_string());
        let dll = mods.join(settings::MFG_FILE);
        let _ = std::fs::remove_file(&dll);
        if !self.run(&pc::system("tar.exe"), &["-xf", &from, "-C", &to, settings::MFG_FILE], &BTreeMap::new())
            || pc::sha256(&dll).ok().as_deref() != Some(MFG_DLL_SHA256)
        {
            let _ = std::fs::remove_file(&dll);
            return self.bad("O DLL tirado do arquivo não é o da versão: foi apagado.");
        }
        let _ = std::fs::remove_file(&zip);
        self.say(Kind::Good, "MFG Unlocker baixado. Ligue-o na página Imagem; vale na próxima vez que abrir o jogo.");
        true
    }

    /// larp's replacement shaders into `motor\shader-replace`, when the engine's note names them and they are not
    /// there: the package of that larp release, from larp's own GitHub, checked by its SHA-256 and kept only until
    /// the folder is out of it; the folder is checked by the set of its files before it takes the old one's place.
    fn larp_shaders(&mut self) -> bool {
        if self.ctx.shaders_there() {
            return true;
        }
        let Some(want) = self.ctx.larp_shaders() else {
            return self.bad("Faltam os shaders de troca do motor (motor\\shader-replace): sem eles o jogo não abre. Use Atualizar, em Início.");
        };
        if !self.free() {
            return false;
        }
        let motor = self.ctx.root.join(ENGINE_DIR);
        let zip = self.ctx.state_dir.join("baixando").join(want.file());
        self.say(Kind::Plain, format!("Baixando os shaders de troca do motor ({}), do GitHub do próprio {}: {}", mb(want.size), want.origin(), want.url));
        self.say(Kind::Dim, format!("São do {} (GPL-3.0) e feitos a partir de programas do jogo: por isso o WelcomeToVice não os distribui.", want.origin()));
        if let Err(why) = self.fetch_checked(&want.url, &zip, want.size, &want.sha256) {
            return self.bad(format!("{why} Sem esses shaders o jogo não abre."));
        }
        // (Taken out beside the engine, so that putting them in place is a rename on the same disk.)
        let out = motor.join("shader-replace.novo");
        let _ = std::fs::remove_dir_all(&out);
        if let Err(e) = std::fs::create_dir_all(&out) {
            return self.bad(format!("Não consegui criar {}: {e}.", out.display()));
        }
        let (from, to) = (zip.display().to_string(), out.display().to_string());
        let got = out.join(want.inside.replace('/', "\\"));
        let taken = self.run(&pc::system("tar.exe"), &["-xf", &from, "-C", &to, &want.inside], &BTreeMap::new());
        let set = if taken { folder_set(&got) } else { None };
        let Some((count, _)) = set.filter(|s| s.1 == want.set) else {
            let _ = std::fs::remove_dir_all(&out);
            let _ = std::fs::remove_file(&zip);
            return self.bad("A pasta tirada do pacote baixado não é a esperada: foi apagada e nada mudou.");
        };
        let dir = motor.join(SHADERS_DIR);
        let old = motor.join("shader-replace.antes");
        let _ = std::fs::remove_dir_all(&old);
        if dir.exists() {
            if let Err(e) = std::fs::rename(&dir, &old) {
                let _ = std::fs::remove_dir_all(&out);
                return self.bad(format!("Não consegui tirar os shaders de antes do lugar ({e}): o jogo está aberto?"));
            }
        }
        if let Err(e) = std::fs::rename(&got, &dir) {
            let _ = std::fs::rename(&old, &dir);
            let _ = std::fs::remove_dir_all(&out);
            return self.bad(format!("Não consegui pôr os shaders no lugar: {e}."));
        }
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_dir_all(&out);
        let _ = std::fs::remove_file(&zip);
        if let Err(e) = std::fs::write(motor.join(SHADERS_MARK), format!("{}\r\n{}\r\n", want.sha256, want.url)) {
            return self.bad(format!("Não consegui anotar de onde vieram os shaders: {e}."));
        }
        self.say(Kind::Good, format!("Shaders de troca do motor prontos: {count} arquivos, conferidos, de {}.", want.file()));
        true
    }

    /// Part of the cache deleted, asked first: the game makes it again as it plays (with hitches the first times), and
    /// Preparar makes it beforehand.
    fn wipe(&mut self, what: Wipe) -> bool {
        if !self.free() {
            return false;
        }
        let dirs: Vec<PathBuf> = self.wipe_dirs(what).into_iter().filter(|d| d.is_dir()).collect();
        if dirs.is_empty() {
            self.say(Kind::Dim, format!("Não há {} em {}: nada a apagar.", what.name(), self.ctx.cache.display()));
            return true;
        }
        let bytes: u64 = dirs.iter().map(|d| folder_bytes(d)).sum();
        let list: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        if !self.shared.ask(&format!(
            "Apagar {}?\n\n{:.1} GB em:\n{}\n\nNão dá para desfazer. O jogo refaz aos poucos, com engasgos nas primeiras \
             partidas; a página Preparar refaz antes.",
            what.name(),
            bytes as f64 / f64::from(1u32 << 30),
            list.join("\n")
        )) {
            self.say(Kind::Dim, "Nada foi apagado.");
            return false;
        }
        for d in &dirs {
            if let Err(e) = std::fs::remove_dir_all(d) {
                return self.bad(format!("Não consegui apagar {}: {e}. O jogo está aberto?", d.display()));
            }
        }
        self.done.wiped = Some(what);
        self.say(Kind::Good, format!("Apagado: {} ({:.1} GB).", what.name(), bytes as f64 / f64::from(1u32 << 30)));
        true
    }

    /// A file from `from` into `to`, through `to`.parte, kept only if it has `size` bytes and the SHA-256 `sha`.
    fn fetch_checked(&self, from: &str, to: &Path, size: u64, sha: &str) -> Result<(), String> {
        let failed = |what: &Path, e: std::io::Error| format!("Não consegui gravar {}: {e}.", what.display());
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| failed(dir, e))?;
        }
        if pc::file_size(to) == size && pc::sha256(to).ok().as_deref() == Some(sha) {
            return Ok(());
        }
        let part = to.with_extension("parte");
        let _ = std::fs::remove_file(&part);
        let target = part.display().to_string();
        let args = ["-fL", "--proto", "=https", "-sS", "--retry", "3", "-o", &target, from];
        if !self.run_seen(&pc::system("curl.exe"), &args, &BTreeMap::new(), Some((&part, size))) {
            let _ = std::fs::remove_file(&part);
            return Err("Não baixou. Tente de novo.".into());
        }
        if pc::file_size(&part) != size || pc::sha256(&part).ok().as_deref() != Some(sha) {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{} não veio como devia (o SHA-256 não confere) e foi apagado.", from));
        }
        std::fs::rename(&part, to).map_err(|e| failed(to, e))
    }

    /// The SDK into `dir`: its archive, checked, then what is needed of it.
    fn fetch_sdk(&self, dir: &Path) -> Result<(), String> {
        let state = &self.ctx.state_dir;
        let failed = |what: &Path, e: std::io::Error| format!("Não consegui gravar {}: {e}.", what.display());
        std::fs::create_dir_all(state).map_err(|e| failed(state, e))?;
        if pc::free_gb(state).is_some_and(|f| f < 1.0) {
            return Err("Falta 1 GB livre no disco.".into());
        }
        let zip = state.join("streamline-sdk-v2.14.16.zip");
        if pc::file_size(&zip) != SDK_SIZE {
            // (What came before a stop is kept, and the rest asked for.)
            let part = zip.with_extension("zip.parte");
            if pc::file_size(&part) != SDK_SIZE {
                let (to, from) = (part.display().to_string(), sdk_from());
                let only = if cfg!(debug_assertions) { "=http,https" } else { "=https" };
                let args = ["-fL", "--proto", only, "-sS", "--retry", "3", "-C", "-", "-o", &to, &from];
                if !self.run_seen(&pc::system("curl.exe"), &args, &BTreeMap::new(), Some((&part, SDK_SIZE))) {
                    return Err("Não baixou. Tente de novo: continua de onde parou.".into());
                }
            }
            std::fs::rename(&part, &zip).map_err(|e| failed(&zip, e))?;
        }
        self.say(Kind::Plain, "Conferindo o arquivo...");
        if pc::sha256(&zip).ok().as_deref() != Some(SDK_SHA256) {
            let _ = std::fs::remove_file(&zip);
            return Err("O arquivo não é o da NVIDIA ou veio quebrado, e foi apagado. Tente de novo.".into());
        }
        self.say(Kind::Good, "É o arquivo da NVIDIA, inteiro (SHA-256 confere).");
        let new = dir.with_extension("novo");
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new).map_err(|e| failed(&new, e))?;
        let (from, to) = (zip.display().to_string(), new.display().to_string());
        let mut args = vec!["-xf", from.as_str(), "-C", to.as_str()];
        args.extend(SDK_FILES);
        if !self.run(&pc::system("tar.exe"), &args, &BTreeMap::new()) || !whole(&new) {
            return Err("Não extraiu tudo.".into());
        }
        let _ = std::fs::remove_dir_all(dir);
        std::fs::rename(&new, dir).map_err(|e| failed(dir, e))?;
        let _ = std::fs::remove_file(&zip);
        Ok(())
    }

    /// Whether the folders are there; says what is not.
    fn ready(&self) -> bool {
        let c = &self.ctx;
        if let Some(why) = c.settings_missing() {
            return self.bad(why);
        }
        if c.game.as_os_str().is_empty() || !c.game.is_dir() {
            return self.bad("Falta dizer onde está a sua cópia do jogo (Pastas).");
        }
        if !c.exe.is_file() {
            return self.bad("Falta escolher o executável do jogo (Pastas).");
        }
        for dir in [&c.cache, &c.data] {
            if inside(dir, &c.root) {
                return self.bad(format!("{} fica dentro da pasta do projeto; escolha outra (Pastas).", dir.display()));
            }
        }
        true
    }
    fn built(&self) -> bool {
        self.ctx.engine_ready()
            || self.bad("Falta o motor (d3d12_xs.dll, na pasta motor). Use Atualizar, em Início, para baixá-lo de novo.")
    }
    fn free(&self) -> bool {
        let now = pc::running(&RUNNING);
        now.is_empty() || self.bad(format!("O jogo está aberto ({}): feche antes. Um de cada vez.", now.join(", ")))
    }

    fn play(&mut self) -> bool {
        if !self.ready() || !self.built() || !self.free() {
            return false;
        }
        self.heap_if_needed();
        self.larp_shaders() && self.play_native()
    }

    /// NVIDIA's shader heap for `GTAVI.exe` at [`HEAP_MB`], if it is not (asked before Preparar tudo and Jogar: a
    /// refusal leaves the title to open as it is).
    fn heap_if_needed(&mut self) {
        if !self.ctx.card.nvidia || !self.ctx.engine_ready() {
            return;
        }
        if self.shared.look_heap(&self.ctx.engine()).is_some_and(|mb| mb >= HEAP_MB) {
            return;
        }
        if !self.step(Step::Install(Part::Heap)) && !self.shared.stopped.load(SeqCst) {
            self.say(Kind::Warn, "O jogo abre assim mesmo, com a memória de shaders do driver (pode cair com \"Device Lost\").");
        }
        *lock(&self.shared.task) = Some((Step::Play.name().into(), Instant::now(), true));
    }

    /// NVIDIA's shader heap for `GTAVI.exe` set to [`HEAP_MB`] by the engine's `nv-profile`, as Administrator.
    fn heap(&mut self) -> bool {
        if !self.ctx.card.nvidia {
            self.say(Kind::Good, "A placa não é da NVIDIA: não há memória de shaders a ajustar.");
            return true;
        }
        if !self.built() {
            return false;
        }
        let engine = self.ctx.engine();
        match self.shared.look_heap(&engine) {
            Some(mb) if mb >= HEAP_MB => {
                self.say(Kind::Good, format!("Memória de shaders da NVIDIA: já em {mb} MiB para o {}.", gtavi::NAME));
                return true;
            }
            Some(mb) => self.say(Kind::Plain, format!("Memória de shaders da NVIDIA para o {}: {mb} MiB. O jogo pede {HEAP_MB} MiB.", gtavi::NAME)),
            None => return self.bad("Não consegui ler a memória de shaders do driver da NVIDIA (o driver respondeu ao motor?)."),
        }
        let log = tool_log("nv-ajuste");
        let params = tool_line(&engine, &log, &format!("nv-profile --mb {HEAP_MB} --exe {}", gtavi::NAME));
        if pc::testing() {
            self.say(Kind::Dim, format!("(teste) não pedi administrador: rundll32 {params}"));
            return false;
        }
        self.say(Kind::Plain, "O Windows vai pedir permissão de administrador: o driver da NVIDIA só grava os perfis assim.");
        let done = run_as_admin(self.shared.hwnd(), &rundll32(), &params);
        let _ = std::fs::remove_file(&log);
        match done {
            Err(why) => return self.bad(why),
            Ok(0) => {}
            Ok(code) => return self.bad(format!("O ajuste da memória de shaders não deu certo (código {code}).")),
        }
        match self.shared.look_heap(&engine) {
            Some(mb) if mb >= HEAP_MB => {
                self.say(Kind::Good, format!("Memória de shaders da NVIDIA em {mb} MiB para o {}. Vale a partir da próxima vez que o jogo abrir.", gtavi::NAME));
                true
            }
            Some(mb) => self.bad(format!("O driver ainda diz {mb} MiB para o {}.", gtavi::NAME)),
            None => self.bad("Não consegui ler a memória de shaders depois do ajuste."),
        }
    }

    /// The launcher in each Steam account's library (Steam closed), started by it with `--jogar`.
    fn steam(&mut self) -> bool {
        let exe = self.ctx.root.join("WelcomeToVice.exe");
        if !exe.is_file() {
            return self.bad(format!("Falta {}.", exe.display()));
        }
        if pc::testing() {
            self.say(Kind::Dim, format!("(teste) não mexi na Steam: {} {}", exe.display(), crate::steam::PLAY));
            return false;
        }
        match crate::steam::add(&exe) {
            Err(why) => self.bad(why),
            Ok(0) => {
                self.say(Kind::Good, "Já está na biblioteca da Steam.");
                true
            }
            Ok(n) => {
                let who = if n == 1 { "na sua conta".to_owned() } else { format!("nas {n} contas deste PC") };
                self.say(
                    Kind::Good,
                    format!(
                        "Adicionado à Steam {who}, como \"{}\" (jogo não-Steam). Abra a Steam: ele está na biblioteca e abre o jogo direto, com o overlay da Steam.",
                        crate::steam::NAME
                    ),
                );
                true
            }
        }
    }

    /// The folders a wipe takes. The new base's cache is in `nucleo`; its pipelines are only what was made, the list
    /// of what the title asked for stays (Preparar makes it all again from it).
    fn wipe_dirs(&self, what: Wipe) -> Vec<PathBuf> {
        let core = self.ctx.cache.join("nucleo");
        match what {
            Wipe::Pipelines => std::fs::read_dir(core.join("pipelines"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("blobs")))
                .collect(),
            Wipe::Shaders => vec![core.join("shaders")],
            Wipe::All => ["pipelines", "shaders", "images"].iter().map(|f| core.join(f)).collect(),
        }
    }

    /// `GTAVI.exe` beside the engine, copied from the player's copy if it is not there or the copy changed, and
    /// `nativo.ini` written beside it; where it is.
    fn native_ready(&self, all: &BTreeMap<String, String>) -> Option<PathBuf> {
        let dir = self.ctx.root.join(ENGINE_DIR);
        if !gtavi::up_to_date(&self.ctx.exe, &dir) {
            self.say(Kind::Plain, "Copiando o programa do jogo para a pasta do motor (GTAVI.exe, sem mudar nada nele). Uns segundos...");
            match gtavi::make(&self.ctx.exe, &dir) {
                Ok(()) => self.say(Kind::Good, "GTAVI.exe pronto: o Windows abre o jogo direto, com as DLLs do motor ao lado."),
                Err(e) => {
                    self.bad(format!("Não consegui fazer o GTAVI.exe. {e}"));
                    return None;
                }
            }
        }
        let ini = dir.join(NATIVE_INI);
        if let Err(e) = std::fs::write(&ini, native_ini(&self.ctx, all)) {
            self.bad(format!("Não consegui gravar {}: {e}.", ini.display()));
            return None;
        }
        Some(dir.join(gtavi::NAME))
    }

    /// The title's own program, copied as `GTAVI.exe`. The pipelines, when there is a new driver or engine, are
    /// made before with the bar here (if the player leaves that on), not in the title.
    fn play_native(&mut self) -> bool {
        if !self.ctx.known() {
            self.say(Kind::Warn, "Primeira partida: a abertura demora (o jogo cria as pipelines do menu). Jogue alguns minutos e feche.");
        } else if !self.ctx.warm_ready() {
            if !self.ctx.auto_warm {
                self.say(Kind::Warn, "Há pipelines a preparar (driver ou motor novo): sem a barra, o jogo prepara na abertura.");
            } else if !self.step(Step::Preload) {
                if self.shared.stopped.load(SeqCst) {
                    return false;
                }
                self.say(Kind::Warn, "O preparo não terminou: o jogo abre assim mesmo e prepara o que faltar na abertura.");
            }
            *lock(&self.shared.task) = Some((Step::Play.name().into(), Instant::now(), true));
        }
        let all = self.ctx.play_env();
        let Some(gtavi) = self.native_ready(&all) else { return false };
        if pc::testing() {
            self.say(Kind::Dim, format!("(teste) {} e {NATIVE_INI} prontos; o jogo não foi aberto.", gtavi.display()));
            return false;
        }
        let logs = self.ctx.state_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs);
        let file = logs.join(format!("jogar_{}.log", pc::stamp()));
        let Ok(out) = std::fs::File::create(&file) else { return self.bad(format!("Não consegui criar {}.", file.display())) };
        self.say(Kind::Dim, format!("> {} (o que ele lê: {NATIVE_INI}, ao lado)", gtavi.display()));
        self.say(Kind::Dim, format!("O log desta partida: {}", file.display()));
        // This game in the diary: its name for the engine, and beside it what the launcher knows of it.
        let id = crate::diario::new_id();
        let mut context: BTreeMap<String, String> = all
            .iter()
            .filter(|(k, _)| k.starts_with("VICTORY_") && !k.ends_with("_DIR") && !k.ends_with("_FILE"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let note = settings::engine_note(&self.ctx.root);
        context.insert("motor".into(), note.get("dll_sha256").cloned().unwrap_or_else(|| pc::file_size(&self.ctx.engine()).to_string()));
        context.insert("driver".into(), self.ctx.card.driver.clone());
        context.insert("launcher".into(), env!("CARGO_PKG_VERSION").into());
        if let Err(e) = crate::diario::write_context(&id, &context) {
            self.say(Kind::Dim, format!("(O diário não anotou esta partida: {e}.)"));
        }
        let mut all = all;
        all.insert("WTV_DIARIO_ID".into(), id);
        // (Not in a job: closing the launcher leaves the title alone.)
        let mut command = self.command(&gtavi, &[], &all);
        let began = Instant::now();
        *lock(&self.shared.task) = Some(("Jogando".into(), began, false));
        let status = match out.try_clone() {
            Ok(copy) => command.stdout(out).stderr(copy).stdin(Stdio::null()).status(),
            Err(e) => Err(e),
        };
        while status.is_ok() && !pc::running(&RUNNING).is_empty() {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        match status {
            Ok(s) if s.success() => self.say(Kind::Good, format!("O jogo fechou depois de {}.", took(began))),
            Ok(s) => self.say(
                Kind::Warn,
                format!("O jogo fechou com código {}. Veja o log desta partida e crashes.log, na pasta dos saves.", s.code().unwrap_or(-1)),
            ),
            Err(e) => return self.bad(format!("O jogo não abriu: {e}")),
        }
        true
    }

    /// The new base's pipelines: the title run once (`LARP_PRELOAD=1`) makes those its list names, keeps them and
    /// leaves at the menu, before any input. How far it is comes from a file it writes (`VICTORY_PREPARO`): "made of
    /// carrega|compila", then "pronto made".
    fn preload(&mut self) -> bool {
        if !self.ready() || !self.built() || !self.free() || !self.larp_shaders() {
            return false;
        }
        if !self.ctx.known() {
            self.say(Kind::Warn, "Ainda não há pipelines anotadas: jogue alguns minutos, feche o jogo e volte aqui.");
            return true;
        }
        if !self.ctx.prepares() {
            self.say(Kind::Good, "Este motor prepara as pipelines sozinho ao abrir o jogo: não há nada a fazer aqui.");
            return true;
        }
        let mut all = self.ctx.play_env();
        let Some(gtavi) = self.native_ready(&all) else { return false };
        if pc::testing() {
            self.say(Kind::Dim, format!("(teste) {} e {NATIVE_INI} prontos; o jogo não foi aberto.", gtavi.display()));
            return false;
        }
        let logs = self.ctx.state_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs);
        let file = logs.join(format!("preparar_{}.log", pc::stamp()));
        let Ok(out) = std::fs::File::create(&file) else { return self.bad(format!("Não consegui criar {}.", file.display())) };
        let prep = self.ctx.state_dir.join("preparo.txt");
        let _ = std::fs::remove_file(&prep);
        all.insert("LARP_PRELOAD".into(), "1".into());
        all.insert("VICTORY_PREPARO".into(), prep.display().to_string());
        self.say(
            Kind::Plain,
            "O jogo prepara as pipelines das suas partidas escondido, sem janela e sem ícone na barra de tarefas, e fecha sozinho. Dá para parar: o que ficou pronto fica.",
        );
        self.say(Kind::Dim, format!("O log do preparo: {}", file.display()));
        let spawned = match out.try_clone() {
            Ok(copy) => self.command(&gtavi, &[], &all).stdout(out).stderr(copy).stdin(Stdio::null()).spawn(),
            Err(e) => Err(e),
        };
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => return self.bad(format!("O jogo não abriu: {e}")),
        };
        let job = self.into_job(&child);
        let began = Instant::now();
        let mut phase = "";
        let status = loop {
            match child.try_wait() {
                Ok(None) => {}
                done => break done,
            }
            let text = std::fs::read_to_string(&prep).unwrap_or_default();
            let mut words = text.split_whitespace();
            // (A file read while it is written is cut short: only a whole line counts.)
            if let (Some(made), Some(of), Some(how @ ("carrega" | "compila"))) = (words.next(), words.next(), words.next())
                && let (Ok(made), Ok(of)) = (made.parse::<u64>(), of.parse::<u64>())
                && text.ends_with('\n')
            {
                *lock(&self.shared.progress) = Some((made, of.max(1)));
                if how != phase {
                    phase = if how == "carrega" { "carrega" } else { "compila" };
                    self.say(Kind::Plain, if how == "carrega" { "Carregando as já feitas..." } else { "Compilando as que faltam..." });
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        };
        self.out_of_job(job);
        *lock(&self.shared.progress) = None;
        let end = std::fs::read_to_string(&prep).unwrap_or_default();
        let _ = std::fs::remove_file(&prep);
        if self.shared.stopped.load(SeqCst) {
            return self.bad("Parado. Da próxima vez continua: o que ficou pronto fica.");
        }
        let code = status.ok().flatten().and_then(|s| s.code()).unwrap_or(-1);
        let Some(made) = end.trim().strip_prefix("pronto ") else {
            return self.bad(format!("O preparo não terminou (código {code}). Veja o log do preparo: {}", file.display()));
        };
        // (After the run: the key is of what is there now.)
        let key = self.ctx.warm_key();
        self.ctx.warmed.clone_from(&key);
        self.done.warmed = Some(key);
        self.say(Kind::Good, format!("Pipelines prontas: {made}, em {}.", took(began)));
        true
    }

    /// A job of this call's own for `child`, which `stop` ends with all it started; the child runs on alone if it
    /// cannot be put into it.
    fn into_job(&self, child: &std::process::Child) -> HANDLE {
        // SAFETY: the job is closed by `out_of_job`; the child's handle is alive while it is borrowed.
        let job = unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            );
            AssignProcessToJobObject(job, child.as_raw_handle());
            job
        };
        self.shared.job.store(job as isize, SeqCst);
        if self.shared.stopped.load(SeqCst) {
            self.shared.stop();
        }
        job
    }

    fn out_of_job(&self, job: HANDLE) {
        self.shared.job.store(0, SeqCst);
        // SAFETY: the handle `into_job` made, no longer in `shared`.
        unsafe { CloseHandle(job) };
    }

    /// The newest version on GitHub.
    fn latest(&self) -> Option<update::Release> {
        self.say(Kind::Plain, format!("Procurando a versão mais nova em github.com/{}...", update::REPO));
        let found = update::releases();
        lock(&self.shared.news).releases = Some(found.clone());
        match found {
            Ok(all) => match update::latest(&all) {
                Some(r) => Some(update::with_asset(r.clone())),
                None => {
                    self.bad("Ainda não há nenhuma versão publicada.");
                    None
                }
            },
            Err(e) => {
                self.bad(format!("Não consegui ver as versões no GitHub: {e}."));
                None
            }
        }
    }

    /// The version's package, from GitHub (or the test's folder), checked against the SHA-256 the version gives and
    /// unpacked in a folder of its own. Nothing of the title is in it: the engine, ready, and the project's settings.
    fn package(&self, rel: &update::Release) -> Option<PathBuf> {
        let Some(asset) = rel.engine.clone() else {
            self.bad(format!("A versão {} não traz o motor pronto ({}). Nada foi mudado.", rel.tag, update::PACKAGE));
            return None;
        };
        if asset.sha256.len() != 64 {
            self.bad("A versão não diz o SHA-256 do motor: sem conferir, nada é instalado.");
            return None;
        }
        let dir = self.ctx.state_dir.join("baixando");
        let (zip, out) = (dir.join(format!("{}.zip", rel.tag)), dir.join(&rel.tag));
        let _ = std::fs::remove_dir_all(&out);
        if let Err(e) = std::fs::create_dir_all(&out) {
            self.bad(format!("Não consegui criar {}: {e}.", out.display()));
            return None;
        }
        // (One downloaded before, whole, serves.)
        if pc::sha256(&zip).ok().as_deref() != Some(asset.sha256.as_str()) {
            self.say(Kind::Plain, format!("Baixando o motor da versão {}...", rel.tag));
            let part = zip.with_extension("zip.parte");
            let _ = std::fs::remove_file(&part);
            let _ = std::fs::remove_file(&zip);
            if !self.fetch(&asset, &part) || std::fs::rename(&part, &zip).is_err() {
                let _ = std::fs::remove_file(&part);
                self.bad("Não baixou. Veja a internet e tente de novo. Nada foi mudado.");
                return None;
            }
            self.say(Kind::Plain, "Conferindo o arquivo...");
            if pc::sha256(&zip).ok().as_deref() != Some(asset.sha256.as_str()) {
                let _ = std::fs::remove_file(&zip);
                self.bad("O arquivo baixado não é o da versão (o SHA-256 não confere): foi apagado. Nada foi mudado.");
                return None;
            }
        }
        self.say(Kind::Good, "É o pacote da versão, inteiro (SHA-256 confere).");
        let (zip_text, out_text) = (zip.display().to_string(), out.display().to_string());
        let unpacked = self.run(&pc::system("tar.exe"), &["-xf", &zip_text, "-C", &out_text], &BTreeMap::new());
        let _ = std::fs::remove_file(&zip);
        let whole = out.join(".victory-root").is_file()
            && out.join(ENGINE_DIR).join(ENGINE).is_file()
            && out.join(r"scripts\ajustes.cmd").is_file();
        if !unpacked || !whole {
            let _ = std::fs::remove_dir_all(&out);
            self.bad("O pacote não tem o que devia (o motor e os ajustes). Nada foi mudado.");
            return None;
        }
        Some(out)
    }

    /// The mod at `at` of the catalogue shown, and the engine's folder of mods; none (said why) if the title runs.
    fn mod_of(&self, at: u16) -> Option<(mods::Mod, PathBuf)> {
        let m = lock(&self.shared.mods).list.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.get(usize::from(at)).cloned());
        let Some(m) = m else {
            self.bad("Esse mod não está mais na lista: procure de novo.");
            return None;
        };
        if !pc::running(&RUNNING).is_empty() {
            self.bad("Feche o jogo antes de instalar ou remover mods: ele lê a pasta de mods só ao abrir.");
            return None;
        }
        let motor = self.ctx.root.join(ENGINE_DIR);
        if !motor.is_dir() {
            self.bad("O motor não está instalado: instale o WelcomeToVice primeiro.");
            return None;
        }
        Some((m, motor.join(mods::DIR)))
    }

    /// The files of a mod's list taken out of the mods folder, and the folders left empty by it.
    fn mod_take_out(&self, dir: &Path, files: &[String]) {
        for rel in files {
            let path = dir.join(rel);
            if path.is_file() && std::fs::remove_file(&path).is_err() {
                self.say(Kind::Warn, format!("Não consegui apagar {rel}."));
            }
            let mut up = path.parent();
            while let Some(d) = up.filter(|d| d.starts_with(dir) && *d != dir) {
                if std::fs::remove_dir(d).is_err() {
                    break;
                }
                up = d.parent();
            }
        }
    }

    /// A mod into `motor\mods`: its release's files from GitHub, each checked by its SHA-256; an archive taken out
    /// and the folder with its `.dll`/`.asi` put in as it is. Nothing of another mod or of the player's is written
    /// over; an older version of the same mod is taken out first.
    fn mod_install(&mut self, at: u16) -> bool {
        let Some((m, dir)) = self.mod_of(at) else { return false };
        let state = self.ctx.state_dir.clone();
        let work = mods::state(&state).join("baixando").join(&m.id);
        let _ = std::fs::remove_dir_all(&work);
        if let Err(e) = std::fs::create_dir_all(&work) {
            return self.bad(format!("Não consegui criar {}: {e}.", work.display()));
        }
        self.say(Kind::Dim, format!("{} {} ({}), de {}", m.name, m.version, m.author, m.page()));
        // (from, where in the mods folder)
        let mut put: Vec<(PathBuf, String)> = Vec::new();
        for file in &m.files {
            let to = work.join(&file.name);
            let asset = update::Asset { url: file.url.clone(), size: 0, sha256: file.sha256.clone() };
            if !self.fetch(&asset, &to) {
                return self.bad(format!("Não consegui baixar {}.", file.name));
            }
            if file.sha256.is_empty() {
                self.say(Kind::Warn, format!("O GitHub não deu o SHA-256 de {}: não deu para conferir o arquivo.", file.name));
            } else {
                match pc::sha256(&to) {
                    Ok(sum) if sum.eq_ignore_ascii_case(&file.sha256) => self.say(Kind::Good, format!("{}: o arquivo é o do autor (SHA-256 conferido).", file.name)),
                    _ => {
                        let _ = std::fs::remove_dir_all(&work);
                        return self.bad(format!("{} veio diferente do que o GitHub diz: nada foi instalado.", file.name));
                    }
                }
            }
            if file.loose() {
                put.push((to, file.name.clone()));
                continue;
            }
            let out = work.join("conteudo");
            let _ = std::fs::create_dir_all(&out);
            let (from, into) = (to.display().to_string(), out.display().to_string());
            if !self.run(&pc::system("tar.exe"), &["-xf", &from, "-C", &into], &BTreeMap::new()) {
                return self.bad(format!("Não consegui abrir {}.", file.name));
            }
            let paths: Vec<String> = update::list_files(&out).into_iter().map(|p| p.replace('\\', "/")).collect();
            let Some(chosen) = mods::from_archive(&paths) else {
                return self.bad(format!("{} não tem .dll nem .asi para a pasta de mods: este mod não se instala assim.", file.name));
            };
            put.extend(chosen.into_iter().map(|(inside, rel)| (out.join(inside.replace('/', "\\")), rel.replace('/', "\\"))));
        }
        if put.is_empty() {
            let _ = std::fs::remove_dir_all(&work);
            return self.bad("A release não tem nada para a pasta de mods.");
        }
        // Windows' antivirus takes a file it judges a threat as it is written: what it took is gone.
        if let Some((_, rel)) = put.iter().find(|(from, _)| std::fs::File::open(from).is_err()) {
            let _ = std::fs::remove_dir_all(&work);
            return self.antivirus(&m, rel);
        }
        let old = mods::read_manifest(&state, &m.id).map(|(_, f)| f).unwrap_or_default();
        for (_, rel) in &put {
            if let Some(other) = mods::owner_of(&state, rel, &m.id) {
                return self.bad(format!("{rel} já é do mod {other}: remova-o antes."));
            }
            if dir.join(rel).exists() && !old.iter().any(|f| f.eq_ignore_ascii_case(rel)) {
                return self.bad(format!("Já existe {rel} na pasta de mods (posto à mão?): tire-o antes."));
            }
        }
        if !old.is_empty() {
            self.say(Kind::Dim, "Tirando a versão anterior.");
            self.mod_take_out(&dir, &old);
        }
        let mut done: Vec<String> = Vec::new();
        for (from, rel) in &put {
            let to = dir.join(rel);
            let made = to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::copy(from, &to).map(|_| ()));
            if let Err(e) = made {
                self.mod_take_out(&dir, &done);
                return self.bad(format!("Não consegui pôr {rel}: {e}. Nada ficou instalado."));
            }
            done.push(rel.clone());
        }
        // (The antivirus looks at a file once it is closed: a moment for it, then each one read again.)
        std::thread::sleep(std::time::Duration::from_millis(2500));
        if let Some(rel) = done.iter().find(|rel| std::fs::File::open(dir.join(rel)).is_err()).cloned() {
            self.mod_take_out(&dir, &done);
            let _ = std::fs::remove_dir_all(&work);
            return self.antivirus(&m, &rel);
        }
        if let Err(e) = mods::write_manifest(&state, &m.id, &m.version, &done) {
            self.mod_take_out(&dir, &done);
            return self.bad(format!("Não consegui anotar o que foi posto: {e}. Nada ficou instalado."));
        }
        let _ = std::fs::remove_dir_all(&work);
        mods::unblock(&state, &m.id);
        {
            let mut c = lock(&self.shared.mods);
            (c.installed, c.blocked) = (mods::installed(&state), mods::blocked(&state));
        }
        self.say(Kind::Good, format!("{} instalado ({} arquivos em {}). Ele carrega na próxima vez que o jogo abrir.", m.name, done.len(), dir.display()));
        true
    }

    /// A mod Windows' antivirus took a file of: noted, so its page says it, and nothing left in place.
    fn antivirus(&mut self, m: &mods::Mod, rel: &str) -> bool {
        let state = self.ctx.state_dir.clone();
        mods::block(&state, &m.id);
        lock(&self.shared.mods).blocked = mods::blocked(&state);
        self.bad(format!(
            "O antivírus do Windows apagou {rel} do mod {}: ele julgou o arquivo uma ameaça. Nada foi instalado. Pode ser vírus ou falso positivo; o launcher não mexe no antivírus.",
            m.name
        ))
    }

    /// A mod taken out of the mods folder: exactly what its list says.
    fn mod_remove(&mut self, at: u16) -> bool {
        let Some((m, dir)) = self.mod_of(at) else { return false };
        let state = self.ctx.state_dir.clone();
        let Some((_, files)) = mods::read_manifest(&state, &m.id) else {
            return self.bad(format!("{} não está instalado.", m.name));
        };
        self.mod_take_out(&dir, &files);
        mods::forget(&state, &m.id);
        lock(&self.shared.mods).installed = mods::installed(&state);
        self.say(Kind::Good, format!("{} removido.", m.name));
        true
    }

    /// A version's file into `to`: from GitHub, by Windows' own curl, or from the test's folder.
    fn fetch(&self, asset: &update::Asset, to: &Path) -> bool {
        if let Some(from) = update::test_file(&asset.url) {
            self.say(Kind::Dim, format!("(teste) copiando {}", from.display()));
            return std::fs::copy(&from, to).is_ok();
        }
        let to_text = to.display().to_string();
        let args = ["-fL", "--proto", "=https", "-sS", "--retry", "3", "-o", to_text.as_str(), asset.url.as_str()];
        let seen = (asset.size > 0).then_some((to, asset.size));
        self.run_seen(&pc::system("curl.exe"), &args, &BTreeMap::new(), seen)
    }

    /// The newest version into the folder chosen, with this launcher, shortcuts and an entry in Windows' list of
    /// programs.
    fn setup(&mut self) -> bool {
        let to = self.ctx.install_to.clone();
        if let Some(why) = update::cannot_install(&to) {
            return self.bad(why);
        }
        if let Some(free) = pc::free_gb(&to).filter(|f| *f < 1.0) {
            return self.bad(format!("Só {free:.1} GB livres nesse disco: o WelcomeToVice precisa de 1 GB."));
        }
        let Some(rel) = self.latest() else { return false };
        let Some(new) = self.package(&rel) else { return false };
        let files = update::list_files(&new);
        if let Err(e) = update::put_tree(&new, &to) {
            return self.bad(format!("Não consegui pôr os arquivos em {}: {e}.", to.display()));
        }
        let exe = to.join(update::EXE);
        // (This launcher first, so that the folder has one even offline; then the version's, if it is another: an
        // older launcher that installs a newer version must not stay in its place.)
        let me = std::env::current_exe();
        let same = me.as_ref().is_ok_and(|m| same_file(m, &exe));
        if !same {
            if let Err(e) = me.and_then(|me| std::fs::copy(me, &exe)) {
                return self.bad(format!("Não consegui pôr o launcher em {}: {e}.", exe.display()));
            }
        }
        self.new_launcher(&rel, &to);
        if let Err(e) = update::write_installed(&to, &rel.tag, &files) {
            return self.bad(format!("Não consegui anotar a versão: {e}."));
        }
        // (A test touches neither the player's shortcuts nor Windows' list.)
        if pc::testing() {
            self.say(Kind::Dim, "(teste) sem atalhos e sem entrada em Aplicativos.");
        } else {
            match update::shortcuts(&exe) {
                Ok(()) => self.say(Kind::Good, "Atalhos na Área de Trabalho e no Menu Iniciar."),
                Err(e) => self.say(Kind::Warn, format!("Sem atalhos ({e}): abra por {}.", exe.display())),
            }
            update::register(&to, &rel.tag);
        }
        update::note(&self.ctx.state_dir, &format!("instalada a versão {} em {}", rel.tag, to.display()));
        self.say(Kind::Good, format!("Instalado em {}. O launcher abre de lá agora.", to.display()));
        self.done.root = Some(to);
        self.done.relaunch = Some((exe, vec!["--instalado".into()]));
        true
    }

    /// The folder to the newest version: only the files that came with the one here change; what is changed or
    /// taken away is copied aside first; then the launcher itself, if the version has a new one, and it opens again.
    /// A folder whose engine went missing gets it again, even at the newest version.
    fn update(&mut self) -> bool {
        let root = self.ctx.root.clone();
        if root.join(".git").exists() {
            return self.bad("Esta pasta é um clone do git: atualize com git pull.");
        }
        if !self.free() {
            return false;
        }
        let Some(rel) = self.latest() else { return false };
        let before = update::installed(&root);
        let old = before.as_ref().map_or_else(|| "sem versão".to_owned(), |i| i.tag.clone());
        let missing = !self.ctx.engine_ready();
        if before.as_ref().is_some_and(|i| !update::newer(&rel.tag, &i.tag)) && !missing {
            self.say(Kind::Good, format!("Já está na versão mais nova ({old})."));
            return true;
        }
        if missing {
            self.say(Kind::Warn, "Falta o motor nesta pasta: ele vem de novo com a versão.");
        }
        if before.is_none() {
            self.say(Kind::Warn, "Esta pasta não diz a versão (foi baixada à mão): nada dela é apagado, só trocado.");
        }
        let Some(new) = self.package(&rel) else { return false };
        let keep = self.ctx.state_dir.join("atualizacoes").join(format!("antes_{}_{}", old.replace(' ', "-"), pc::stamp()));
        let applied = update::apply(&new, &root, before.as_ref().map(|i| i.files.as_slice()), &keep, &rel.tag);
        let _ = std::fs::remove_dir_all(&new);
        let done = match applied {
            Ok(d) => d,
            Err(e) => {
                return self.bad(format!(
                    "A atualização parou no meio: {e}. O que já tinha mudado está guardado em {}; tente de novo.",
                    keep.display()
                ));
            }
        };
        let kept = if done.kept > 0 { format!("; o de antes ficou em {}", keep.display()) } else { String::new() };
        self.say(Kind::Good, format!("{old} → {}: {} arquivos novos ou trocados, {} retirados{kept}.", rel.tag, done.changed, done.removed));
        if !pc::testing() {
            update::register(&root, &rel.tag);
        }
        update::note(&self.ctx.state_dir, &format!("{old} → {}: {} arquivos trocados, {} retirados", rel.tag, done.changed, done.removed));
        self.new_launcher(&rel, &root);
        let exe = root.join(update::EXE);
        let exe = if exe.is_file() { exe } else { std::env::current_exe().unwrap_or(exe) };
        if root.join("target").is_dir() {
            self.say(Kind::Dim, "A pasta target (o programa que as versões antigas compilavam) não é mais usada: pode apagá-la.");
        }
        self.say(Kind::Good, "Atualizado. O launcher abre de novo.");
        self.done.relaunch = Some((exe, vec!["--atualizado".into(), old]));
        true
    }

    /// The version's launcher into the folder, if it is another and GitHub vouches for it (SHA-256).
    fn new_launcher(&self, rel: &update::Release, root: &Path) {
        let Some(asset) = &rel.launcher else {
            self.say(Kind::Dim, "Esta versão não traz launcher novo.");
            return;
        };
        if asset.sha256.len() != 64 {
            self.say(Kind::Warn, "O GitHub não deu a soma do launcher novo: fica o de agora.");
            return;
        }
        let target = root.join(update::EXE);
        if pc::sha256(&target).ok().as_deref() == Some(asset.sha256.as_str()) {
            self.say(Kind::Dim, "O launcher já é o desta versão.");
            return;
        }
        let new = root.join("WelcomeToVice.exe.novo");
        let _ = std::fs::remove_file(&new);
        if !self.fetch(asset, &new) {
            let _ = std::fs::remove_file(&new);
            self.say(Kind::Warn, "O launcher novo não baixou: fica o de agora.");
            return;
        }
        if pc::sha256(&new).ok().as_deref() != Some(asset.sha256.as_str()) {
            let _ = std::fs::remove_file(&new);
            self.say(Kind::Warn, "O launcher baixado não é o que o GitHub diz: foi apagado, fica o de agora.");
            return;
        }
        // (A program that runs can be renamed, not deleted: the old one goes when the new opens.)
        let old = root.join("WelcomeToVice.exe.velho");
        let _ = std::fs::remove_file(&old);
        if target.is_file() && std::fs::rename(&target, &old).is_err() {
            let _ = std::fs::remove_file(&new);
            self.say(Kind::Warn, "Não consegui trocar o launcher: fica o de agora.");
            return;
        }
        if std::fs::rename(&new, &target).is_err() {
            let _ = std::fs::rename(&old, &target);
            self.say(Kind::Warn, "Não consegui trocar o launcher: fica o de agora.");
            return;
        }
        self.say(Kind::Good, "Launcher novo no lugar (SHA-256 confere).");
    }

    fn command(&self, program: &Path, args: &[&str], all: &BTreeMap<String, String>) -> Command {
        let mut c = Command::new(program);
        c.args(args);
        if self.ctx.root.is_dir() {
            c.current_dir(&self.ctx.root);
        }
        // (Other settings left over in the environment go; where files are is victory.toml's.)
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("VICTORY_") {
                c.env_remove(&name);
            }
        }
        c.envs(all).creation_flags(CREATE_NO_WINDOW);
        c
    }

    /// Runs a tool to its end, its lines into the log; whether it ended well.
    pub(crate) fn run(&self, program: &Path, args: &[&str], all: &BTreeMap<String, String>) -> bool {
        self.run_seen(program, args, all, None)
    }

    /// [`Self::run`], how far it is being the size of a file it writes.
    pub(crate) fn run_seen(&self, program: &Path, args: &[&str], all: &BTreeMap<String, String>, file: Option<(&Path, u64)>) -> bool {
        let shown = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.say(Kind::Dim, format!("> {shown} {}", args.join(" ")));
        let began = Instant::now();
        let spawned =
            self.command(program, args, all).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => return self.bad(format!("Não abriu: {e}")),
        };
        let job = self.into_job(&child);
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let over = AtomicBool::new(false);
        std::thread::scope(|s| {
            if let Some((file, whole)) = file {
                let over = &over;
                s.spawn(move || {
                    while !over.load(SeqCst) {
                        *lock(&self.shared.progress) = Some((pc::file_size(file), whole));
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                });
            }
            let readers = [out.map(|o| s.spawn(|| self.lines(o))), err.map(|e| s.spawn(|| self.lines(e)))];
            for r in readers.into_iter().flatten() {
                let _ = r.join();
            }
            over.store(true, SeqCst);
        });
        let status = child.wait();
        self.out_of_job(job);
        *lock(&self.shared.progress) = None;
        if self.shared.stopped.load(SeqCst) {
            return self.bad("Parado.");
        }
        let code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        self.say(Kind::Dim, format!("terminou em {}, código {code}", took(began)));
        code == 0
    }

    fn lines(&self, from: impl Read) {
        let mut from = BufReader::new(from);
        let mut bytes = Vec::new();
        while from.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
            let text = String::from_utf8_lossy(&bytes);
            let text = text.trim_end();
            if let Some(p) = progress(text) {
                *lock(&self.shared.progress) = Some(p);
            }
            if !text.is_empty() {
                self.say(Kind::Plain, text);
            }
            bytes.clear();
        }
    }
}

/// The console the title sees, always: the Series S (texture and memory settings of the smaller console).
pub const CONSOLE: &str = "series-s";

/// What `GTAVI.exe` reads beside it: the title's program, to run it, and the settings, so that `GTAVI.exe` opened by
/// itself plays as Jogar does (what the launcher gives at the start wins over the file). The console is always the
/// Series S (12/12): fixed here, the engine's own option is not used and its menu shows it fixed.
fn native_ini(c: &Ctx, all: &BTreeMap<String, String>) -> String {
    let mut s = String::from("# Escrito pelo launcher do WelcomeToVice a cada partida: o GTAVI.exe lê este arquivo.\r\n");
    s += &format!("jogo={}\r\nconsole={CONSOLE}\r\nexecutar=1\r\n", c.exe.display());
    for (name, value) in all {
        let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let own = matches!(name.as_str(), "jogo" | "console" | "executar" | "registro");
        if plain && !own && !value.contains(['\r', '\n']) {
            s += &format!("{name}={}\r\n", value.trim());
        }
    }
    s
}

/// Where the SDK is asked for (a build for tests may be told another place; what comes is checked all the same).
fn sdk_from() -> String {
    let other = if cfg!(debug_assertions) { std::env::var("WTV_TESTE_SDK").ok() } else { None };
    other.unwrap_or_else(|| SDK_FROM.to_owned())
}

/// Whether all of the SDK that is needed is in `dir`.
fn whole(dir: &Path) -> bool {
    SDK_FILES.iter().all(|f| pc::file_size(&dir.join(f.replace('/', "\\"))) > 0)
}

/// `2000 of 3219, 61 s` is how far `victory warm` is; `...; 3219 to make, 10 processes` how far it has to go.
fn progress(line: &str) -> Option<(u64, u64)> {
    if let Some((before, _)) = line.split_once(" to make,") {
        return Some((0, before.rsplit(' ').next()?.parse().ok().filter(|n| *n > 0)?));
    }
    let (done, rest) = line.split_once(" of ")?;
    Some((done.trim().parse().ok()?, rest.split(',').next()?.parse().ok().filter(|n| *n > 0)?))
}

pub fn took(since: Instant) -> String {
    let s = since.elapsed().as_secs();
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

/// Whether `a` and `b` are the same file (the same path, whatever its case or slashes).
fn same_file(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    plain(a) == plain(b)
}

/// Whether `path` lies in `root`.
pub fn inside(path: &Path, root: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase() + "\\";
    plain(path).starts_with(&plain(root))
}

#[cfg(test)]
mod heap_tests {
    use super::*;

    /// The engine's `nv-profile` lines: the one of `GTAVI.exe`, set or the driver's own.
    #[test]
    fn the_heap_is_read_from_the_engines_lines() {
        let set = "larp.exe: profile \"Larp (shader heap)\", shader heap 2048 MiB (0x80000000)\nGTAVI.exe: profile \"Larp (shader heap)\", shader heap 2048 MiB (0x80000000)\n";
        assert_eq!(heap_in(set), Some(2048));
        let unset = "larp.exe: profile \"Larp (shader heap)\", shader heap 2048 MiB (0x80000000)\nGTAVI.exe: in no profile, shader heap not set (the driver's 512 MiB)\n";
        assert_eq!(heap_in(unset), Some(512));
        assert_eq!(heap_in("nvapi64.dll is not on this PC"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn larp_note(url: &str, inside: &str) -> BTreeMap<String, String> {
        [
            ("shaders_url", url),
            ("shaders_tamanho", "17741647"),
            ("shaders_sha256", "FF6B23208EA651117D78908FA6C2B6804B7BF2022FE4DE68CDCCBA21E6179ACA"),
            ("shaders_pasta", inside),
            ("shaders_conjunto", "1111111111111111111111111111111111111111111111111111111111111111"),
        ]
        .into_iter()
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
        .collect()
    }

    #[test]
    fn larps_shaders_come_only_from_larps_releases() {
        let good = "https://github.com/larpcity/larp/releases/download/v1.2.3/larp-v1.2.3-windows-UPDATE.zip";
        let want = LarpShaders::from_note(&larp_note(good, "/Larp/bin/shader-replace/")).unwrap();
        assert_eq!(want.inside, "Larp/bin/shader-replace");
        assert_eq!(want.sha256, "ff6b23208ea651117d78908fa6c2b6804b7bf2022fe4de68cdccba21e6179aca");
        assert_eq!(want.file(), "larp-v1.2.3-windows-UPDATE.zip");
        assert_eq!(want.origin(), "larp");
        // (1.0.5: VODKA's releases carry the engine's shaders too.)
        let vodka = LarpShaders::from_note(&larp_note("https://github.com/skuza-oss/vodka/releases/download/v0.7.6/vodka-win64.zip", "shader-replace")).unwrap();
        assert_eq!((vodka.origin(), vodka.file(), vodka.inside.as_str()), ("VODKA", "vodka-win64.zip", "shader-replace"));
        assert!(LarpShaders::from_note(&larp_note("https://github.com/someone/vodka/releases/download/v0.7.6/vodka-win64.zip", "shader-replace")).is_none());
        for url in [
            "https://github.com/other/larp/releases/download/v1.2.3/x.zip",
            "http://github.com/larpcity/larp/releases/download/v1.2.3/x.zip",
            "https://github.com/larpcity/larp/releases/download/v1.2.3/../x.zip",
            "https://github.com/larpcity/larp/releases/download/x.zip",
            "https://github.com/larpcity/larp/releases/download/v1.2.3/x.exe",
        ] {
            assert_eq!(LarpShaders::from_note(&larp_note(url, "Larp/bin/shader-replace")), None, "{url}");
        }
        for inside in ["", "Larp/../x", r"Larp\bin", "C:/x", "Larp//bin"] {
            assert_eq!(LarpShaders::from_note(&larp_note(good, inside)), None, "{inside}");
        }
        let mut short = larp_note(good, "Larp/bin/shader-replace");
        short.insert("shaders_conjunto".into(), "123".into());
        assert_eq!(LarpShaders::from_note(&short), None);
        short.remove("shaders_conjunto");
        assert_eq!(LarpShaders::from_note(&short), None);
    }

    #[test]
    fn a_folders_set_is_its_files_and_their_sums() {
        let dir = std::env::temp_dir().join(format!("wtv-conjunto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("b.dxil"), b"b").unwrap();
        std::fs::write(dir.join(r"sub\a.dxil"), b"a").unwrap();
        // "b.dxil <sha of b>\nsub/a.dxil <sha of a>\n", as the release's notes compute it.
        let (count, sum) = folder_set(&dir).unwrap();
        assert_eq!(count, 2);
        let a = "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb";
        let b = "3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d";
        let text = format!("b.dxil {b}\nsub/a.dxil {a}\n");
        assert_eq!(sum, pc::sha256_of(&mut text.as_bytes()).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_how_far_the_warm_is() {
        assert_eq!(progress("88598 pipelines known, 12 made before (ab), 0 bad; 3219 to make, 10 processes"), Some((0, 3219)));
        assert_eq!(progress("2000 of 3219, 61 s"), Some((2000, 3219)));
        assert_eq!(progress("1 of those that failed"), None);
        assert_eq!(progress("   Copiando victory"), None);
    }

    #[test]
    fn a_folder_beside_the_project_is_not_in_it() {
        assert!(inside(Path::new(r"C:\a\Repo\cache"), Path::new(r"c:\a\repo")));
        assert!(inside(Path::new(r"C:\a\repo"), Path::new(r"C:\a\repo\")));
        assert!(!inside(Path::new(r"C:\a\repo-cache"), Path::new(r"C:\a\repo")));
    }

    /// A folder of the project from before its settings file starts nothing (01/12: the title went without DLSS).
    #[test]
    fn without_settings_nothing_starts() {
        let mut c = Ctx { base_file: PathBuf::from(r"C:\p\scripts\ajustes.cmd"), ..Ctx::default() };
        assert!(c.settings_missing().is_some_and(|w| w.contains("Use Atualizar")));
        c.own_base = true;
        assert!(c.settings_missing().is_some_and(|w| w.contains("escolhido em Pastas")));
        c.base = settings::parse("rem DLSS ~ 0;1 ~ -\r\nset VICTORY_DLSS=1\r\n");
        assert_eq!(c.settings_missing(), None);
    }

    /// The console is always the Series S: written in `nativo.ini`, and no setting can put another there.
    #[test]
    fn the_console_is_always_the_series_s() {
        let c = Ctx { exe: PathBuf::from(r"C:\jogo\game_scarlett_master.exe"), ..Ctx::default() };
        let all: BTreeMap<String, String> =
            [("console", "series-x"), ("LARP_SKIP_INTRO", "0")].iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        let ini = native_ini(&c, &all);
        assert_eq!(ini.matches("console=").count(), 1, "{ini}");
        assert!(ini.contains("\r\nconsole=series-s\r\n"), "{ini}");
        assert!(ini.contains("LARP_SKIP_INTRO=0\r\n"));
    }

    #[test]
    fn a_file_is_itself_whatever_its_case() {
        let me = std::env::current_exe().unwrap();
        let upper = PathBuf::from(me.to_string_lossy().to_uppercase());
        assert!(same_file(&me, &upper));
        assert!(!same_file(&me, &me.with_file_name("outro.exe")));
    }
}
