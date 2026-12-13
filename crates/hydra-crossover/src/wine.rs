//! CrossOver's `wine` binary, and the bottle name its `--bottle` flag takes.
//!
//! Hydra spawns the Wine binary inside the CrossOver app bundle itself rather
//! than handing the executable to CrossOver.app: a wedged launch queue in the
//! app swallows the launch without an error, while a spawned `wine` keeps the
//! same bottle and the same D3DMetal settings and reports its output and exit
//! code.

use std::path::{Path, PathBuf};

use crate::bottles::canonicalize;

/// The launcher inside a CrossOver app bundle.
const WINE_RELATIVE_PATH: [&str; 5] = ["Contents", "SharedSupport", "CrossOver", "bin", "wine"];

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// `/Applications` and `~/Applications`.
pub fn default_application_roots(home: &Path) -> Vec<PathBuf> {
    vec![PathBuf::from("/Applications"), home.join("Applications")]
}

fn looks_like_crossover(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("crossover") && lower.ends_with(".app")
}

/// Release before Preview before any other bundle name.
fn preference(name: &str) -> u8 {
    match name {
        "CrossOver.app" => 0,
        "CrossOver Preview.app" => 1,
        _ => 2,
    }
}

/// The `wine` launcher of an installed CrossOver, preferring the release app
/// over previews.
pub fn find_wine_binary(application_roots: &[PathBuf]) -> Option<PathBuf> {
    let mut bundles: Vec<PathBuf> = Vec::new();
    for root in application_roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let path = root.join(name.as_ref());
            if path.is_dir() && looks_like_crossover(&name) {
                bundles.push(path);
            }
        }
    }
    bundles.sort_by(|left, right| {
        let left_name = left.file_name().unwrap_or_default().to_string_lossy();
        let right_name = right.file_name().unwrap_or_default().to_string_lossy();
        preference(&left_name)
            .cmp(&preference(&right_name))
            .then_with(|| left.cmp(right))
    });
    bundles
        .into_iter()
        .map(|bundle| {
            WINE_RELATIVE_PATH
                .iter()
                .fold(bundle, |path, part| path.join(part))
        })
        .find(|wine| is_executable(wine))
}

/// Where `wine --bottle <name>` looks a bottle up. Not every root bottles are
/// discovered in: the Preview GUI keeps them under `~/CXPBottles`, but the Wine
/// binary only searches Application Support, where the others are registered
/// as symlinks. A name it cannot resolve fails the launch outright.
pub fn wine_search_roots(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join("Library/Application Support/CrossOver/Bottles"),
        PathBuf::from("/Library/Application Support/CrossOver/Bottles"),
    ]
}

/// The registered name of the bottle at `prefix`, if CrossOver can find it by
/// name. `None` means the caller must pass `WINEPREFIX` instead.
pub fn resolve_bottle_name(prefix: &Path, bottle_roots: &[PathBuf]) -> Option<String> {
    let canonical_prefix = canonicalize(prefix);
    for root in bottle_roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let candidate = root.join(name.as_ref());
            if canonicalize(&candidate) == canonical_prefix {
                return Some(name.into_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-crossover-wine-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_the_release_bundle_before_a_preview() {
        let root = scratch("apps");
        for name in ["CrossOver Preview.app", "CrossOver.app"] {
            let wine = WINE_RELATIVE_PATH
                .iter()
                .fold(root.join(name), |path, part| path.join(part));
            fs::create_dir_all(wine.parent().unwrap()).unwrap();
            fs::write(&wine, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let found = find_wine_binary(std::slice::from_ref(&root)).unwrap();
        assert!(found.starts_with(root.join("CrossOver.app")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolves_the_registered_bottle_name_by_canonical_path() {
        let home = scratch("home");
        let bottle = home.join("CXPBottles/Steam-2");
        fs::create_dir_all(&bottle).unwrap();
        let registered = wine_search_roots(&home)[0].join("Steam-2");
        fs::create_dir_all(registered.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&bottle, &registered).unwrap();

        assert_eq!(
            resolve_bottle_name(&bottle, &wine_search_roots(&home)),
            Some("Steam-2".to_string())
        );
        let _ = fs::remove_dir_all(home);
    }
}
