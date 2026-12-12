//! The installer, as Windows' own wizard (an Aero Wizard of the common controls): welcome, folder, installing,
//! done. It installs what [`Step::Setup`] does; only then the whole launcher opens, from the folder installed.
//!
//! The pages are dialogs made in memory (nothing to draw or ship), in Windows' own look and font.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::steps::{Ctx, Done, Kind, Shared, Step, Worker, lock};
use crate::{Kept, pc, update};

// The controls of the pages.
const TEXT: i32 = 100;
const VERSION: i32 = 101;
const FOLDER: i32 = 110;
const BROWSE: i32 = 111;
const ROOM: i32 = 112;
const STATUS: i32 = 120;
const BAR: i32 = 121;
const LINES: i32 = 122;
const OPEN: i32 = 130;

// The pages, in order.
const WELCOME: isize = 0;
const WHERE: isize = 1;
const INSTALLING: isize = 2;
const READY: isize = 3;

/// In a test, how long each page waits before going on by itself.
const TEST_WAIT_MS: u32 = 3000;
// The pages' timers: the one of a test, and the one that looks for GitHub's answer.
const GO_ON: usize = 1;
const LOOK: usize = 2;

/// What the pages share (all on the window's thread; the worker only touches [`Shared`] and [`RESULT`]).
struct Wizard {
    shared: Arc<Shared>,
    state_dir: PathBuf,
    to: PathBuf,
    /// The newest version (none: still asking).
    release: Option<Result<update::Release, String>>,
    running: bool,
    installed: Option<PathBuf>,
    relaunch: Option<(PathBuf, Vec<String>)>,
    open: bool,
}

thread_local!(static WIZ: RefCell<Option<Wizard>> = const { RefCell::new(None) });
/// What the installing worker ended with: whether well, and what it leaves.
static RESULT: Mutex<Option<(bool, Done)>> = Mutex::new(None);

fn wiz<T>(f: impl FnOnce(&mut Wizard) -> T) -> Option<T> {
    WIZ.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f)))
}

/// A dialog in memory: `DLGTEMPLATE`, then its items, each on a boundary of four bytes.
struct Template {
    bytes: Vec<u8>,
    items: u16,
}

impl Template {
    fn new(cx: i16, cy: i16) -> Template {
        let mut t = Template { bytes: Vec::new(), items: 0 };
        let style = DS_SETFONT as u32 | DS_CONTROL as u32 | DS_3DLOOK as u32 | WS_CHILD | WS_DISABLED;
        t.u32(style);
        t.u32(0);
        t.u16(0); // items, counted at the end
        for v in [0i16, 0, cx, cy] {
            t.u16(v as u16);
        }
        t.u16(0); // no menu
        t.u16(0); // the dialog class
        t.text(""); // no title
        t.u16(9);
        t.text("Segoe UI");
        t
    }
    fn u16(&mut self, v: u16) {
        self.bytes.extend(v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.bytes.extend(v.to_le_bytes());
    }
    fn text(&mut self, text: &str) {
        for c in text.encode_utf16().chain([0]) {
            self.u16(c);
        }
    }
    /// One control: its style, where (in dialog units), its id, its class (a number of Windows' own, or a name),
    /// its text.
    fn item(&mut self, style: u32, (x, y, cx, cy): (i16, i16, i16, i16), id: i32, class: Result<u16, &str>, text: &str) {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.u32(style | WS_CHILD | WS_VISIBLE);
        self.u32(0);
        for v in [x, y, cx, cy] {
            self.u16(v as u16);
        }
        self.u16(id as u16);
        match class {
            Ok(atom) => {
                self.u16(0xFFFF);
                self.u16(atom);
            }
            Err(name) => self.text(name),
        }
        self.text(text);
        self.u16(0);
        self.items += 1;
    }
    fn label(&mut self, at: (i16, i16, i16, i16), id: i32, text: &str) {
        // SS_NOPREFIX | SS_EDITCONTROL: an "&" is shown as it is, and long lines break as in an edit field.
        self.item(0x80 | 0x2000, at, id, Ok(0x82), text);
    }
    /// The template, on a boundary of four bytes, with its count of items.
    fn done(mut self) -> Vec<u32> {
        self.bytes[8..10].copy_from_slice(&self.items.to_le_bytes());
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.bytes.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }
}

const W: i16 = 300;

fn pages() -> [Vec<u32>; 4] {
    let mut welcome = Template::new(W, 150);
    welcome.label(
        (0, 0, W, 96),
        TEXT,
        "Este assistente instala o WelcomeToVice: o launcher e o motor pronto (o VIctory, de código aberto, com as \
         mudanças do projeto) para jogar o Grand Theft Auto VI com a sua própria cópia.\r\n\r\nNada do jogo é baixado nem \
         instalado: a cópia continua sendo a sua, tirada do seu console. E nada é compilado no seu PC.",
    );
    welcome.label((0, 104, W, 30), VERSION, "Procurando a versão mais nova no GitHub...");

    let mut place = Template::new(W, 150);
    place.label((0, 0, W, 20), TEXT, "Pasta onde instalar. 1 GB livre basta: o cache de shaders fica numa pasta à parte, que você escolhe depois.");
    place.item(WS_BORDER | WS_TABSTOP | 0x80, (0, 26, W - 66, 14), FOLDER, Ok(0x81), "");
    place.item(WS_TABSTOP, (W - 60, 25, 60, 16), BROWSE, Ok(0x80), "Procurar...");
    place.label((0, 46, W, 30), ROOM, "");
    place.label((0, 84, W, 30), TEXT, "Ficam atalhos na Área de Trabalho e no Menu Iniciar, e ele aparece em Aplicativos do Windows, de onde se desinstala.");

    let mut installing = Template::new(W, 150);
    installing.label((0, 0, W, 20), STATUS, "Instalando...");
    // PBS_MARQUEE: it moves while how far is not known.
    installing.item(8, (0, 24, W, 10), BAR, Err("msctls_progress32"), "");
    installing.label((0, 42, W, 90), LINES, "");

    let mut ready = Template::new(W, 150);
    ready.label((0, 0, W, 70), TEXT, "");
    ready.item(WS_TABSTOP | 3, (0, 80, W, 14), OPEN, Ok(0x80), "Abrir o WelcomeToVice agora");
    [welcome.done(), place.done(), installing.done(), ready.done()]
}

fn set_text(page: HWND, id: i32, text: &str) {
    // SAFETY: the text ends in zero; a page without the control ignores it.
    unsafe { SetDlgItemTextW(page, id, pc::wide(text).as_ptr()) };
}

fn get_text(page: HWND, id: i32) -> String {
    let mut buf = [0u16; 1024];
    // SAFETY: the length given is the buffer's.
    let n = unsafe { GetDlgItemTextW(page, id, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n as usize])
}

/// Which buttons the wizard shows on this page.
fn buttons(page: HWND, which: u32) {
    // SAFETY: the page's parent is the wizard.
    unsafe { PostMessageW(GetParent(page), PSM_SETWIZBUTTONS, 0, which as isize) };
}

fn press(page: HWND, button: u32) {
    // SAFETY: as above.
    unsafe { PostMessageW(GetParent(page), PSM_PRESSBUTTON, button as usize, 0) };
}

/// The answer to a notification.
fn answer(page: HWND, value: isize) -> isize {
    // SAFETY: the page is a dialog; its result is read when this returns.
    unsafe { SetWindowLongPtrW(page, DWLP_MSGRESULT as i32, value) };
    1
}

/// What a folder chosen holds: room, or why it does not serve.
fn room(to: &std::path::Path) -> String {
    if let Some(why) = update::cannot_install(to) {
        return why;
    }
    match pc::free_gb(to) {
        Some(f) if f < 1.0 => format!("Só {f:.1} GB livres nesse disco: precisa de 1 GB."),
        Some(f) => format!("{f:.0} GB livres nesse disco."),
        None => String::new(),
    }
}

fn show_version(page: HWND) {
    let text = wiz(|w| match &w.release {
        None => "Procurando a versão mais nova no GitHub...".to_owned(),
        Some(Ok(r)) if r.engine.is_some() => format!("Versão a instalar: {}, de {}.", r.tag, r.date),
        Some(Ok(r)) => format!("A versão mais nova ({}) ainda não traz o motor pronto: não dá para instalar agora.", r.tag),
        Some(Err(e)) => format!("Não consegui ver as versões no GitHub ({e}). Veja a internet e abra de novo."),
    })
    .unwrap_or_default();
    set_text(page, VERSION, &text);
    let can = wiz(|w| matches!(&w.release, Some(Ok(r)) if r.engine.is_some())).unwrap_or(false);
    buttons(page, if can { PSWIZB_NEXT } else { 0 });
}

/// The last lines of what the installing says.
fn show_progress(page: HWND) {
    let Some(shared) = wiz(|w| w.shared.clone()) else { return };
    let log = lock(&shared.log);
    let lines: Vec<&str> = log.iter().filter(|l| !l.1.is_empty() && l.0 != Kind::Head).map(|l| l.1.as_str()).collect();
    let last = lines[lines.len().saturating_sub(5)..].join("\r\n");
    drop(log);
    set_text(page, LINES, &last);
}

/// The installing ended: on to the last page, or back to try again.
fn installed(page: HWND) {
    let Some((fine, done)) = lock(&RESULT).take() else { return };
    // SAFETY: the bar is this page's; it stops moving and shows the end.
    unsafe {
        let bar = GetDlgItem(page, BAR);
        SendMessageW(bar, PBM_SETMARQUEE, 0, 0);
        let style = GetWindowLongPtrW(bar, GWL_STYLE);
        SetWindowLongPtrW(bar, GWL_STYLE, style & !8);
        SendMessageW(bar, PBM_SETRANGE32, 0, 100);
        SendMessageW(bar, PBM_SETPOS, if fine { 100 } else { 0 }, 0);
    }
    show_progress(page);
    wiz(|w| {
        w.running = false;
        w.installed = done.root.clone().filter(|_| fine);
        w.relaunch = done.relaunch.filter(|_| fine);
    });
    if fine {
        set_text(page, STATUS, "Instalado.");
        buttons(page, PSWIZB_NEXT);
        press(page, PSBTN_NEXT);
    } else if wiz(|w| w.shared.stopped.load(SeqCst)) == Some(true) {
        // (The player cancelled: the wizard closes now that the step stopped.)
        press(page, PSBTN_CANCEL);
    } else {
        set_text(page, STATUS, "Não instalou: o motivo está abaixo. Volte para escolher outra pasta, ou tente de novo.");
        buttons(page, PSWIZB_BACK);
    }
}

fn start_installing(page: HWND) {
    let Some((shared, state_dir, to)) = wiz(|w| {
        w.running = true;
        (w.shared.clone(), w.state_dir.clone(), w.to.clone())
    }) else {
        return;
    };
    set_text(page, STATUS, &format!("Instalando em {}...", to.display()));
    set_text(page, LINES, "");
    // SAFETY: the bar is this page's.
    unsafe {
        let bar = GetDlgItem(page, BAR);
        let style = GetWindowLongPtrW(bar, GWL_STYLE);
        SetWindowLongPtrW(bar, GWL_STYLE, style | 8);
        SendMessageW(bar, PBM_SETMARQUEE, 1, 30);
    }
    buttons(page, 0);
    lock(&shared.log).clear();
    shared.stopped.store(false, SeqCst);
    shared.busy.store(true, SeqCst);
    shared.window.store(page as isize, SeqCst);
    std::thread::spawn(move || {
        let ctx = Ctx { state_dir, install_to: to, ..Ctx::default() };
        let mut w = Worker { ctx, shared: shared.clone(), done: Done::default() };
        let fine = w.step(Step::Setup);
        *lock(&RESULT) = Some((fine, w.done));
        shared.busy.store(false, SeqCst);
        shared.news();
    });
}

unsafe extern "system" fn page_proc(page: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    take_found();
    // SAFETY: the page's number is kept in its window from the first message on.
    let which = unsafe { GetWindowLongPtrW(page, GWLP_USERDATA) };
    match msg {
        WM_INITDIALOG => {
            // SAFETY: for a property sheet's page, `l` is its PROPSHEETPAGEW.
            let n = unsafe { (*(l as *const PROPSHEETPAGEW)).lParam };
            unsafe { SetWindowLongPtrW(page, GWLP_USERDATA, n) };
            if n == WHERE {
                let to = wiz(|w| w.to.display().to_string()).unwrap_or_default();
                set_text(page, FOLDER, &to);
            }
            if n == READY {
                // SAFETY: the box is this page's.
                unsafe { CheckDlgButton(page, OPEN, BST_CHECKED) };
            }
            1
        }
        WM_NOTIFY => {
            // SAFETY: a notification's `l` is its NMHDR.
            let code = unsafe { (*(l as *const NMHDR)).code };
            match (code, which) {
                (PSN_SETACTIVE, _) => {
                    wiz(|w| w.shared.window.store(page as isize, SeqCst));
                    match which {
                        WELCOME => {
                            show_version(page);
                            // (The answer may come before this page is there to be told: it is looked for.)
                            // SAFETY: a timer of this page, killed once the answer is in.
                            unsafe { SetTimer(page, LOOK, 250, None) };
                        }
                        WHERE => {
                            let to = PathBuf::from(get_text(page, FOLDER).trim());
                            set_text(page, ROOM, &room(&to));
                            buttons(page, PSWIZB_BACK | PSWIZB_NEXT);
                        }
                        INSTALLING => start_installing(page),
                        _ => {
                            let to = wiz(|w| w.installed.clone()).flatten().unwrap_or_default();
                            set_text(
                                page,
                                TEXT,
                                &format!(
                                    "O WelcomeToVice está instalado em {}.\r\n\r\nNo launcher, diga onde está a sua cópia do jogo \
                                     (Pastas) e use Preparar tudo. A página Para jogar mostra o que é obrigatório e o que é opcional.",
                                    to.display()
                                ),
                            );
                            buttons(page, PSWIZB_FINISH);
                            // (Installed: nothing to cancel any more.)
                            // SAFETY: the page's parent is the wizard.
                            unsafe { PostMessageW(GetParent(page), PSM_SHOWWIZBUTTONS, 0, PSWIZB_CANCEL as isize) };
                        }
                    }
                    if pc::testing() && which != INSTALLING {
                        // SAFETY: a timer of this page, killed when it rings.
                        unsafe { SetTimer(page, GO_ON, TEST_WAIT_MS, None) };
                    }
                    answer(page, 0)
                }
                (PSN_WIZNEXT, WHERE) => {
                    let text = get_text(page, FOLDER);
                    let to = PathBuf::from(text.trim());
                    if let Some(why) = update::cannot_install(&to) {
                        set_text(page, ROOM, &why);
                        return answer(page, -1);
                    }
                    wiz(|w| w.to = to);
                    answer(page, 0)
                }
                (PSN_WIZFINISH, _) => {
                    // SAFETY: the box is this page's.
                    let open = unsafe { IsDlgButtonChecked(page, OPEN) } == BST_CHECKED;
                    wiz(|w| w.open = open);
                    answer(page, 0)
                }
                (PSN_QUERYCANCEL, _) => {
                    // (While installing, a stop is asked; the wizard closes once the step has stopped.)
                    let running = wiz(|w| {
                        if w.running {
                            w.shared.stop();
                        }
                        w.running
                    })
                    .unwrap_or(false);
                    answer(page, isize::from(running))
                }
                _ => 0,
            }
        }
        WM_COMMAND => {
            let (id, code) = ((w & 0xFFFF) as i32, ((w >> 16) & 0xFFFF) as u32);
            if id == BROWSE && code == BN_CLICKED {
                // SAFETY: the page's parent is the wizard.
                let owner = unsafe { GetParent(page) };
                if let Some(got) = crate::pick_folder_in(owner, "Onde instalar o WelcomeToVice (1 GB livre basta)") {
                    let empty = std::fs::read_dir(&got).is_ok_and(|mut d| d.next().is_none());
                    let named = got.file_name().is_some_and(|n| n.eq_ignore_ascii_case("WelcomeToVice"));
                    let to = if empty || named { got } else { got.join("WelcomeToVice") };
                    set_text(page, FOLDER, &to.display().to_string());
                }
            } else if id == FOLDER && code == EN_CHANGE {
                let to = PathBuf::from(get_text(page, FOLDER).trim());
                set_text(page, ROOM, &room(&to));
            }
            0
        }
        WM_TIMER if w == LOOK => {
            if wiz(|w| w.release.is_some()) == Some(true) {
                // SAFETY: the timer set above.
                unsafe { KillTimer(page, LOOK) };
                show_version(page);
            }
            0
        }
        WM_TIMER => {
            // SAFETY: the timer set above.
            unsafe { KillTimer(page, GO_ON) };
            let can = wiz(|w| matches!(&w.release, Some(Ok(r)) if r.engine.is_some())) == Some(true);
            match which {
                WELCOME if can => press(page, PSBTN_NEXT),
                // (Still asking GitHub: once more later.)
                // SAFETY: as above.
                WELCOME if wiz(|w| w.release.is_none()) == Some(true) => unsafe {
                    SetTimer(page, GO_ON, TEST_WAIT_MS, None);
                },
                // (Nothing to install: the test ends.)
                WELCOME => press(page, PSBTN_CANCEL),
                WHERE => press(page, PSBTN_NEXT),
                READY => press(page, PSBTN_FINISH),
                _ => {}
            }
            0
        }
        crate::steps::WM_NEWS => {
            match which {
                WELCOME => show_version(page),
                INSTALLING => {
                    show_progress(page);
                    if wiz(|w| w.running && !w.shared.busy.load(SeqCst)) == Some(true) {
                        installed(page);
                    }
                }
                _ => {}
            }
            0
        }
        _ => 0,
    }
}

unsafe extern "system" fn sheet_proc(sheet: HWND, msg: u32, _: LPARAM) -> i32 {
    if msg == PSCB_INITIALIZED && pc::testing() {
        // A test while the player plays: out of the screen, without the focus.
        // SAFETY: the wizard's own window.
        unsafe { SetWindowPos(sheet, std::ptr::null_mut(), -4000, 100, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
    0
}

/// Runs the wizard; whether it ran (false: Windows could not open it, and the window's own installer page serves).
/// When it installed and the player wants, the launcher installed opens.
pub fn run(state_dir: &std::path::Path, kept: &Kept) -> bool {
    let shared = Arc::new(Shared::default());
    let to = PathBuf::from(if kept.install_to.is_empty() { update::DEFAULT_DIR } else { &kept.install_to });
    WIZ.with(|w| {
        *w.borrow_mut() = Some(Wizard {
            shared: shared.clone(),
            state_dir: state_dir.to_path_buf(),
            to,
            release: None,
            running: false,
            installed: None,
            relaunch: None,
            open: false,
        })
    });
    // The newest version, asked while the welcome shows.
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let found = update::releases().and_then(|all| {
                update::latest(&all).cloned().map(update::with_asset).ok_or_else(|| "nenhuma versão publicada ainda".to_owned())
            });
            *lock(&FOUND) = Some(found);
            shared.news();
        });
    }
    let templates = pages();
    let titles = ["Bem-vindo ao WelcomeToVice", "Onde instalar", "Instalando", "Pronto para jogar"].map(pc::wide);
    // SAFETY: the templates, the titles and the pages live through the call; the structures are as Windows asks.
    let shown = unsafe {
        let init = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES };
        InitCommonControlsEx(&init);
        let instance = GetModuleHandleW(std::ptr::null());
        let mut sheets: Vec<PROPSHEETPAGEW> = (0..4)
            .map(|n| {
                let mut p: PROPSHEETPAGEW = std::mem::zeroed();
                p.dwSize = std::mem::size_of::<PROPSHEETPAGEW>() as u32;
                p.dwFlags = PSP_DLGINDIRECT | PSP_USEHEADERTITLE;
                p.hInstance = instance;
                p.Anonymous1.pResource = templates[n].as_ptr() as *mut DLGTEMPLATE;
                p.pfnDlgProc = Some(page_proc);
                p.lParam = n as isize;
                p.pszHeaderTitle = titles[n].as_ptr();
                p
            })
            .collect();
        let caption = pc::wide("Instalar o WelcomeToVice");
        let mut h: PROPSHEETHEADERW_V2 = std::mem::zeroed();
        h.dwSize = std::mem::size_of::<PROPSHEETHEADERW_V2>() as u32;
        h.dwFlags = PSH_WIZARD | PSH_AEROWIZARD | PSH_PROPSHEETPAGE | PSH_USEHICON | PSH_USECALLBACK;
        h.hInstance = instance;
        h.Anonymous1.hIcon = LoadIconW(instance, std::ptr::without_provenance(1));
        h.pszCaption = caption.as_ptr();
        h.nPages = sheets.len() as u32;
        h.Anonymous3.ppsp = sheets.as_mut_ptr();
        h.pfnCallback = Some(sheet_proc);
        PropertySheetW(&mut h)
    };
    // (The pages' notices of the version come here.)
    let (relaunch, open) = wiz(|w| (w.relaunch.take(), w.open)).unwrap_or((None, false));
    WIZ.with(|w| *w.borrow_mut() = None);
    if shown < 0 {
        return false;
    }
    if let (Some((exe, args)), true) = (relaunch, open) {
        if pc::testing() && pc::sha256(&exe).ok() != pc::own_sha() {
            return true;
        }
        if let Err(e) = std::process::Command::new(&exe).args(&args).spawn() {
            crate::tell_alone(&format!("Não consegui abrir {}: {e}\n\nAbra pelo atalho na Área de Trabalho.", exe.display()));
        }
    }
    true
}

/// What the thread that asks GitHub found, for the welcome page to show.
static FOUND: Mutex<Option<Result<update::Release, String>>> = Mutex::new(None);

/// Takes what the asking thread found into the wizard (on the window's thread).
pub fn take_found() {
    if let Some(found) = lock(&FOUND).take() {
        wiz(|w| w.release = Some(found));
    }
}
