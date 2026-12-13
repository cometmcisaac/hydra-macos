//! A game's CrossOver graphics settings, and how they reach the bottle.
//!
//! CrossOver stores per-bottle settings as environment variables in
//! `cxbottle.conf` and its launcher overwrites whatever environment Hydra
//! passes at launch with those values. To make a per-game choice take effect,
//! Hydra edits the file directly and restores the previous contents once the
//! game exits.
//!
//! A `null` value (Rust `None`) means "leave this key alone" — the bottle's own
//! setting, which the user may have changed in CrossOver itself, stays as it
//! is. The renderer uses `None` the same way.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

/// The section of `cxbottle.conf` the settings live in.
const ENVIRONMENT_SECTION: &str = "[EnvironmentVariables]";

/// The graphics backend that draws Direct3D.
pub const CX_GRAPHICS_BACKEND: &str = "CX_GRAPHICS_BACKEND";
pub const WINEMSYNC: &str = "WINEMSYNC";
pub const D3DM_ENABLE_METALFX: &str = "D3DM_ENABLE_METALFX";
pub const DXMT_ENABLE_NVEXT: &str = "DXMT_ENABLE_NVEXT";
pub const D3DM_SUPPORT_DXR: &str = "D3DM_SUPPORT_DXR";
pub const D3DM_MTL4: &str = "D3DM_MTL4";
pub const MTL_HUD_ENABLED: &str = "MTL_HUD_ENABLED";

/// The backends `CX_GRAPHICS_BACKEND` accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsBackend {
    Dxmt,
    D3dMetal,
    Dxvk,
    Wined3d,
}

impl GraphicsBackend {
    /// In the order CrossOver's settings UI lists them.
    pub const ALL: [GraphicsBackend; 4] = [
        GraphicsBackend::Dxmt,
        GraphicsBackend::D3dMetal,
        GraphicsBackend::Dxvk,
        GraphicsBackend::Wined3d,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            GraphicsBackend::Dxmt => "dxmt",
            GraphicsBackend::D3dMetal => "d3dmetal",
            GraphicsBackend::Dxvk => "dxvk",
            GraphicsBackend::Wined3d => "wined3d",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|backend| backend.as_str() == value)
    }
}

/// One game's settings; `None` leaves the bottle's own value untouched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameCrossoverSettings {
    pub renderer: Option<GraphicsBackend>,
    /// `WINEMSYNC`: Wine's Mach semaphores, much faster than server calls.
    pub msync: Option<bool>,
    /// `D3DM_ENABLE_METALFX`: D3DMetal's upscaler.
    pub metal_fx: Option<bool>,
    /// `DXMT_ENABLE_NVEXT`: NVIDIA extensions under DXMT.
    pub nv_extensions: Option<bool>,
    /// `D3DM_SUPPORT_DXR`: hardware ray tracing. M3 and newer only.
    pub dxr: Option<bool>,
    /// `D3DM_MTL4`: Metal 4. Inert on CrossOver Preview 20261211+.
    pub mtl4: Option<bool>,
    /// `MTL_HUD_ENABLED`: Apple's Metal performance overlay.
    pub metal_hud: Option<bool>,
}

impl GameCrossoverSettings {
    /// Whether any key is set, i.e. whether the bottle has anything to change.
    pub fn has_any(&self) -> bool {
        self.renderer.is_some()
            || self.msync.is_some()
            || self.metal_fx.is_some()
            || self.nv_extensions.is_some()
            || self.dxr.is_some()
            || self.mtl4.is_some()
            || self.metal_hud.is_some()
    }

    /// The environment entries the settings want to control.
    pub fn environment_entries(&self) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        if let Some(renderer) = self.renderer {
            entries.push((CX_GRAPHICS_BACKEND.to_string(), renderer.as_str().to_string()));
        }
        let mut toggle = |key: &str, value: Option<bool>| {
            if let Some(value) = value {
                entries.push((key.to_string(), if value { "1" } else { "0" }.to_string()));
            }
        };
        toggle(WINEMSYNC, self.msync);
        toggle(D3DM_ENABLE_METALFX, self.metal_fx);
        toggle(DXMT_ENABLE_NVEXT, self.nv_extensions);
        toggle(D3DM_SUPPORT_DXR, self.dxr);
        toggle(D3DM_MTL4, self.mtl4);
        toggle(MTL_HUD_ENABLED, self.metal_hud);
        entries
    }

    /// Reads the settings from a game record's `crossoverSettings` field.
    /// A malformed record can never break the launch path: anything that is not
    /// the expected shape reads as "not set".
    pub fn from_value(value: &Value) -> Self {
        let toggle = |key: &str| value.get(key).and_then(Value::as_bool);
        Self {
            renderer: value
                .get("renderer")
                .and_then(Value::as_str)
                .and_then(GraphicsBackend::parse),
            msync: toggle("msync"),
            metal_fx: toggle("metalFx"),
            nv_extensions: toggle("nvExtensions"),
            dxr: toggle("dxr"),
            mtl4: toggle("mtl4"),
            metal_hud: toggle("metalHud"),
        }
    }

    /// The `crossoverSettings` object the game record stores.
    pub fn to_value(&self) -> Value {
        let toggle = |value: Option<bool>| value.map(Value::Bool).unwrap_or(Value::Null);
        serde_json::json!({
            "renderer": self.renderer.map(GraphicsBackend::as_str).unwrap_or(""),
            "msync": toggle(self.msync),
            "metalFx": toggle(self.metal_fx),
            "nvExtensions": toggle(self.nv_extensions),
            "dxr": toggle(self.dxr),
            "mtl4": toggle(self.mtl4),
            "metalHud": toggle(self.metal_hud),
        })
    }
}

/// Serializes one entry the way CrossOver writes them: `"KEY" = "value";`.
fn serialize_entry(key: &str, value: &str) -> String {
    format!("\"{key}\" = \"{value}\";")
}

/// Reads a quoted string at the start of `input`, returning it and the rest of
/// the line. A backslash escapes the next character, as in CrossOver's file.
fn parse_quoted(input: &str) -> Option<(String, &str)> {
    let input = input.strip_prefix('"')?;
    let mut value = String::new();
    let mut characters = input.char_indices();
    while let Some((index, character)) = characters.next() {
        match character {
            '\\' => {
                let (_, escaped) = characters.next()?;
                value.push(escaped);
            }
            '"' => return Some((value, &input[index + 1..])),
            _ => value.push(character),
        }
    }
    None
}

/// Parses a `"KEY" = "value";` line (whitespace anywhere, `;` optional).
fn parse_assignment(line: &str) -> Option<(String, String)> {
    let (key, rest) = parse_quoted(line.trim_start())?;
    let rest = rest.trim_start().strip_prefix('=')?.trim_start();
    let (value, rest) = parse_quoted(rest)?;
    let rest = rest.trim_start().strip_prefix(';').unwrap_or(rest).trim();
    rest.is_empty().then_some((key, value))
}

/// The indentation of `line`, kept so a rewritten statement stays aligned.
fn indentation(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, character)| !character.is_whitespace())
        .map(|(index, _)| index)
        .unwrap_or(line.len());
    &line[..end]
}

/// Adds or replaces entries in a bottle config's `[EnvironmentVariables]`
/// section. The section is created when missing; keys are only touched inside
/// it, and a key that already has a line is rewritten in place so CrossOver can
/// never see two conflicting statements for it.
pub fn insert_environment_entries(content: &str, entries: &[(String, String)]) -> String {
    if entries.is_empty() {
        return content.to_string();
    }

    let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();
    let Some(section) = lines
        .iter()
        .position(|line| line.trim() == ENVIRONMENT_SECTION)
    else {
        let separator = if content.is_empty() || content.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let serialized: Vec<String> = entries
            .iter()
            .map(|(key, value)| serialize_entry(key, value))
            .collect();
        return format!(
            "{content}{separator}{ENVIRONMENT_SECTION}\n{}\n",
            serialized.join("\n")
        );
    };

    let end = lines[section + 1..]
        .iter()
        .position(|line| line.trim_start().starts_with('['))
        .map(|offset| section + 1 + offset)
        .unwrap_or(lines.len());

    let mut remaining: Vec<(String, String)> = entries.to_vec();
    for line in lines.iter_mut().take(end).skip(section + 1) {
        let Some((key, _)) = parse_assignment(line) else {
            continue;
        };
        let Some(position) = remaining.iter().position(|(candidate, _)| *candidate == key) else {
            continue;
        };
        let (key, value) = remaining.remove(position);
        *line = format!("{}{}", indentation(line), serialize_entry(&key, &value));
    }

    if !remaining.is_empty() {
        let serialized: Vec<String> = remaining
            .iter()
            .map(|(key, value)| serialize_entry(key, value))
            .collect();
        lines.splice(section + 1..section + 1, serialized);
    }

    lines.join("\n")
}

/// Applies a game's settings to a bottle config's text.
pub fn apply_to_config(content: &str, settings: &GameCrossoverSettings) -> String {
    insert_environment_entries(content, &settings.environment_entries())
}

/// The value of `key` in the config's `[EnvironmentVariables]` section, if any.
pub fn read_environment_variable(content: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for line in content.split('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == ENVIRONMENT_SECTION;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((candidate, value)) = parse_assignment(line)
            && candidate == key
        {
            return Some(value);
        }
    }
    None
}

/// A bottle config as it was before a launch, so the game's settings can be
/// rolled back verbatim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BottleState {
    pub bottle: PathBuf,
    pub config_path: PathBuf,
    pub original: String,
}

/// The bottle config file.
pub fn config_path(bottle: &Path) -> PathBuf {
    bottle.join("cxbottle.conf")
}

/// Writes through a temporary file so a crash cannot leave a truncated bottle
/// behind.
fn write_atomically(path: &Path, content: &str) -> std::io::Result<()> {
    let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), now_ms()));
    std::fs::write(&temporary, content)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0)
}

/// Applies the settings to the bottle's config, returning what is needed to
/// restore it. `None` means there is nothing to do: no settings, or no config
/// file to edit. Errors are only reported when an existing config cannot be
/// written.
pub fn apply_to_bottle(
    bottle: &Path,
    settings: &GameCrossoverSettings,
) -> Option<BottleState> {
    let path = config_path(bottle);
    let Ok(original) = std::fs::read_to_string(&path) else {
        log::info!(
            "[CrossOver] Skipped settings: no bottle config file at {}",
            path.display()
        );
        return None;
    };

    let updated = apply_to_config(&original, settings);
    if updated != original {
        if let Err(error) = write_atomically(&path, &updated) {
            log::error!(
                "[CrossOver] Could not write {}: {error}",
                path.display()
            );
            return None;
        }
        log::info!(
            "[CrossOver] Applied settings to {}: {:?}",
            path.display(),
            settings
                .environment_entries()
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
        );
    }

    Some(BottleState {
        bottle: bottle.to_path_buf(),
        config_path: path,
        original,
    })
}

/// Writes the pre-launch contents back. Best effort: the game is already
/// exiting, and CrossOver regenerates anything missing on the next run.
pub fn restore(state: &BottleState) {
    if let Err(error) = write_atomically(&state.config_path, &state.original) {
        log::warn!(
            "[CrossOver] Could not restore {}: {error}",
            state.config_path.display()
        );
    }
}

/// Per game, the bottle state Hydra changed at launch, so it can be put back
/// when the game exits. Games sharing a bottle are restored in exit order;
/// CrossOver reads the config at startup only, so the last writer wins for the
/// next launch either way.
fn pending() -> &'static Mutex<HashMap<String, BottleState>> {
    static PENDING: OnceLock<Mutex<HashMap<String, BottleState>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Applies a game's settings before the launch. Returns whether the bottle was
/// edited.
pub fn apply_for_launch(
    game_key: &str,
    bottle: &Path,
    settings: Option<&GameCrossoverSettings>,
) -> bool {
    let Some(settings) = settings.filter(|settings| settings.has_any()) else {
        log::info!("[CrossOver] No per-game settings set; bottle left as-is");
        return false;
    };
    let Some(state) = apply_to_bottle(bottle, settings) else {
        return false;
    };
    pending()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(game_key.to_string(), state);
    true
}

/// Puts the bottle back to its pre-launch contents after the game exits.
pub fn restore_for_game(game_key: &str) {
    let state = pending()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(game_key);
    let Some(state) = state else {
        return;
    };
    restore(&state);
    log::info!(
        "[CrossOver] Restored {} after game exit",
        state.config_path.display()
    );
}

/// Whether the CPU can do hardware ray tracing: it arrived with Apple's M3, so
/// M1 and M2 cannot. Anything that is not an Apple-silicon model name (Intel
/// Macs, unexpected formats) is treated as supported, and the setting is only
/// hidden when it certainly cannot work.
pub fn supports_ray_tracing(cpu_model: &str) -> bool {
    let Some(rest) = cpu_model.trim().strip_prefix("Apple M") else {
        return true;
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    match digits.parse::<u32>() {
        Ok(generation) => generation >= 3,
        Err(_) => true,
    }
}

/// The CPU's marketing name, e.g. "Apple M3 Max" (`sysctl`'s brand string).
pub fn cpu_model() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "[Bottle]\nName = Steam-2\n\n[EnvironmentVariables]\n\"WINEMSYNC\" = \"0\";\n\"KEEP\" = \"yes\";\n\n[Other]\n\"WINEMSYNC\" = \"9\";\n";

    #[test]
    fn replaces_values_in_place_and_leaves_other_sections_alone() {
        let settings = GameCrossoverSettings {
            msync: Some(true),
            renderer: Some(GraphicsBackend::D3dMetal),
            ..GameCrossoverSettings::default()
        };
        let updated = apply_to_config(CONFIG, &settings);
        assert_eq!(
            read_environment_variable(&updated, WINEMSYNC).as_deref(),
            Some("1")
        );
        assert_eq!(
            read_environment_variable(&updated, CX_GRAPHICS_BACKEND).as_deref(),
            Some("d3dmetal")
        );
        assert_eq!(read_environment_variable(&updated, "KEEP").as_deref(), Some("yes"));
        // The unrelated section is byte-for-byte untouched.
        assert!(updated.ends_with("[Other]\n\"WINEMSYNC\" = \"9\";\n"));
        // The replaced statement was rewritten, not duplicated.
        assert_eq!(updated.matches("\"WINEMSYNC\"").count(), 2);
    }

    #[test]
    fn creates_the_section_when_missing() {
        let settings = GameCrossoverSettings {
            metal_fx: Some(false),
            ..GameCrossoverSettings::default()
        };
        let updated = apply_to_config("[Bottle]\nName = Steam-2\n", &settings);
        assert_eq!(
            read_environment_variable(&updated, D3DM_ENABLE_METALFX).as_deref(),
            Some("0")
        );
        assert!(updated.starts_with("[Bottle]\nName = Steam-2\n"));
        assert!(updated.contains("\n[EnvironmentVariables]\n\"D3DM_ENABLE_METALFX\" = \"0\";\n"));
    }

    #[test]
    fn no_settings_is_a_no_op() {
        let settings = GameCrossoverSettings::default();
        assert_eq!(apply_to_config(CONFIG, &settings), CONFIG);
        assert!(!settings.has_any());
    }

    #[test]
    fn settings_round_trip_through_json() {
        let settings = GameCrossoverSettings {
            renderer: Some(GraphicsBackend::Dxmt),
            msync: Some(true),
            metal_hud: Some(false),
            ..GameCrossoverSettings::default()
        };
        assert_eq!(
            GameCrossoverSettings::from_value(&settings.to_value()),
            settings
        );
        assert_eq!(
            GameCrossoverSettings::from_value(&serde_json::json!({
                "renderer": "not-a-backend",
                "msync": "yes"
            })),
            GameCrossoverSettings::default()
        );
    }

    #[test]
    fn reads_only_the_environment_section() {
        assert_eq!(read_environment_variable(CONFIG, "WINEMSYNC").as_deref(), Some("0"));
        assert_eq!(read_environment_variable(CONFIG, "MISSING"), None);
        assert_eq!(
            read_environment_variable("\"WINEMSYNC\" = \"4\";", "WINEMSYNC"),
            None
        );
    }

    #[test]
    fn ray_tracing_needs_m3_or_newer() {
        assert!(supports_ray_tracing("Apple M3 Max"));
        assert!(supports_ray_tracing("Apple M4"));
        assert!(!supports_ray_tracing("Apple M1 Pro"));
        assert!(!supports_ray_tracing("Apple M2"));
        assert!(supports_ray_tracing("Intel(R) Core(TM) i9-9880H CPU @ 2.30GHz"));
    }

    #[test]
    fn applies_and_restores_a_bottle() {
        let dir = std::env::temp_dir().join(format!(
            "hydra-crossover-settings-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(config_path(&dir), CONFIG).unwrap();

        let settings = GameCrossoverSettings {
            dxr: Some(true),
            ..GameCrossoverSettings::default()
        };
        assert!(apply_for_launch("steam:1903340", &dir, Some(&settings)));
        let launched = std::fs::read_to_string(config_path(&dir)).unwrap();
        assert_eq!(
            read_environment_variable(&launched, D3DM_SUPPORT_DXR).as_deref(),
            Some("1")
        );

        restore_for_game("steam:1903340");
        assert_eq!(std::fs::read_to_string(config_path(&dir)).unwrap(), CONFIG);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_bottle_without_a_config_is_left_alone() {
        let dir = std::env::temp_dir().join(format!(
            "hydra-crossover-noconfig-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = GameCrossoverSettings {
            msync: Some(true),
            ..GameCrossoverSettings::default()
        };
        assert!(apply_to_bottle(&dir, &settings).is_none());
        assert!(!apply_for_launch("steam:1", &dir, Some(&settings)));
        let _ = std::fs::remove_dir_all(dir);
    }
}
