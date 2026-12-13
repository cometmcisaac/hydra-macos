//! CrossOver bottles and Wine launches on macOS.
//!
//! Windows games on macOS run through CrossOver (Wine) or Steam Play. This
//! crate resolves which of those owns an executable, builds the command that
//! starts it, and applies a game's per-bottle graphics settings the only way
//! CrossOver honours them: by editing the bottle's `cxbottle.conf` before the
//! launch and restoring it afterwards.
//!
//! Everything here is plain path and process work, so it builds and is tested
//! on every platform; only the launch itself is used on macOS.

pub mod bottles;
pub mod launch;
pub mod runtime;
pub mod settings;
pub mod wine;

pub use bottles::{
    BottleResolution, default_bottle_roots, is_wine_prefix, list_bottles,
    resolve_bottle_for_executable,
};
pub use launch::{
    ExitHook, LaunchCommand, build_command, home, launch_with_wine, split_command_line,
};
pub use runtime::{Backend, Runtime, RuntimeInput, notproton_prefix, resolve_runtime};
pub use settings::{
    BottleState, CX_GRAPHICS_BACKEND, D3DM_ENABLE_METALFX, D3DM_MTL4, D3DM_SUPPORT_DXR,
    DXMT_ENABLE_NVEXT, GameCrossoverSettings, GraphicsBackend, MTL_HUD_ENABLED, WINEMSYNC,
    apply_for_launch, apply_to_bottle, apply_to_config, cpu_model, read_environment_variable,
    restore, restore_for_game, supports_ray_tracing,
};
pub use wine::{find_wine_binary, resolve_bottle_name};
