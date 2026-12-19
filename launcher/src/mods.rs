//! The Mods tab (16/12): PortWatch's catalogue of mods (portwatch-vi.xyz/mods, whose own pages link each mod to its
//! creator's repository and host nothing), the ones marked as working on VODKA (the engine's base) whose release on
//! GitHub has a `.dll` or an `.asi`, loose or in a `.zip`/`.7z`. Installed into `motor\mods`: the engine loads every
//! `.dll` and `.asi` at the top of that folder before the title starts.
//!
//! Every file comes from GitHub as the release lists it and is checked against the SHA-256 GitHub gives for it
//! (when it gives one): it is the author's very file, though nothing says what it does. What an installation put
//! in place is kept in a list of its own ([`MANIFEST_EXT`]), so that removing it takes away exactly that, and a
//! file of another mod or of the player's is never written over.

use std::collections::{BTreeMap, BTreeSet};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::json;
use crate::update::fetch;

/// The catalogue (each mod's text, author and releases) and the testers' votes (on which ports it works).
pub const CATALOG: &str = "https://portwatch-vi.xyz/api/lab/mods";
pub const VOTES: &str = "https://portwatch-vi.xyz/data/mods.json";
/// The catalogue's page, for the player.
pub const PAGE: &str = "https://portwatch-vi.xyz/mods/";
/// The port the engine is (PortWatch's name for it).
const PORT: &str = "vodka";
/// What never goes into a mods folder: whole ports, launchers and servers.
const NOT_MODS: [&str; 2] = ["launchers", "multiplayer"];
/// The engine's folder of mods (inside `motor`).
pub const DIR: &str = "mods";
/// Of the launcher's state: the mods' lists of files and the catalogue's releases looked at.
const STATE: &str = "mods";
const CACHE: &str = "releases.txt";
const MANIFEST_EXT: &str = "txt";
/// What a mod's archive may hold that is never put in place (programs and scripts that would run outside the game).
const NEVER: [&str; 9] = ["exe", "bat", "cmd", "ps1", "vbs", "msi", "lnk", "scr", "com"];

/// Mods with a file an antivirus is known to have judged a threat, and the name it gave. A mod that writes into
/// another program looks like a virus to some, and a virus may come as a mod: the launcher cannot tell which, and
/// says so before installing.
/// (16/12: Microsoft Defender, on the `dxgi.dll` of menyoo-dx12.)
const ACCUSED: [(&str, &str); 1] = [("menyoo-dx12", "Trojan:Win32/Posilod.CA!cl")];
/// The sites a mod's pictures are taken from: where the catalogue's authors keep them. No other is asked.
const PICTURES_FROM: [&str; 5] =
    ["raw.githubusercontent.com", "avatars.githubusercontent.com", "user-images.githubusercontent.com", "github.com", "i.imgur.com"];
/// The pictures already downloaded (inside [`STATE`]).
const PICTURES: &str = "imagens";
/// The biggest picture taken, in bytes.
const PICTURE_MOST: &str = "12000000";

/// A file of a release.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub name: String,
    pub url: String,
    /// As GitHub gives it, lowercase; empty if it gives none.
    pub sha256: String,
}

impl File {
    pub fn loose(&self) -> bool {
        has_ext(&self.name, "dll") || has_ext(&self.name, "asi")
    }
    pub fn archive(&self) -> bool {
        has_ext(&self.name, "zip") || has_ext(&self.name, "7z")
    }
}

/// A mod of the catalogue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mod {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub tag: String,
    pub summary: String,
    pub repo: String,
    /// The catalogue's kind of mod (`menus`, `fun`…) and the license its author says.
    pub category: String,
    pub licence: String,
    /// The author's long text (Markdown).
    pub body: String,
    /// Where its logo may be, best first: its icon, its banner, its author's picture.
    pub logos: Vec<String>,
    /// The pictures of its page: the banner and the gallery.
    pub shots: Vec<String>,
    /// What would be taken of its release ([`wanted`]); empty until looked at.
    pub files: Vec<File>,
}

impl Mod {
    pub fn page(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }
    /// What an antivirus is known to have called a file of it, if any has.
    pub fn accused(&self) -> Option<&'static str> {
        ACCUSED.iter().find(|a| a.0 == self.id).map(|a| a.1)
    }
    pub fn kind(&self) -> &'static str {
        match self.category.as_str() {
            "menus" => "Menus e trainers",
            "fun" => "Diversão",
            "fixes" => "Consertos",
            "hooks" => "Ferramentas",
            "graphics" => "Gráficos",
            _ => "Outros",
        }
    }
}

/// What the tab shows: the catalogue as last looked at, and what is installed (id → version).
#[derive(Clone, Default)]
pub struct Catalog {
    pub looking: bool,
    /// How far the look is: releases looked at, of all.
    pub seen: (usize, usize),
    pub list: Option<Result<Vec<Mod>, String>>,
    pub installed: BTreeMap<String, String>,
    /// The mods Windows' antivirus took a file of ([`blocked`]): the player is told before another try.
    pub blocked: BTreeSet<String>,
}

fn has_ext(name: &str, ext: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case(ext))
}

/// Letters, digits and `-_.`, not starting with a dot: safe as a file's name and in an address.
fn plain(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && !text.starts_with('.')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn safe_repo(repo: &str) -> bool {
    repo.split_once('/').is_some_and(|(owner, name)| plain(owner) && plain(name))
}

/// A tag as it may go into an address: GitHub's tags may hold `+` too.
fn safe_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 100 && !tag.contains("..") && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// A path inside a folder: relative, no `..`, no drive.
fn safe_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains(':') && !rel.starts_with(['/', '\\']) && rel.split(['/', '\\']).all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Whether a picture may be asked for at this address: `https`, one of [`PICTURES_FROM`], nothing odd in it.
fn safe_picture(url: &str) -> bool {
    url.len() < 500
        && url.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~:/?=&%+@,()".contains(&b))
        && url.strip_prefix("https://").and_then(|r| r.split_once('/')).is_some_and(|(host, _)| PICTURES_FROM.contains(&host))
}

/// The catalogue and the votes: the mods that work on the engine's port, that are not whole ports or servers, and
/// whose newest release is on GitHub.
pub fn parse_catalog(catalog: &str, votes: &str) -> Vec<Mod> {
    let (Some(catalog), Some(votes)) = (json::parse(catalog), json::parse(votes)) else { return Vec::new() };
    let mut works: BTreeMap<String, (bool, String, String)> = BTreeMap::new();
    for m in votes.get("mods").list() {
        let yes = m.get("works").list().iter().any(|w| w.get("build").text() == PORT && w.get("yes").num() > 0.0);
        works.insert(m.get("id").text(), (yes, m.get("gh").get("release").get("tag").text(), m.get("gh").get("avatar").text()));
    }
    let mut out = Vec::new();
    for m in catalog.get("mods").list() {
        let id = m.get("id").text();
        let Some((true, voted_tag, avatar)) = works.get(&id) else { continue };
        let category = m.get("category").text();
        if NOT_MODS.contains(&category.as_str()) || !plain(&id) {
            continue;
        }
        let repo = m.get("repo").text();
        if m.get("forge").text() != "github" || !safe_repo(&repo) {
            continue;
        }
        let release = m.get("releases").at(0);
        let from_url = release.get("externalUrl").text();
        let tag = from_url.split_once("/releases/tag/").map(|(_, t)| t.trim_end_matches('/').to_owned()).unwrap_or_else(|| voted_tag.clone());
        if !safe_tag(&tag) {
            continue;
        }
        let version = Some(release.get("version").text()).filter(|v| !v.is_empty()).unwrap_or_else(|| tag.clone());
        let author = m.get("devs").at(0).get("name").text();
        let author = if author.is_empty() { repo.split('/').next().unwrap_or_default().to_owned() } else { author };
        let summary = m.get("summary").text().split_whitespace().collect::<Vec<_>>().join(" ");
        let (icon, banner) = (m.get("iconUrl").text(), m.get("bannerUrl").text());
        let mut logos = vec![icon, banner.clone(), avatar.clone()];
        logos.retain(|u| safe_picture(u));
        let mut shots: Vec<String> = Vec::new();
        for url in std::iter::once(banner).chain(m.get("gallery").list().iter().map(json::Value::text)) {
            if safe_picture(&url) && !shots.contains(&url) && shots.len() < 5 {
                shots.push(url);
            }
        }
        out.push(Mod {
            id,
            name: m.get("name").text(),
            author,
            version,
            tag,
            summary,
            repo,
            category,
            licence: m.get("licence").text(),
            body: m.get("body").text(),
            logos,
            shots,
            files: Vec::new(),
        });
    }
    out
}

/// The files of a release, from GitHub's page of them (`/releases/expanded_assets/<tag>`, which has no limit of
/// questions an hour, as the API has): each link to a download and the SHA-256 shown beside it.
pub fn parse_files(html: &str, repo: &str, tag: &str) -> Vec<File> {
    let start = format!("href=\"/{repo}/releases/download/{tag}/");
    let mut out: Vec<File> = Vec::new();
    for item in html.split("<li") {
        let Some(at) = item.find(&start) else { continue };
        let rest = &item[at + start.len()..];
        let Some(end) = rest.find('"') else { continue };
        let name = &rest[..end];
        if !plain(name) || out.iter().any(|f| f.name == name) {
            continue;
        }
        let sha256 = item
            .split("sha256:")
            .nth(1)
            .map(|s| s.chars().take_while(|c| c.is_ascii_hexdigit()).collect::<String>().to_lowercase())
            .filter(|s| s.len() == 64)
            .unwrap_or_default();
        out.push(File { name: name.to_owned(), url: format!("https://github.com/{repo}/releases/download/{tag}/{name}"), sha256 });
    }
    out
}

/// What is taken of a release: its `.dll` and `.asi` (not a debug build's), else one archive (the one that names
/// the port, if any). Empty: nothing that installs into the mods folder.
pub fn wanted(files: &[File]) -> Vec<File> {
    let loose: Vec<File> = files.iter().filter(|f| f.loose() && !f.name.to_lowercase().contains("debug")).cloned().collect();
    if !loose.is_empty() {
        return loose;
    }
    let archives: Vec<&File> = files.iter().filter(|f| f.archive() && !f.name.to_lowercase().contains("source")).collect();
    archives.iter().find(|f| f.name.to_lowercase().contains(PORT)).or(archives.first()).map(|f| vec![(*f).clone()]).unwrap_or_default()
}

/// Of the files taken out of an archive (paths with `/`), what goes into the mods folder: everything under the
/// shallowest folder that has a `.dll` or `.asi`, as it is under it, but programs and scripts ([`NEVER`]). None:
/// the archive has no `.dll` nor `.asi`.
pub fn from_archive(paths: &[String]) -> Option<Vec<(String, String)>> {
    let mods: Vec<&String> = paths.iter().filter(|p| has_ext(p, "dll") || has_ext(p, "asi")).collect();
    let top = mods.iter().map(|p| p.rsplit_once('/').map_or("", |(d, _)| d)).min_by_key(|d| (d.matches('/').count() + usize::from(!d.is_empty()), d.len()))?;
    let prefix = if top.is_empty() { String::new() } else { format!("{top}/") };
    let mut out: Vec<(String, String)> = paths
        .iter()
        .filter(|p| p.starts_with(&prefix))
        .filter(|p| !NEVER.iter().any(|e| has_ext(p, e)))
        .map(|p| (p.clone(), p[prefix.len()..].to_owned()))
        .filter(|(_, rel)| safe_rel(rel))
        .collect();
    out.sort();
    Some(out)
}

/// The launcher's folder of the mods' lists, and the release cache.
pub fn state(state_dir: &Path) -> PathBuf {
    state_dir.join(STATE)
}

fn manifest(state_dir: &Path, id: &str) -> PathBuf {
    state(state_dir).join(format!("{id}.{MANIFEST_EXT}"))
}

/// What a mod's list says: its version and the files it put in place (relative to the mods folder).
pub fn read_manifest(state_dir: &Path, id: &str) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(manifest(state_dir, id)).ok()?;
    let mut version = String::new();
    let mut files = Vec::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("versao=") {
            version = v.to_owned();
        } else if let Some(f) = line.strip_prefix("arquivo=").filter(|f| safe_rel(f)) {
            files.push(f.to_owned());
        }
    }
    Some((version, files))
}

pub fn write_manifest(state_dir: &Path, id: &str, version: &str, files: &[String]) -> std::io::Result<()> {
    std::fs::create_dir_all(state(state_dir))?;
    let mut text = format!("versao={version}\r\n");
    for f in files {
        text += &format!("arquivo={f}\r\n");
    }
    std::fs::write(manifest(state_dir, id), text)
}

/// The mods whose files Windows' antivirus took away, one id a line.
const BLOCKED: &str = "bloqueados.lista";

/// The mods Windows' antivirus took a file of (Microsoft Defender quarantines it as it is written).
pub fn blocked(state_dir: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(state(state_dir).join(BLOCKED))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|id| plain(id))
        .map(str::to_owned)
        .collect()
}

/// Mod `id` noted as one the antivirus took a file of.
pub fn block(state_dir: &Path, id: &str) {
    let mut all = blocked(state_dir);
    if plain(id) && all.insert(id.to_owned()) {
        let _ = std::fs::create_dir_all(state(state_dir));
        let text: String = all.iter().map(|id| format!("{id}\r\n")).collect();
        let _ = std::fs::write(state(state_dir).join(BLOCKED), text);
    }
}

/// Mod `id` no longer noted so: it went in, and the antivirus left its files there.
pub fn unblock(state_dir: &Path, id: &str) {
    let mut all = blocked(state_dir);
    if all.remove(id) {
        let text: String = all.iter().map(|id| format!("{id}\r\n")).collect();
        let _ = std::fs::write(state(state_dir).join(BLOCKED), text);
    }
}

/// Whether these are the first bytes of a picture GDI+ reads (PNG, JPEG or GIF).
fn is_picture(start: &[u8]) -> bool {
    start.starts_with(b"\x89PNG\r\n\x1a\n") || start.starts_with(&[0xFF, 0xD8, 0xFF]) || start.starts_with(b"GIF8")
}

/// The picture at `url` as a file here: the one downloaded before, else asked for now. None: no picture there, or
/// not of a kind that can be shown.
pub fn picture(state_dir: &Path, url: &str) -> Option<PathBuf> {
    if !safe_picture(url) {
        return None;
    }
    // (Its name is its address' FNV-1a sum.)
    let sum = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let dir = state(state_dir).join(PICTURES);
    let file = dir.join(format!("{sum:016x}"));
    if file.is_file() {
        return Some(file);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let part = dir.join(format!("{sum:016x}.{:?}.parte", std::thread::current().id()).replace(['(', ')'], ""));
    let done = Command::new(crate::pc::system("curl.exe"))
        .args(["-fsSL", "--proto", "=https", "--max-time", "40", "--max-filesize", PICTURE_MOST, "-H", "User-Agent: WelcomeToVice-launcher", "-o"])
        .arg(&part)
        .arg(url)
        .creation_flags(0x0800_0000)
        .output();
    let good = done.is_ok_and(|o| o.status.success()) && std::fs::read(&part).is_ok_and(|b| is_picture(&b));
    if !good || std::fs::rename(&part, &file).is_err() {
        let _ = std::fs::remove_file(&part);
        return None;
    }
    Some(file)
}

pub fn forget(state_dir: &Path, id: &str) {
    let _ = std::fs::remove_file(manifest(state_dir, id));
}

/// The mods installed here: id → version.
pub fn installed(state_dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(dir) = std::fs::read_dir(state(state_dir)) else { return out };
    for e in dir.flatten() {
        let path = e.path();
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).filter(|s| plain(s)) else { continue };
        if !has_ext(&path.to_string_lossy(), MANIFEST_EXT) || path.file_name().is_some_and(|n| n == CACHE) {
            continue;
        }
        if let Some((version, _)) = read_manifest(state_dir, id) {
            out.insert(id.to_owned(), version);
        }
    }
    out
}

/// Which other mod's list has `rel` (a file of the mods folder), if any.
pub fn owner_of(state_dir: &Path, rel: &str, but: &str) -> Option<String> {
    installed(state_dir).into_keys().filter(|id| id != but).find(|id| {
        read_manifest(state_dir, id).is_some_and(|(_, files)| files.iter().any(|f| f.eq_ignore_ascii_case(rel)))
    })
}

/// The releases looked at before: `repo tag` → their files (`name|url|sha256`, `;` between them).
fn read_cache(state_dir: &Path) -> BTreeMap<(String, String), Vec<File>> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(state(state_dir).join(CACHE)) else { return out };
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(repo), Some(tag)) = (parts.next(), parts.next()) else { continue };
        let files = parts
            .next()
            .unwrap_or_default()
            .split(';')
            .filter_map(|f| {
                let mut p = f.splitn(3, '|');
                Some(File { name: p.next()?.to_owned(), url: p.next()?.to_owned(), sha256: p.next().unwrap_or_default().to_owned() })
            })
            .filter(|f| plain(&f.name) && f.url.starts_with("https://github.com/"))
            .collect();
        out.insert((repo.to_owned(), tag.to_owned()), files);
    }
    out
}

fn write_cache(state_dir: &Path, cache: &BTreeMap<(String, String), Vec<File>>) {
    let mut text = String::new();
    for ((repo, tag), files) in cache {
        let list: Vec<String> = files.iter().map(|f| format!("{}|{}|{}", f.name, f.url, f.sha256)).collect();
        text += &format!("{repo}\t{tag}\t{}\r\n", list.join(";"));
    }
    let _ = std::fs::create_dir_all(state(state_dir));
    let _ = std::fs::write(state(state_dir).join(CACHE), text);
}

/// The catalogue, with what each mod's release has (from the cache, else asked of GitHub, eight at a time); only
/// the mods that have something to install. `seen` is told how far it is.
pub fn look(state_dir: &Path, seen: &(dyn Fn(usize, usize) + Sync)) -> Result<Vec<Mod>, String> {
    let catalog = fetch(CATALOG).map_err(|e| format!("o catálogo do PortWatch não respondeu ({e})"))?;
    let votes = fetch(VOTES).map_err(|e| format!("os votos do PortWatch não responderam ({e})"))?;
    let mut mods = parse_catalog(&catalog, &votes);
    if mods.is_empty() {
        return Err("o PortWatch respondeu algo que não entendi".into());
    }
    let cache = std::sync::Mutex::new(read_cache(state_dir));
    let total = mods.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found: std::sync::Mutex<Vec<Option<Vec<File>>>> = std::sync::Mutex::new(vec![None; total]);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if i >= total {
                        break;
                    }
                    let (repo, tag) = (mods[i].repo.clone(), mods[i].tag.clone());
                    let known = crate::steps::lock(&cache).get(&(repo.clone(), tag.clone())).cloned();
                    let files = match known {
                        Some(f) => Some(f),
                        None => fetch(&format!("https://github.com/{repo}/releases/expanded_assets/{tag}")).ok().map(|html| {
                            let f = parse_files(&html, &repo, &tag);
                            crate::steps::lock(&cache).insert((repo, tag), f.clone());
                            f
                        }),
                    };
                    crate::steps::lock(&found)[i] = files;
                    seen(done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, total);
                }
            });
        }
    });
    write_cache(state_dir, &crate::steps::lock(&cache));
    let found = found.into_inner().unwrap_or_else(|e| e.into_inner());
    for (m, files) in mods.iter_mut().zip(found) {
        m.files = wanted(&files.unwrap_or_default());
    }
    mods.retain(|m| !m.files.is_empty());
    mods.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(mods)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG_TEXT: &str = r#"{"mods":[
        {"id":"vi-trainer","name":"VI Trainer","repo":"IkBrian/VI-Trainer","forge":"github","category":"menus","summary":"A  trainer\nfor VI.","iconUrl":"https://raw.githubusercontent.com/IkBrian/VI-Trainer/main/icon.png","bannerUrl":"http://raw.githubusercontent.com/x.png","gallery":["https://i.imgur.com/a.png","https://i.imgur.com/a.png","https://elsewhere.example/b.png"],"devs":[{"name":"Brian"}],"releases":[{"version":"v1.0.0","externalUrl":"https://github.com/IkBrian/VI-Trainer/releases/tag/v1.0.0"}]},
        {"id":"fastermp","name":"FasterMP","repo":"t/FasterMP","forge":"github","category":"multiplayer","releases":[{"version":"p1","externalUrl":"https://github.com/t/FasterMP/releases/tag/p1"}]},
        {"id":"amd-only","name":"AMD only","repo":"a/b","forge":"github","category":"fixes","releases":[]},
        {"id":"codeberg","name":"Elsewhere","repo":"c/d","forge":"codeberg","category":"fun","releases":[]},
        {"id":"no-release","name":"Voted tag","repo":"e/f","forge":"github","category":"fun","releases":[]}
    ]}"#;
    const VOTES_TEXT: &str = r#"{"mods":[
        {"id":"vi-trainer","works":[{"build":"vodka","yes":2,"n":2}],"gh":{"avatar":"https://avatars.githubusercontent.com/u/1?v=4","release":{"tag":"v1.0.0"}}},
        {"id":"fastermp","works":[{"build":"vodka","yes":2,"n":2}]},
        {"id":"amd-only","works":[{"build":"larp-amd","yes":1,"n":1}]},
        {"id":"codeberg","works":[{"build":"vodka","yes":1,"n":1}]},
        {"id":"no-release","works":[{"build":"vodka","yes":1,"n":1}],"gh":{"release":{"tag":"v2"}}}
    ]}"#;

    #[test]
    fn the_catalogue_keeps_what_works_on_vodka_and_is_a_mod() {
        let mods = parse_catalog(CATALOG_TEXT, VOTES_TEXT);
        let ids: Vec<&str> = mods.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["vi-trainer", "no-release"]);
        assert_eq!(mods[0].author, "Brian");
        assert_eq!(mods[0].tag, "v1.0.0");
        assert_eq!(mods[0].summary, "A trainer for VI.");
        assert_eq!(mods[1].tag, "v2");
        assert_eq!(mods[1].author, "e");
        assert!(parse_catalog("not json", VOTES_TEXT).is_empty());
        assert_eq!(mods[0].kind(), "Menus e trainers");
        assert_eq!(mods[0].logos, ["https://raw.githubusercontent.com/IkBrian/VI-Trainer/main/icon.png", "https://avatars.githubusercontent.com/u/1?v=4"]);
        assert_eq!(mods[0].shots, ["https://i.imgur.com/a.png"]);
        assert!(mods[1].logos.is_empty());
    }

    #[test]
    fn a_releases_files_come_with_their_sha256() {
        let sha = "31E5cb987ee78ed0a896f952e60ce48681d0de5cc255ba0172e4ecc8b451eca0";
        let html = format!(
            r#"<ul><li class="Box-row"><a href="/o/r/releases/download/v1/Mod.dll">Mod.dll</a> <span>sha256:{sha}</span></li>
            <li><a href="/o/r/releases/download/v1/Mod-debug.dll">x</a></li>
            <li><a href="/o/r/archive/refs/tags/v1.zip">Source code</a></li>
            <li><a href="/o/r/releases/download/v1/../evil.dll">x</a></li></ul>"#
        );
        let files = parse_files(&html, "o/r", "v1");
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "Mod.dll");
        assert_eq!(files[0].url, "https://github.com/o/r/releases/download/v1/Mod.dll");
        assert_eq!(files[0].sha256, sha.to_lowercase());
        assert_eq!(files[1].sha256, "");
        assert_eq!(wanted(&files).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Mod.dll"]);
    }

    #[test]
    fn an_archive_is_taken_when_there_is_no_loose_file() {
        let f = |n: &str| File { name: n.into(), url: String::new(), sha256: String::new() };
        assert_eq!(wanted(&[f("a.zip"), f("b-vodka.7z"), f("readme.txt")])[0].name, "b-vodka.7z");
        assert_eq!(wanted(&[f("a.zip"), f("x.exe")])[0].name, "a.zip");
        assert!(wanted(&[f("Setup.exe"), f("notes.md")]).is_empty());
    }

    #[test]
    fn from_an_archive_the_folder_with_the_mod_goes_in_as_it_is() {
        let paths: Vec<String> = [
            "Mod-1.0/README.md",
            "Mod-1.0/mods/Mod.asi",
            "Mod-1.0/mods/Mod.ini",
            "Mod-1.0/mods/Mod/data.bin",
            "Mod-1.0/mods/install.bat",
            "Mod-1.0/tools/helper.dll",
            "Mod-1.0/tools/deep/x.dll",
        ]
        .map(String::from)
        .to_vec();
        let got = from_archive(&paths).unwrap();
        let rels: Vec<&str> = got.iter().map(|(_, r)| r.as_str()).collect();
        assert_eq!(rels, ["Mod.asi", "Mod.ini", "Mod/data.bin"]);
        assert_eq!(got[0].0, "Mod-1.0/mods/Mod.asi");
        let top = from_archive(&["a.dll".to_owned(), "a.ini".to_owned(), "x/b.dll".to_owned()]).unwrap();
        assert_eq!(top.iter().map(|(_, r)| r.as_str()).collect::<Vec<_>>(), ["a.dll", "a.ini", "x/b.dll"]);
        assert!(from_archive(&["Setup.exe".to_owned(), "readme.txt".to_owned()]).is_none());
    }

    #[test]
    fn names_and_paths_that_could_leave_the_folder_are_refused() {
        assert!(safe_rel("Mod/data.bin"));
        for bad in ["../x.dll", "a/../../b", "C:\\x.dll", "/x", "\\x", "a//b", ""] {
            assert!(!safe_rel(bad), "{bad}");
        }
        assert!(safe_repo("IkBrian/VI-Trainer"));
        assert!(!safe_repo("a/b/c") && !safe_repo("../b") && !safe_repo("a"));
        assert!(safe_tag("v1.0.0+build") && !safe_tag("v1/../x") && !safe_tag(""));
    }

    #[test]
    fn pictures_come_only_from_the_known_sites() {
        assert!(safe_picture("https://raw.githubusercontent.com/o/r/main/a%20b.png"));
        for bad in ["http://i.imgur.com/a.png", "https://i.imgur.com.evil.example/a.png", "https://evil.example/i.imgur.com/a.png", "https://i.imgur.com", "-o/x", "https://i.imgur.com/a b.png", "https://i.imgur.com/\"x"] {
            assert!(!safe_picture(bad), "{bad}");
        }
        assert!(is_picture(b"\x89PNG\r\n\x1a\n...") && is_picture(b"GIF89a") && !is_picture(b"<svg>") && !is_picture(b"MZ"));
    }

    #[test]
    fn a_mod_the_antivirus_took_can_be_tried_again() {
        let dir = std::env::temp_dir().join(format!("wtv-mods-block-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        block(&dir, "a");
        block(&dir, "b");
        unblock(&dir, "a");
        assert_eq!(blocked(&dir).into_iter().collect::<Vec<_>>(), ["b"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(Mod { id: "menyoo-dx12".into(), ..Mod::default() }.accused().is_some());
        assert!(Mod::default().accused().is_none());
    }

    /// The real catalogue (asks the internet; reads pages only, downloads no mod): `cargo test -- --ignored live`.
    #[test]
    #[ignore = "asks the internet"]
    fn live_catalogue() {
        let dir = std::env::temp_dir().join("wtv-mods-live");
        let mods = look(&dir, &|_, _| {}).unwrap();
        for m in &mods {
            let files: Vec<&str> = m.files.iter().map(|f| f.name.as_str()).collect();
            println!("{} | {} | {} | {:?} | sha {}", m.name, m.author, m.version, files, m.files.iter().all(|f| !f.sha256.is_empty()));
        }
        println!("{} installable", mods.len());
        assert!(!mods.is_empty());
    }

    #[test]
    fn manifests_and_the_cache_are_read_back() {
        let dir = std::env::temp_dir().join(format!("wtv-mods-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_manifest(&dir, "vi-trainer", "v1.0.0", &["VITrainer.dll".into(), "VITrainer/cfg.ini".into()]).unwrap();
        write_manifest(&dir, "other", "2", &["Other.asi".into()]).unwrap();
        let mut cache = BTreeMap::new();
        cache.insert(("o/r".to_owned(), "v1".to_owned()), vec![File { name: "M.dll".into(), url: "https://github.com/o/r/releases/download/v1/M.dll".into(), sha256: "ab".into() }]);
        write_cache(&dir, &cache);
        assert_eq!(read_cache(&dir), cache);
        let all = installed(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all["vi-trainer"], "v1.0.0");
        assert_eq!(read_manifest(&dir, "vi-trainer").unwrap().1, ["VITrainer.dll", "VITrainer/cfg.ini"]);
        assert_eq!(owner_of(&dir, "other.asi", "vi-trainer").as_deref(), Some("other"));
        assert_eq!(owner_of(&dir, "Other.asi", "other"), None);
        forget(&dir, "other");
        assert_eq!(installed(&dir).len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
