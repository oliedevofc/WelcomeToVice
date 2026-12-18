//! Welcome to Vice: the launcher's keys as the core's.
//!
//! The launcher (and the `config.cmd` it starts from) names its settings
//! `VICTORY_*`; the core reads `LARP_*`. Here, at the very start, before any
//! thread, each key the launcher gives is copied to the core's name, unless
//! that one is already set (a `LARP_*` given by hand wins).
//!
//! Only what opens the game goes across: the folders, the screen size and
//! the window. The picture options (upscaler, frame generation, quality) do
//! not: an environment variable fixes an option in the game's menu, and
//! those are chosen there.

/// The launcher's key, the core's key, and how the value changes.
const KEYS: [(&str, &str, fn(&str) -> String); 7] = [
    ("VICTORY_DATA_DIR", "LARP_DATA_DIR", same),
    // The core's cache goes into a folder of its own: what our old engine
    // left in the launcher's cache is of another format.
    ("VICTORY_CACHE_DIR", "LARP_CACHE_DIR", core_cache),
    ("VICTORY_GAME_DIR", "LARP_GAME_DIR", same),
    // The launcher's Streamline folder holds the DLSS models and the
    // interposer: the core looks for both.
    ("VICTORY_STREAMLINE_DIR", "LARP_DLSS_PATH", same),
    ("VICTORY_STREAMLINE_DIR", "LARP_STREAMLINE_DIR", same),
    ("VICTORY_RESOLUTION", "LARP_RESOLUTION", same),
    // windowed, borderless, fullscreen: the same words on both sides.
    ("VICTORY_WINDOW_MODE", "LARP_DISPLAY_MODE", same),
];

fn same(value: &str) -> String {
    value.to_owned()
}

fn core_cache(value: &str) -> String {
    std::path::Path::new(value).join("nucleo-vodka").display().to_string()
}

/// Copies the launcher's keys to the core's. Call it first in `main`.
pub fn launcher_keys() {
    for (from, to, change) in KEYS {
        let Some(value) = std::env::var(from).ok().filter(|v| !v.trim().is_empty()) else { continue };
        if std::env::var_os(to).is_some_and(|v| !v.is_empty()) {
            continue;
        }
        // SAFETY: called at the start of `main`, before any thread is made.
        unsafe { std::env::set_var(to, change(value.trim())) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cache_gets_a_folder_of_its_own() {
        assert_eq!(super::core_cache(r"C:\x\cache"), r"C:\x\cache\nucleo-vodka");
    }
}
