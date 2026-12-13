//! How a Windows executable runs on macOS, and which Wine prefix its saves
//! live in.
//!
//! The backend decides both how Hydra launches the game and which prefix its
//! cloud saves sync with, so one decision feeds both:
//!
//! - `steam`: installed in a Mac Steam library; Steam Play (NotProton) runs it
//! - `crossover`: runs in a CrossOver bottle, chosen by the user or detected
//! - `steam-shortcut`: registered as a non-Steam shortcut for Steam Play
//! - `default-handler`: opened with whatever app handles `.exe`; no prefix

use std::path::{Path, PathBuf};

use crate::bottles::{
    BottleResolution, canonicalize, default_bottle_roots, is_wine_prefix,
    resolve_bottle_for_executable,
};

/// Which layer runs the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Steam,
    CrossOver,
    SteamShortcut,
    DefaultHandler,
}

/// The decision, with the prefix the game's saves live in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    pub backend: Backend,
    pub prefix: Option<PathBuf>,
    /// Set when several bottles could own the executable.
    pub ambiguous_bottles: Vec<PathBuf>,
}

/// What the game record and Steam installation say about an executable.
pub struct RuntimeInput<'a> {
    pub shop: &'a str,
    pub object_id: &'a str,
    pub executable: &'a str,
    /// `winePrefixPath` saved on the game record, if any.
    pub game_wine_prefix: Option<&'a str>,
    pub steam_path: Option<&'a str>,
    /// Set only when the game is verified to be in a Mac Steam library.
    pub steam_library_prefix: Option<&'a str>,
}

/// Prefixes Hydra derived for Steam Play are re-derived on every launch, so
/// only a prefix outside Steam's compatdata counts as the user's own choice.
fn is_steam_compatdata(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    text.contains("/steamapps/compatdata/")
}

/// `(library root, app id)` of a Steam Play prefix.
fn compatdata_prefix(library_root: &Path, app_id: &str) -> PathBuf {
    library_root
        .join("steamapps")
        .join("compatdata")
        .join(app_id)
        .join("pfx")
}

/// The Steam library holding a game, from any file inside its install folder.
fn library_root_of(executable: &str) -> Option<PathBuf> {
    let normalized = executable.replace('\\', "/");
    let marker = "/steamapps/common/";
    let index = normalized.to_ascii_lowercase().find(marker)?;
    Some(PathBuf::from(&normalized[..index]))
}

/// The CRC-32 (IEEE) of a string.
fn crc32(input: &str) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in input.bytes() {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// The app id Hydra gives a non-Steam shortcut.
pub fn shortcut_app_id(shop: &str, object_id: &str) -> u32 {
    crc32(&format!("hydra:{shop}:{object_id}")) | 0x8000_0000
}

/// Where Steam Play keeps the prefix for a game, as a real app id for Steam
/// games and as a Hydra shortcut id for everything else.
pub fn notproton_prefix(
    shop: &str,
    object_id: &str,
    executable: Option<&str>,
    steam_path: Option<&Path>,
) -> Option<PathBuf> {
    if shop == "steam" {
        let library = executable
            .and_then(library_root_of)
            .or_else(|| steam_path.map(Path::to_path_buf))?;
        return Some(compatdata_prefix(&library, object_id));
    }
    let steam_path = steam_path?;
    Some(compatdata_prefix(
        steam_path,
        &shortcut_app_id(shop, object_id).to_string(),
    ))
}

fn resolve_with(
    input: &RuntimeInput<'_>,
    resolve_bottle: &dyn Fn(&str) -> BottleResolution,
    is_prefix: &dyn Fn(&Path) -> bool,
) -> Runtime {
    if let Some(prefix) = input.steam_library_prefix {
        return Runtime {
            backend: Backend::Steam,
            prefix: Some(PathBuf::from(prefix)),
            ambiguous_bottles: Vec::new(),
        };
    }

    if let Some(chosen) = input.game_wine_prefix.filter(|prefix| !prefix.is_empty()) {
        let path = PathBuf::from(chosen);
        if !is_steam_compatdata(&path) && is_prefix(&path) {
            return Runtime {
                backend: Backend::CrossOver,
                prefix: Some(path),
                ambiguous_bottles: Vec::new(),
            };
        }
    }

    match resolve_bottle(input.executable) {
        BottleResolution::Found(bottle) => Runtime {
            backend: Backend::CrossOver,
            prefix: Some(bottle),
            ambiguous_bottles: Vec::new(),
        },
        resolution => {
            let ambiguous_bottles = match resolution {
                BottleResolution::Ambiguous(candidates) => candidates,
                _ => Vec::new(),
            };
            if input.shop == "steam" {
                Runtime {
                    backend: Backend::DefaultHandler,
                    prefix: None,
                    ambiguous_bottles,
                }
            } else {
                Runtime {
                    backend: Backend::SteamShortcut,
                    prefix: notproton_prefix(
                        input.shop,
                        input.object_id,
                        Some(input.executable),
                        input.steam_path.map(Path::new),
                    ),
                    ambiguous_bottles,
                }
            }
        }
    }
}

/// Decides how the game runs, reading the bottle roots and Steam Play layout
/// from the system.
pub fn resolve_runtime(input: &RuntimeInput<'_>) -> Runtime {
    let home = crate::launch::home();
    resolve_with(
        input,
        &|executable| resolve_bottle_for_executable(executable, &default_bottle_roots(&home)),
        &|prefix| is_wine_prefix(&canonicalize(prefix)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(shop: &'a str, game_wine_prefix: Option<&'a str>) -> RuntimeInput<'a> {
        RuntimeInput {
            shop,
            object_id: "1903340",
            executable: "/Games/Clair Obscur/ClairObscur.exe",
            game_wine_prefix,
            steam_path: Some("/Steam"),
            steam_library_prefix: None,
        }
    }

    fn no_bottle(_: &str) -> BottleResolution {
        BottleResolution::None
    }

    #[test]
    fn a_chosen_bottle_wins_over_detection() {
        let runtime = resolve_with(
            &input("steam", Some("/bottles/Steam-2")),
            &|_| panic!("detection must not run"),
            &|_| true,
        );
        assert_eq!(runtime.backend, Backend::CrossOver);
        assert_eq!(runtime.prefix, Some(PathBuf::from("/bottles/Steam-2")));
    }

    #[test]
    fn a_steam_play_prefix_is_not_a_user_choice() {
        let runtime = resolve_with(
            &input("steam", Some("/Steam/steamapps/compatdata/1903340/pfx")),
            &no_bottle,
            &|_| true,
        );
        assert_eq!(runtime.backend, Backend::DefaultHandler);
        assert_eq!(runtime.prefix, None);
    }

    #[test]
    fn a_detected_bottle_beats_the_shortcut_fallback() {
        let runtime = resolve_with(
            &input("gog", None),
            &|_| BottleResolution::Found(PathBuf::from("/bottles/Games")),
            &|_| true,
        );
        assert_eq!(runtime.backend, Backend::CrossOver);
        assert_eq!(runtime.prefix, Some(PathBuf::from("/bottles/Games")));
    }

    #[test]
    fn a_non_steam_game_without_a_bottle_runs_as_a_shortcut() {
        let runtime = resolve_with(&input("gog", None), &no_bottle, &|_| true);
        assert_eq!(runtime.backend, Backend::SteamShortcut);
        let app_id = shortcut_app_id("gog", "1903340");
        assert_eq!(
            runtime.prefix,
            Some(
                PathBuf::from("/Steam/steamapps/compatdata")
                    .join(app_id.to_string())
                    .join("pfx")
            )
        );
    }

    #[test]
    fn steam_games_use_their_library_compatdata() {
        let mut steam = input("steam", None);
        steam.steam_library_prefix = Some("/Volumes/Games/steamapps/compatdata/1903340/pfx");
        let runtime = resolve_with(&steam, &no_bottle, &|_| true);
        assert_eq!(runtime.backend, Backend::Steam);
        assert_eq!(
            runtime.prefix,
            Some(PathBuf::from("/Volumes/Games/steamapps/compatdata/1903340/pfx"))
        );
    }

    #[test]
    fn finds_the_library_from_the_executable() {
        assert_eq!(
            notproton_prefix(
                "steam",
                "1903340",
                Some("/Volumes/Games/steamapps/common/Clair Obscur/game.exe"),
                Some(Path::new("/Steam")),
            ),
            Some(PathBuf::from("/Volumes/Games/steamapps/compatdata/1903340/pfx"))
        );
    }
}
