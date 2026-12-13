//! Where CrossOver keeps bottles, and which bottle holds an executable.
//!
//! A bottle is a Wine prefix with extra CrossOver files, so "is this a
//! bottle" is "is this a usable prefix": `system.reg`, `user.reg` and
//! `userdef.reg` next to `drive_c` and `dosdevices`.

use std::path::{Path, PathBuf};

/// The files every Wine prefix (and so every bottle) has.
const REQUIRED_PREFIX_FILES: [&str; 3] = ["system.reg", "user.reg", "userdef.reg"];
/// The folders every Wine prefix has.
const REQUIRED_PREFIX_DIRECTORIES: [&str; 2] = ["dosdevices", "drive_c"];

/// Where CrossOver keeps bottles: the Preview build defaults to `~/CXPBottles`,
/// the release build to Application Support.
pub fn default_bottle_roots(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join("CXPBottles"),
        home.join("Library/Application Support/CrossOver/Bottles"),
    ]
}

/// Whether a folder looks like a Wine prefix (which a bottle is).
pub fn is_wine_prefix(path: &Path) -> bool {
    REQUIRED_PREFIX_FILES.iter().all(|name| path.join(name).is_file())
        && REQUIRED_PREFIX_DIRECTORIES
            .iter()
            .all(|name| path.join(name).is_dir())
}

/// `path` with its links resolved, or the absolute path when it does not
/// exist (Canonicalize fails on a missing path).
pub fn canonicalize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|dir| dir.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    })
}

/// Every bottle under the roots, canonicalized and sorted.
pub fn list_bottles(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut bottles: Vec<PathBuf> = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let candidate = root.join(&name);
            if candidate.is_dir() && is_wine_prefix(&candidate) {
                let canonical = canonicalize(&candidate);
                if !bottles.contains(&canonical) {
                    bottles.push(canonical);
                }
            }
        }
    }
    bottles.sort();
    bottles
}

/// The outcome of looking for an executable's bottle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BottleResolution {
    /// One bottle contains the executable.
    Found(PathBuf),
    /// Several do, equally specifically: Hydra cannot know which runs it.
    Ambiguous(Vec<PathBuf>),
    /// No bottle contains it.
    None,
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    child == parent || child.strip_prefix(parent).is_ok()
}

/// The host folders a bottle can see as drives: its own `drive_c` plus the
/// drives mapped through `dosdevices`. The catch-all `z:` -> `/` every bottle
/// has, and raw devices, say nothing about where a game lives.
fn visible_directories(bottle: &Path) -> Vec<PathBuf> {
    let mut directories = vec![canonicalize(&bottle.join("drive_c"))];
    let dosdevices = bottle.join("dosdevices");
    let Ok(entries) = std::fs::read_dir(&dosdevices) else {
        return directories;
    };
    for entry in entries.flatten() {
        let link = dosdevices.join(entry.file_name());
        let Ok(metadata) = std::fs::symlink_metadata(&link) else {
            continue;
        };
        if !metadata.file_type().is_symlink() {
            continue;
        }
        let Ok(target) = std::fs::read_link(&link) else {
            continue;
        };
        let absolute = if target.is_absolute() {
            target
        } else {
            dosdevices.join(target)
        };
        if absolute.parent().is_none() {
            // The filesystem root (a drive-z mapping), not a game's folder.
            continue;
        }
        if absolute.starts_with("/dev/") {
            continue;
        }
        let canonical = canonicalize(&absolute);
        if !directories.contains(&canonical) {
            directories.push(canonical);
        }
    }
    directories
}

/// The bottle a Windows executable belongs to: the one whose `drive_c` or
/// mapped drive contains it, most specific (longest) match first. Two bottles
/// tying means Hydra cannot tell which one runs the game.
pub fn resolve_bottle_for_executable(executable: &str, roots: &[PathBuf]) -> BottleResolution {
    let executable = canonicalize(Path::new(executable));
    let mut best_length: i64 = -1;
    let mut matches: Vec<PathBuf> = Vec::new();

    for bottle in list_bottles(roots) {
        let bottle_best = visible_directories(&bottle)
            .into_iter()
            .filter(|directory| is_inside(&executable, directory))
            .map(|directory| directory.as_os_str().len() as i64)
            .max()
            .unwrap_or(-1);
        if bottle_best < 0 {
            continue;
        }
        if bottle_best > best_length {
            best_length = bottle_best;
            matches = vec![bottle];
        } else if bottle_best == best_length {
            matches.push(bottle);
        }
    }

    match matches.len() {
        0 => BottleResolution::None,
        1 => BottleResolution::Found(matches.remove(0)),
        _ => BottleResolution::Ambiguous(matches),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn prefix(root: &Path) -> PathBuf {
        let path = root.join("Steam-2");
        fs::create_dir_all(path.join("drive_c/Program Files/Game")).unwrap();
        fs::create_dir_all(path.join("dosdevices")).unwrap();
        for name in REQUIRED_PREFIX_FILES {
            fs::write(path.join(name), "").unwrap();
        }
        path
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-crossover-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn recognises_a_bottle_and_finds_its_game() {
        let root = scratch("bottle");
        let bottle = prefix(&root);
        assert!(is_wine_prefix(&bottle));
        let executable = bottle.join("drive_c/Program Files/Game/game.exe");
        fs::write(&executable, "").unwrap();

        // macOS links /var to /private/var, and resolution canonicalizes.
        assert_eq!(
            resolve_bottle_for_executable(executable.to_str().unwrap(), std::slice::from_ref(&root)),
            BottleResolution::Found(canonicalize(&bottle))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_without_prefix_files_is_not_a_bottle() {
        let root = scratch("plain");
        let plain = root.join("Documents");
        fs::create_dir_all(plain.join("drive_c")).unwrap();
        assert!(!is_wine_prefix(&plain));
        assert!(list_bottles(std::slice::from_ref(&root)).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_executable_outside_every_bottle_has_no_bottle() {
        let root = scratch("outside");
        prefix(&root);
        let elsewhere = root.join("elsewhere.exe");
        fs::write(&elsewhere, "").unwrap();
        assert_eq!(
            resolve_bottle_for_executable(elsewhere.to_str().unwrap(), std::slice::from_ref(&root)),
            BottleResolution::None
        );
        let _ = fs::remove_dir_all(root);
    }
}
