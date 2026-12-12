//! `GTAVI.exe`: the title's own program, copied byte for byte from the player's copy into the engine's folder
//! (`motor\`), where Windows starts it. It imports eleven Xbox DLLs, and there they are, each with its own
//! functions: `d3d12_xs.dll` is the engine, and takes over before any of the title's code runs. Nothing in the copy
//! is changed. The name is the one NVIDIA's profile (the shader heap) is set for.

use std::path::Path;

/// Its name, beside the DLLs.
pub const NAME: &str = "GTAVI.exe";
/// What it was copied from: the title's program, its size and its date.
const ORIGIN: &str = "GTAVI.origem";

/// Whether `GTAVI.exe` in `engine_dir` is there and was copied from `game_exe` as it is now.
pub fn up_to_date(game_exe: &Path, engine_dir: &Path) -> bool {
    let Ok(want) = origin(game_exe) else { return false };
    let same = std::fs::read_to_string(engine_dir.join(ORIGIN)).is_ok_and(|t| t.trim() == want);
    let size = std::fs::metadata(game_exe).map_or(0, |m| m.len());
    same && std::fs::metadata(engine_dir.join(NAME)).is_ok_and(|m| m.len() == size)
}

/// `game_exe` copied into `engine_dir` as `GTAVI.exe`.
pub fn make(game_exe: &Path, engine_dir: &Path) -> Result<(), String> {
    let want = origin(game_exe)?;
    let part = engine_dir.join("GTAVI.exe.parte");
    std::fs::copy(game_exe, &part).map_err(|e| format!("cópia de {}: {e}", game_exe.display()))?;
    let to = engine_dir.join(NAME);
    let _ = std::fs::remove_file(&to);
    std::fs::rename(&part, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    std::fs::write(engine_dir.join(ORIGIN), want + "\r\n").map_err(|e| format!("{ORIGIN}: {e}"))
}

/// `<where>|<size>|<date>` of the title's program.
fn origin(game_exe: &Path) -> Result<String, String> {
    let m = std::fs::metadata(game_exe).map_err(|e| format!("{}: {e}", game_exe.display()))?;
    let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Ok(format!("{}|{}|{when}", game_exe.display(), m.len()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_copy_is_made_once_and_again_when_the_program_changes() {
        let dir = std::env::temp_dir().join(format!("wtv-gtavi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let game = dir.join("game_scarlett_master.exe");
        std::fs::write(&game, b"MZ teste").unwrap();
        assert!(!super::up_to_date(&game, &dir));
        super::make(&game, &dir).unwrap();
        assert!(super::up_to_date(&game, &dir));
        assert_eq!(std::fs::read(dir.join(super::NAME)).unwrap(), b"MZ teste");
        std::fs::write(&game, b"MZ outro maior").unwrap();
        assert!(!super::up_to_date(&game, &dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
