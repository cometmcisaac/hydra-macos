//! The command that starts a Windows executable through CrossOver's Wine.
//!
//! `wine --bottle <name> --workdir <folder> <exe>` keeps the bottle and its
//! D3DMetal settings, and unlike handing the file to CrossOver.app it gives
//! Hydra the process id, the output and the exit code.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::wine::{default_application_roots, find_wine_binary, resolve_bottle_name, wine_search_roots};

/// The token a launch option uses to stand for the game's own command.
const COMMAND_PLACEHOLDER: &str = "%command%";

/// A resolved launch: what to run, with what arguments and environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchCommand {
    pub command: PathBuf,
    pub args: Vec<String>,
    /// Variables to add to the inherited environment.
    pub env: Vec<(String, String)>,
}

/// Splits a launch-options string the way a shell would for the common cases:
/// whitespace separates, single and double quotes group, a backslash escapes
/// the next character.
pub fn split_command_line(input: Option<&str>) -> Vec<String> {
    let Some(input) = input else {
        return Vec::new();
    };
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars();

    while let Some(character) = chars.next() {
        match character {
            '\\' => {
                if let Some(escaped) = chars.next() {
                    current.push(escaped);
                    started = true;
                }
            }
            '"' | '\'' if quote.is_none() => {
                quote = Some(character);
                started = true;
            }
            c if quote == Some(c) => quote = None,
            c if quote.is_none() && c.is_whitespace() => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        tokens.push(current);
    }
    tokens
}

fn is_variable_name(token: &str) -> bool {
    let mut characters = token.chars();
    match characters.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    characters.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether a launch option starts with `NAME=value` assignments, and where the
/// command begins.
fn leading_environment(tokens: &[String]) -> (Vec<(String, String)>, usize) {
    let mut environment = Vec::new();
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        let Some((name, value)) = token.split_once('=') else {
            break;
        };
        if name.is_empty() || !is_variable_name(name) {
            break;
        }
        environment.push((name.to_string(), value.to_string()));
        index += 1;
    }
    (environment, index)
}

/// The launch command for `executable`: CrossOver's Wine, its bottle when the
/// name is registered, and the game's launch options applied.
pub fn build_command(
    wine: &Path,
    bottle_name: Option<&str>,
    prefix: &Path,
    executable: &str,
    launch_options: Option<&str>,
) -> LaunchCommand {
    let mut args = Vec::new();
    if let Some(name) = bottle_name {
        args.push("--bottle".to_string());
        args.push(name.to_string());
    }
    let workdir = Path::new(executable)
        .parent()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    args.push("--workdir".to_string());
    args.push(workdir);
    args.push(executable.to_string());

    let tokens = split_command_line(launch_options);
    let mut environment = Vec::new();
    let (command, arguments) = if tokens.is_empty() {
        (wine.to_path_buf(), args)
    } else if !tokens.iter().any(|token| token == COMMAND_PLACEHOLDER) {
        let mut arguments = args;
        arguments.extend(tokens);
        (wine.to_path_buf(), arguments)
    } else {
        let expanded: Vec<String> = tokens
            .iter()
            .flat_map(|token| {
                if token == COMMAND_PLACEHOLDER {
                    let mut replaced = vec![wine.to_string_lossy().into_owned()];
                    replaced.extend(args.clone());
                    replaced
                } else {
                    vec![token.clone()]
                }
            })
            .collect();
        let (assigned, start) = leading_environment(&expanded);
        environment = assigned;
        match expanded.get(start) {
            Some(command) => (
                PathBuf::from(command),
                expanded[start + 1..].to_vec(),
            ),
            None => (wine.to_path_buf(), args),
        }
    };

    if bottle_name.is_none() {
        environment.push((
            "WINEPREFIX".to_string(),
            prefix.to_string_lossy().into_owned(),
        ));
    }

    LaunchCommand {
        command,
        args: arguments,
        env: environment,
    }
}

/// The user's home folder.
pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Called once the game process exits, with its status. Runs on the thread
/// that waited for it.
pub type ExitHook = Box<dyn FnOnce(&std::process::ExitStatus) + Send>;

/// Starts the game through CrossOver's Wine and returns its process id. The
/// child's output is logged when it exits — a failed launch is visible instead
/// of silent — and `on_exit` runs first, so it can undo per-launch changes.
pub fn launch_with_wine(
    executable: &str,
    prefix: &Path,
    launch_options: Option<&str>,
    on_exit: Option<ExitHook>,
) -> std::io::Result<Option<u32>> {
    let home = home();
    let Some(wine) = find_wine_binary(&default_application_roots(&home)) else {
        log::warn!("[CrossOver] Could not find the CrossOver Wine binary");
        return Ok(None);
    };
    let bottle = resolve_bottle_name(prefix, &wine_search_roots(&home));
    let command = build_command(&wine, bottle.as_deref(), prefix, executable, launch_options);
    log::info!(
        "[CrossOver] Launching {executable} with {:?} {bottle:?}",
        command.command
    );

    let child = Command::new(&command.command)
        .args(&command.args)
        .envs(command.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = child.id();

    std::thread::spawn(move || {
        let output = child.wait_with_output();
        match output {
            Ok(output) => {
                match &output.status.success() {
                    true => log::info!("[CrossOver] Wine exited"),
                    false => {
                        let tail: Vec<String> = String::from_utf8_lossy(&output.stderr)
                            .lines()
                            .rev()
                            .take(40)
                            .map(str::to_string)
                            .collect();
                        log::error!(
                            "[CrossOver] Wine exited with {:?}: {}",
                            output.status,
                            tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
                        );
                    }
                }
                if let Some(on_exit) = on_exit {
                    on_exit(&output.status);
                }
            }
            Err(error) => log::error!("[CrossOver] Could not wait for Wine: {error}"),
        }
    });

    Ok(Some(pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_launch_options() {
        assert_eq!(
            split_command_line(Some("-windowed -name \"a b\" 'c d'")),
            vec!["-windowed", "-name", "a b", "c d"]
        );
        assert!(split_command_line(None).is_empty());
        assert!(split_command_line(Some("   ")).is_empty());
    }

    #[test]
    fn appends_launch_options_after_the_executable() {
        let command = build_command(
            Path::new("/CrossOver/bin/wine"),
            Some("Steam-2"),
            Path::new("/bottles/Steam-2"),
            "/bottles/Steam-2/drive_c/Game/game.exe",
            Some("-windowed"),
        );
        assert_eq!(command.command, PathBuf::from("/CrossOver/bin/wine"));
        assert_eq!(
            command.args,
            vec![
                "--bottle",
                "Steam-2",
                "--workdir",
                "/bottles/Steam-2/drive_c/Game",
                "/bottles/Steam-2/drive_c/Game/game.exe",
                "-windowed"
            ]
        );
        assert!(command.env.is_empty());
    }

    #[test]
    fn a_placeholder_command_replaces_wine_and_can_set_variables() {
        let command = build_command(
            Path::new("/CrossOver/bin/wine"),
            None,
            Path::new("/bottles/Steam-2"),
            "/bottles/Steam-2/drive_c/Game/game.exe",
            Some("WINEDEBUG=-all %command% -dx11"),
        );
        assert_eq!(command.command, PathBuf::from("/CrossOver/bin/wine"));
        assert_eq!(
            command.args,
            vec![
                "--workdir",
                "/bottles/Steam-2/drive_c/Game",
                "/bottles/Steam-2/drive_c/Game/game.exe",
                "-dx11"
            ]
        );
        assert!(command
            .env
            .contains(&("WINEDEBUG".to_string(), "-all".to_string())));
        assert!(command
            .env
            .contains(&("WINEPREFIX".to_string(), "/bottles/Steam-2".to_string())));
    }
}
