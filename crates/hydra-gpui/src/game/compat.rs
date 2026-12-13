//! The game options' Compatibility tab on Linux: the game's Wine prefix,
//! Winetricks, GameMode / MangoHud and the Proton version. The settings are
//! stored on the game record, where launches read them.
//!
//! `HYDRA_DEV_SHOW_COMPATIBILITY=1` shows the tab on other systems so its
//! layout can be checked.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, InteractiveElement, IntoElement, MotionDurationExt, PaintQuad,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    millis, point, prelude::*, px, svg,
};
use hydra_core::{library_actions, linux_compat};
use hydra_db::keys;
use serde_json::{Map, Value, json};

use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::dropdown::{self, Item};
use crate::components::selectable_text::SelectableText;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button, toast};
use crate::services::epic_linux::{self, GameCompatibility};
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// A Proton choice: its name, folder ("" is Auto) and where it comes from.
#[derive(Clone)]
struct ProtonOption {
    name: SharedString,
    path: String,
    description: SharedString,
}

#[derive(Default)]
struct State {
    shop: String,
    object_id: String,
    generation: u64,
    /// GameMode / MangoHud / Winetricks on PATH.
    gamemode: bool,
    mangohud: bool,
    winetricks: bool,
    proton: Vec<ProtonOption>,
    /// A managed Epic install's compatibility: the answer and the scope it
    /// was asked for, and the scope being asked.
    linux: Option<(String, Option<GameCompatibility>)>,
    linux_pending: Option<String>,
    /// The CPU's marketing name (macOS): gates the CrossOver DXR control.
    cpu_model: String,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn t(key: &str) -> SharedString {
    tr(key)
}

/// The tab shows on Linux only.
pub fn available() -> bool {
    cfg!(target_os = "linux") || std::env::var_os("HYDRA_DEV_SHOW_COMPATIBILITY").is_some()
}

/// The CrossOver variant of the tab on macOS (desktop window): the bottle
/// and the per-game CrossOver settings.
pub fn crossover_available() -> bool {
    cfg!(target_os = "macos")
}

fn record() -> Map<String, Value> {
    let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
    app::db()
        .get_in(keys::GAMES, &keys::game(&shop, &object_id))
        .unwrap_or_default()
}

fn update(f: impl FnOnce(&mut Map<String, Value>), cx: &mut App) {
    let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
    let _ = library_actions::update_game_record(&app::db(), &keys::game(&shop, &object_id), f);
    crate::shell::reload_library(cx);
    cx.refresh_windows();
}

/// The tab opened on a game: whether GameMode, MangoHud and Winetricks are
/// installed, and the installed Proton versions, off the UI thread.
fn opened(shop: &str, object_id: &str) {
    let generation = with(|s| {
        s.shop = shop.to_string();
        s.object_id = object_id.to_string();
        s.generation += 1;
        s.proton.clear();
        s.linux = None;
        s.linux_pending = None;
        s.generation
    });
    ui_thread::spawn(
        "compat-tools",
        || {
            // the same checks a launch makes
            let gamemode = hydra_launch::tools::gamemode_available();
            let mangohud = hydra_launch::tools::mangohud_available();
            let winetricks = hydra_launch::tools::winetricks_available();
            // the installed Proton versions, Flatpak tools included
            let versions = dirs::home_dir()
                .map(|home| hydra_launch::umu::installed_proton_versions(&home))
                .unwrap_or_default();
            #[cfg(target_os = "macos")]
            let cpu_model = hydra_crossover::cpu_model();
            #[cfg(not(target_os = "macos"))]
            let cpu_model = String::new();
            (gamemode, mangohud, winetricks, versions, cpu_model)
        },
        move |(gamemode, mangohud, winetricks, versions, cpu_model), cx| {
            if with(|s| s.generation) != generation {
                return;
            }
            let mut options = vec![ProtonOption {
                name: t("game_details.proton_version_auto"),
                path: String::new(),
                description: t("game_details.proton_source_umu_default"),
            }];
            options.extend(versions.into_iter().map(|v| ProtonOption {
                description: if v.source == "compatibility_tools"
                    || v.path.to_string_lossy().contains("compatibilitytools.d")
                {
                    t("game_details.proton_source_compatibility_tools")
                } else {
                    t("game_details.proton_source_steam")
                },
                name: v.name.into(),
                path: v.path.to_string_lossy().into_owned(),
            }));
            with(|s| {
                s.gamemode = gamemode;
                s.mangohud = mangohud;
                s.winetricks = winetricks;
                s.proton = options;
                s.cpu_model = cpu_model;
            });
            cx.refresh_windows();
        },
    );
}

/// The default prefix folder: the `defaultWinePrefixPath` preference, else
/// `<userData>/wine-prefixes`.
fn default_prefix_root() -> Option<PathBuf> {
    let configured = app::preferences()
        .get("defaultWinePrefixPath")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    configured.or_else(|| hydra_db::paths::native_user_data().map(|d| d.join("wine-prefixes")))
}

/// The compatibility answer's scope: it is asked again when one of these
/// changes.
fn compatibility_scope(shop: &str, object_id: &str, game: &Map<String, Value>) -> String {
    json!([
        shop,
        object_id,
        game.get("epicInstallation").and_then(|i| i.get("owner")),
        game.get("epicImportScope"),
        game.get("winePrefixPath"),
        game.get("protonPath"),
    ])
    .to_string()
}

/// What a managed Epic install actually runs with (None while it is read,
/// and for other games), read on a worker without preparing anything.
fn linux_compatibility(
    shop: &str,
    object_id: &str,
    game: &Map<String, Value>,
) -> Option<GameCompatibility> {
    if !cfg!(target_os = "linux") || shop != "epic" {
        return None;
    }
    let scope = compatibility_scope(shop, object_id, game);
    let (answer, pending) = with(|s| (s.linux.clone(), s.linux_pending.clone()));
    if let Some((asked, value)) = answer
        && asked == scope
    {
        return value;
    }
    if pending.as_deref() != Some(scope.as_str()) {
        with(|s| s.linux_pending = Some(scope.clone()));
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        ui_thread::spawn(
            "epic-linux-compatibility",
            move || epic_linux::game_compatibility(&shop, &object_id),
            move |value, cx| {
                let current = with(|s| {
                    let current = s.linux_pending.as_deref() == Some(scope.as_str());
                    if current {
                        s.linux = Some((scope, value));
                        s.linux_pending = None;
                    }
                    current
                });
                if current {
                    cx.refresh_windows();
                }
            },
        );
    }
    None
}

/// The prefix the tab shows: the game's prefix, else Hydra's default for it
/// (Epic picks its own automatically).
fn displayed_prefix(shop: &str, object_id: &str, game: &Map<String, Value>) -> Option<String> {
    let custom = game
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    custom.or_else(|| {
        (shop != "epic")
            .then(|| {
                default_prefix_root().map(|root| root.join(object_id).to_string_lossy().to_string())
            })
            .flatten()
    })
}

/// Picks the game's Wine prefix folder (the real path, which must be a
/// valid prefix).
fn select_wine_prefix(current: String) {
    let start = PathBuf::from(&current);
    let root = default_prefix_root();
    ui_thread::spawn(
        "pick-wine-prefix",
        move || {
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FOLDERS") {
                return Some(PathBuf::from(path));
            }
            let mut dialog = crate::services::file_dialog::FileDialog::new();
            if start.is_dir() {
                dialog = dialog.set_directory(start);
            } else if let Some(root) = root.filter(|r| r.is_dir()) {
                dialog = dialog.set_directory(root);
            }
            dialog.pick_folder()
        },
        |picked: Option<PathBuf>, cx| {
            let Some(picked) = picked else { return };
            if let Err((title, description)) = apply_picked_prefix(picked, cx) {
                toast::error_with(t(title), t(description), toast::DEFAULT_MS, cx);
            }
        },
    );
}

/// A picked prefix folder: its real path, checked, stored on the game
/// record (and the cloud save follow-up). Err holds the toast's keys.
fn apply_picked_prefix(picked: PathBuf, cx: &mut App) -> Result<(), (&'static str, &'static str)> {
    let real = std::fs::canonicalize(&picked).unwrap_or(picked);
    if !linux_compat::validate_prefix(&real) {
        return Err((
            "game_details.invalid_wine_prefix_path",
            "game_details.invalid_wine_prefix_path_description",
        ));
    }
    let path = real.to_string_lossy().to_string();
    let previous = record()
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .map(str::to_string);
    update(
        |g| {
            g.insert("winePrefixPath".into(), json!(path));
        },
        cx,
    );
    prefix_changed(previous, Some(&path));
    Ok(())
}

// ---- Big Picture's Compatibility tab

/// The tab mounted on a game: the same availability and Proton loads.
pub(crate) fn bp_opened(shop: &str, object_id: &str) {
    opened(shop, object_id);
}

/// GameMode / MangoHud on PATH and the Proton options (title, folder ("" is
/// Auto), description) once [`bp_opened`]'s load has answered.
pub(crate) fn bp_tools() -> (bool, bool, Vec<(SharedString, String, SharedString)>) {
    with(|s| {
        let options = s
            .proton
            .iter()
            .map(|o| (o.name.clone(), o.path.clone(), o.description.clone()))
            .collect();
        (s.gamemode, s.mangohud, options)
    })
}

/// What a managed Epic install runs with (`linux_compatibility`).
pub(crate) fn bp_linux_compatibility(
    shop: &str,
    object_id: &str,
    game: &Map<String, Value>,
) -> Option<GameCompatibility> {
    linux_compatibility(shop, object_id, game)
}

/// Sets the game's Wine prefix: a folder from Big Picture's own explorer,
/// or None to clear. Err holds a toast's keys.
pub(crate) fn bp_set_wine_prefix(
    path: Option<String>,
    cx: &mut App,
) -> Result<(), (&'static str, &'static str)> {
    match path {
        Some(path) => apply_picked_prefix(PathBuf::from(path), cx),
        None => {
            let previous = record()
                .get("winePrefixPath")
                .and_then(Value::as_str)
                .map(str::to_string);
            update(
                |g| {
                    g.insert("winePrefixPath".into(), Value::Null);
                },
                cx,
            );
            prefix_changed(previous, None);
            Ok(())
        }
    }
}

/// Sets the game's Proton folder ("" is Auto).
pub(crate) fn bp_select_proton(path: String, cx: &mut App) {
    select_proton(path, cx);
}

/// Sets the game's GameMode or MangoHud flag to `checked`.
pub(crate) fn bp_set_flag(key: &'static str, checked: bool, cx: &mut App) {
    update(
        |g| {
            g.insert(key.into(), json!(checked));
        },
        cx,
    );
}

/// Flips the game's GameMode or MangoHud flag.
fn toggle(key: &'static str, cx: &mut App) {
    let next = record().get(key).and_then(Value::as_bool) != Some(true);
    update(
        |g| {
            g.insert(key.into(), json!(next));
        },
        cx,
    );
}

/// Saves the Proton choice: "" is Auto (null), else a valid Proton folder.
fn select_proton(path: String, cx: &mut App) {
    if path.is_empty() {
        update(
            |g| {
                g.insert("protonPath".into(), Value::Null);
            },
            cx,
        );
        return;
    }
    let real = std::fs::canonicalize(&path).unwrap_or_else(|_| PathBuf::from(&path));
    if !linux_compat::is_valid_proton_dir(&real) {
        toast::error(t("game_details.proton_version_update_error"), cx);
        return;
    }
    let real = real.to_string_lossy().to_string();
    update(
        |g| {
            g.insert("protonPath".into(), json!(real));
        },
        cx,
    );
}

/// Opens winetricks on the game's prefix; a managed Epic install opens it
/// through umu in its prepared prefix (on a worker).
fn open_winetricks(_prefix: String, managed_epic: Option<String>, cx: &mut App) {
    let toast_result = |opened: bool, cx: &mut App| {
        if opened {
            toast::success(t("game_details.winetricks_opened"), cx);
        } else {
            toast::error(t("game_details.winetricks_open_error"), cx);
        }
    };
    if let Some(object_id) = managed_epic {
        ui_thread::spawn(
            "epic-winetricks",
            move || crate::services::epic_linux::open_winetricks(&object_id),
            move |opened, cx| toast_result(opened, cx),
        );
        return;
    }
    // the prefix launches use (a prefix the Electron app made included),
    // winetricks detached
    let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
    let db = app::db();
    ui_thread::spawn(
        "open-winetricks",
        move || hydra_launch::open_game_winetricks(&db, &shop, &object_id),
        move |opened, cx| toast_result(opened, cx),
    );
}

/// After a prefix change: a changed prefix is a new save location, so the
/// automatic cloud save sync runs ("environment-changed").
fn prefix_changed(previous: Option<String>, next: Option<&str>) {
    if previous.as_deref() != next {
        let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
        crate::services::cloud_saves::sync_environment_changed(&shop, &object_id);
    }
}

/// The section header: the title (21px bold) and its description.
fn header(title: SharedString, description: Option<SharedString>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .h(px(28.))
                .flex()
                .items_center()
                .text_size(px(21.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(hex(theme::BODY))
                .child(title),
        )
        .children(description.map(|d| div().text_color(hex(theme::BODY)).child(d)))
        .into_any_element()
}

/// A tool's row: the box, "Automatically run with" (its tooltip says why it
/// is disabled) and the tool's link.
pub(crate) fn tool_toggle(
    name: &'static str,
    url: &'static str,
    checked: bool,
    disabled: bool,
    tip: SharedString,
    key: &'static str,
    on_toggle: impl Fn(&mut App) + 'static,
) -> AnyElement {
    let prefix = t(if name == "MangoHud" {
        "game_details.run_with_mangohud_prefix"
    } else {
        "game_details.run_with_gamemode_prefix"
    });
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .when(disabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .child(
            checkbox(
                SharedString::from(format!("compat-{key}")),
                checked,
                "",
                disabled,
            )
            .on_click(move |_, _, cx| {
                if !disabled {
                    on_toggle(cx);
                }
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(tooltip::attach(
                    div()
                        .id(SharedString::from(format!("compat-{key}-label")))
                        .text_color(hex(theme::BODY))
                        .child(prefix),
                    format!("compat-{key}-label"),
                    tip,
                    Place::Top,
                ))
                // the link (#c0c1c7) with the external link icon
                .child(
                    div()
                        .id(SharedString::from(format!("compat-{key}-link")))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_color(hex(0xc0c1c7))
                        .on_click(move |_, _, _| crate::services::checkout::open_external(url))
                        .child(name)
                        .child(
                            svg()
                                .path(icon("link-external"))
                                .size(px(16.))
                                .text_color(hex(0xc0c1c7)),
                        ),
                ),
        )
        .into_any_element()
}

/// A Proton option: the circle (its dot growing in, 150ms), the label
/// underlined with 1px dots; the source shows as a tooltip.
pub(crate) fn radio_row(
    index: usize,
    name: SharedString,
    description: SharedString,
    selected: bool,
    on_pick: impl Fn(&mut App) + 'static,
) -> AnyElement {
    let dot = if selected { 8.0 } else { 0.0 };
    let owner = format!("proton-option-{index}");
    div()
        .id(SharedString::from(format!("proton-row-{index}")))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .on_click(move |_, _, cx| on_pick(cx))
        .child(
            div()
                .id(SharedString::from(format!("proton-radio-{index}")))
                .size(px(20.))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(if selected {
                    hex(theme::BODY)
                } else {
                    theme::border()
                })
                .bg(hex(theme::DARK_BACKGROUND))
                .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("proton-dot-{index}")))
                        .size(px(dot))
                        .rounded_full()
                        .bg(white(if selected { 1.0 } else { 0.0 }))
                        .transitions(|t| {
                            t.size(millis(150).with_easing(ease))
                                .bg(millis(150).with_easing(ease))
                        }),
                ),
        )
        .child(tooltip::attach(
            div()
                .id(SharedString::from(format!("proton-label-{index}")))
                .relative()
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(theme::BODY))
                .child(name)
                // a dotted underline (1px dots, 1px apart)
                .child(
                    canvas(
                        |_, _, _| (),
                        |bounds, _, window, _| {
                            let y = bounds.origin.y + bounds.size.height - px(2.);
                            let dots = (f32::from(bounds.size.width) / 2.0).floor() as i32;
                            for i in 0..dots {
                                let x = bounds.origin.x + px(i as f32 * 2.0);
                                window.paint_quad(
                                    PaintQuad::new(gpui::Bounds::new(
                                        point(x, y),
                                        gpui::size(px(1.), px(1.)),
                                    ))
                                    .background(hex(theme::BODY)),
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                ),
            owner,
            description,
            Place::Top,
        ))
        .into_any_element()
}

/// The tab's panel in the options modal.
pub(crate) fn panel(
    shop: &str,
    object_id: &str,
    prefix_text: &SelectableText,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if with(|s| s.shop != shop || s.object_id != object_id) {
        opened(shop, object_id);
    }
    #[cfg(target_os = "macos")]
    return crossover_panel(shop, object_id, prefix_text, cx);
    let game = record();
    let flag = |k: &str| game.get(k).and_then(Value::as_bool) == Some(true);
    let text = |k: &str| {
        game.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let has_custom_prefix = text("winePrefixPath").is_some();
    // the managed Epic prefix, else the game's prefix, else the default
    let compatibility = linux_compatibility(shop, object_id, &game);
    let prefix = compatibility
        .as_ref()
        .map(|c| c.wine_prefix_path.clone())
        .or_else(|| displayed_prefix(shop, object_id, &game))
        .unwrap_or_default();
    let placeholder = if shop == "epic" {
        t("game_details.epic_compatibility_automatic")
    } else {
        t("game_details.no_directory_selected")
    };
    let (gamemode, mangohud, winetricks, proton) =
        with(|s| (s.gamemode, s.mangohud, s.winetricks, s.proton.clone()));
    let global_gamemode = app::preference("autoRunGamemode");
    let global_mangohud = app::preference("autoRunMangohud");
    let tip = |available: bool, global: bool, unavailable: &str, globally: &str| {
        if !available {
            t(unavailable)
        } else if global {
            t(globally)
        } else {
            SharedString::default()
        }
    };
    let proton_path = text("protonPath").unwrap_or_default();
    let field_text = if prefix.is_empty() {
        (placeholder.into_any_element(), hex(0x757575))
    } else {
        prefix_text.set_text(&prefix, cx);
        (
            prefix_text
                .element("compat-prefix-path", Vec::new())
                .w_full()
                .whitespace_nowrap()
                .overflow_x_scroll()
                .into_any_element(),
            hex(0xdadbe1),
        )
    };
    let winetricks_button = button("compat-winetricks", ButtonTheme::Outline)
        .label(t("game_details.open_winetricks"))
        .disabled(!winetricks)
        .on_click({
            let prefix = prefix.clone();
            let managed_epic = (shop == "epic"
                && game
                    .get("epicInstallation")
                    .is_some_and(|i| !i.is_null() && i != &Value::Bool(false)))
            .then(|| object_id.to_string());
            move |_, _, cx| open_winetricks(prefix.clone(), managed_epic.clone(), cx)
        });
    div()
        .flex()
        .flex_col()
        .gap(px(20.))
        // the Wine prefix rows: gap 16px
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(header(
                    t("game_details.wine_prefix"),
                    Some(t("game_details.wine_prefix_description")),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(40.))
                                .px(px(8.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(theme::border())
                                .bg(hex(theme::DARK_BACKGROUND))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .when(prefix.is_empty(), |d| d.text_ellipsis())
                                .text_size(px(theme::BUTTON_SIZE))
                                .text_color(field_text.1)
                                .child(field_text.0),
                        )
                        .child(
                            button("compat-prefix-select", ButtonTheme::Outline)
                                .glyph("file-directory", 16.)
                                .label(t("game_details.select_executable"))
                                .on_click({
                                    let prefix = prefix.clone();
                                    move |_, _, _| select_wine_prefix(prefix.clone())
                                }),
                        )
                        .when(has_custom_prefix, |d| {
                            d.child(
                                button("compat-prefix-clear", ButtonTheme::Outline)
                                    .label(t("game_details.clear"))
                                    .on_click(|_, _, cx| {
                                        // whether the game had a prefix
                                        let previous = record()
                                            .get("winePrefixPath")
                                            .and_then(Value::as_str)
                                            .filter(|p| !p.is_empty())
                                            .map(str::to_string);
                                        let had_prefix = previous.is_some();
                                        update(
                                            |g| {
                                                g.insert("winePrefixPath".into(), Value::Null);
                                            },
                                            cx,
                                        );
                                        if had_prefix {
                                            prefix_changed(previous, None);
                                        }
                                    }),
                            )
                        }),
                )
                .child(div().flex().child(if winetricks {
                    winetricks_button.into_any_element()
                } else {
                    tooltip::attach(
                        div().id("compat-winetricks-tip").child(winetricks_button),
                        "compat-winetricks-tip",
                        t("game_details.winetricks_not_available_tooltip"),
                        Place::Top,
                    )
                    .into_any_element()
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(t("game_details.additional_options"), None))
                .child(tool_toggle(
                    "GameMode",
                    "https://github.com/FeralInteractive/gamemode",
                    flag("autoRunGamemode") || global_gamemode,
                    !gamemode || global_gamemode,
                    tip(
                        gamemode,
                        global_gamemode,
                        "game_details.gamemode_not_available_tooltip",
                        "game_details.gamemode_disabled_due_to_global_setting_tooltip",
                    ),
                    "autoRunGamemode",
                    |cx| toggle("autoRunGamemode", cx),
                ))
                .child(tool_toggle(
                    "MangoHud",
                    "https://github.com/flightlessmango/MangoHud",
                    flag("autoRunMangohud") || global_mangohud,
                    !mangohud || global_mangohud,
                    tip(
                        mangohud,
                        global_mangohud,
                        "game_details.mangohud_not_available_tooltip",
                        "game_details.mangohud_disabled_due_to_global_setting_tooltip",
                    ),
                    "autoRunMangohud",
                    |cx| toggle("autoRunMangohud", cx),
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(
                    t("game_details.proton_version"),
                    Some(t("game_details.proton_version_description")),
                ))
                // .proton-path-picker: gap 4px
                .child(div().flex().flex_col().gap(px(4.)).children(
                    proton.iter().enumerate().map(|(i, option)| {
                        let path = option.path.clone();
                        // Auto's source: the Proton Epic runs with, else umu's default
                        let description = match compatibility.as_ref() {
                            Some(c) if option.path.is_empty() => c.proton_name.clone().into(),
                            _ => option.description.clone(),
                        };
                        radio_row(
                            i,
                            option.name.clone(),
                            description,
                            option.path == proton_path,
                            move |cx| select_proton(path.clone(), cx),
                        )
                    }),
                )),
        )
        .into_any_element()
}

// ---- macOS: the CrossOver bottle and settings

/// Saves the game's CrossOver settings (or clears them when every choice is
/// "Leave unchanged").
#[cfg(target_os = "macos")]
fn set_crossover_settings(settings: hydra_crossover::GameCrossoverSettings, cx: &mut App) {
    update(
        |g| {
            if settings.has_any() {
                g.insert("crossoverSettings".into(), settings.to_value());
            } else {
                g.insert("crossoverSettings".into(), Value::Null);
            }
        },
        cx,
    );
}

// The CrossOver selects' trigger bounds (window coordinates), remembered
// last frame so a click can anchor the dropdown menu under its trigger.
#[cfg(target_os = "macos")]
thread_local! {
    static CX_ANCHORS: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

/// A choice-menu item with no icon: the checked slot's orb marks the current
/// value.
#[cfg(target_os = "macos")]
fn cx_item(id: &'static str, label: SharedString, checked: bool) -> Item {
    Item {
        id,
        label,
        icon: None,
        disabled: false,
        checked,
        count: None,
        image: None,
        color_icon: false,
        danger: false,
    }
}

/// One CrossOver setting as a dropdown: the label on the left, a trigger
/// showing the current choice on the right; picking an item stores the
/// choice through `on_choose`. `options` are (id, label, is-current).
#[cfg(target_os = "macos")]
fn crossover_select(
    key: &'static str,
    label: SharedString,
    current: SharedString,
    options: Vec<(&'static str, SharedString, bool)>,
    on_choose: impl Fn(&'static str, &mut App) + 'static,
) -> AnyElement {
    let on_choose = Rc::new(on_choose);
    let anchor_key = format!("compat-cx-{key}");
    let click_key = anchor_key.clone();
    let canvas_key = anchor_key.clone();
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(hex(theme::BODY))
                .child(label),
        )
        .child(
            div()
                .id(SharedString::from(anchor_key))
                .map(crate::components::focus::keyboard_button)
                .relative()
                .w(px(210.))
                .h(px(36.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(white(0.04))
                .cursor_pointer()
                .hover(|s| s.bg(white(0.07)).border_color(white(0.14)))
                .text_size(px(theme::HINT_SIZE))
                .on_click({
                    let on_choose = on_choose.clone();
                    move |_, _, cx| {
                        let anchor =
                            CX_ANCHORS.with(|anchors| anchors.borrow().get(&click_key).copied());
                        let Some(anchor) = anchor else { return };
                        let items = options
                            .iter()
                            .map(|(id, text, checked)| cx_item(id, text.clone(), *checked))
                            .collect();
                        let on_choose = on_choose.clone();
                        dropdown::show_filter(
                            items,
                            anchor,
                            move |id, _, cx| on_choose(id, cx),
                            cx,
                        );
                    }
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(white(0.95))
                        .child(current),
                )
                .child(
                    svg()
                        .path(icon("chevron-down-14"))
                        .size(px(14.))
                        .flex_none()
                        .text_color(white(0.5)),
                )
                .child(
                    canvas(
                        move |bounds, _, _| {
                            CX_ANCHORS.with(|anchors| {
                                anchors.borrow_mut().insert(canvas_key.clone(), bounds);
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                ),
        )
        .into_any_element()
}

/// One tri-state CrossOver toggle as a dropdown: Leave unchanged (the
/// bottle's own value), On, Off.
#[cfg(target_os = "macos")]
fn crossover_toggle(
    key: &'static str,
    label: SharedString,
    value: Option<bool>,
    settings: hydra_crossover::GameCrossoverSettings,
    apply: fn(&mut hydra_crossover::GameCrossoverSettings, Option<bool>),
) -> AnyElement {
    let current = match value {
        None => t("game_details.crossover_setting_unchanged"),
        Some(true) => t("game_details.crossover_setting_on"),
        Some(false) => t("game_details.crossover_setting_off"),
    };
    let options = vec![
        (
            "unchanged",
            t("game_details.crossover_setting_unchanged"),
            value.is_none(),
        ),
        (
            "on",
            t("game_details.crossover_setting_on"),
            value == Some(true),
        ),
        (
            "off",
            t("game_details.crossover_setting_off"),
            value == Some(false),
        ),
    ];
    crossover_select(key, label, current, options, move |picked, cx| {
        let mut next = settings;
        apply(
            &mut next,
            match picked {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            },
        );
        set_crossover_settings(next, cx);
    })
}

/// The tab's panel on macOS: the CrossOver bottle (the game's prefix, else
/// the bottle its executable resolves to) and the per-game CrossOver
/// settings, applied to the bottle at launch and restored on exit.
#[cfg(target_os = "macos")]
fn crossover_panel(
    shop: &str,
    object_id: &str,
    prefix_text: &SelectableText,
    cx: &mut App,
) -> AnyElement {
    let game = record();
    let custom = game
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let resolved = custom.clone().or_else(|| {
        let record_value = Value::Object(game.clone());
        crate::services::achievement_export::executable_path(&game, object_id)
            .filter(|path| path.to_string_lossy().to_lowercase().ends_with(".exe"))
            .and_then(|executable| {
                crate::services::cloud_saves::macos_prefix(
                    shop,
                    object_id,
                    &executable.to_string_lossy(),
                    Some(&record_value),
                )
            })
    });
    let prefix = resolved.unwrap_or_default();
    let has_custom_prefix = custom.is_some();
    let settings = game
        .get("crossoverSettings")
        .map(hydra_crossover::GameCrossoverSettings::from_value)
        .unwrap_or_default();
    let cpu_model = with(|s| s.cpu_model.clone());
    let ray_tracing = hydra_crossover::supports_ray_tracing(&cpu_model);

    let field_text = if prefix.is_empty() {
        (
            t("game_details.no_directory_selected").into_any_element(),
            hex(0x757575),
        )
    } else {
        prefix_text.set_text(&prefix, cx);
        (
            prefix_text
                .element("compat-prefix-path", Vec::new())
                .w_full()
                .whitespace_nowrap()
                .overflow_x_scroll()
                .into_any_element(),
            hex(0xdadbe1),
        )
    };

    // the graphics backend select: Leave unchanged, then CrossOver's order
    let mut backend_options = vec![(
        "unchanged",
        t("game_details.crossover_setting_unchanged"),
        settings.renderer.is_none(),
    )];
    let mut backend_current = t("game_details.crossover_setting_unchanged");
    for backend in hydra_crossover::GraphicsBackend::ALL.iter() {
        let (id, name) = match backend {
            hydra_crossover::GraphicsBackend::Dxmt => ("dxmt", "DXMT"),
            hydra_crossover::GraphicsBackend::D3dMetal => ("d3dmetal", "D3DMetal"),
            hydra_crossover::GraphicsBackend::Dxvk => ("dxvk", "DXVK"),
            hydra_crossover::GraphicsBackend::Wined3d => ("wined3d", "WineD3D"),
        };
        if settings.renderer == Some(*backend) {
            backend_current = SharedString::from(name);
        }
        backend_options.push((
            id,
            SharedString::from(name),
            settings.renderer == Some(*backend),
        ));
    }

    let mut selects = vec![crossover_select(
        "renderer",
        t("game_details.crossover_setting_renderer"),
        backend_current,
        backend_options,
        move |picked, cx| {
            let mut next = settings;
            next.renderer = match picked {
                "dxmt" => Some(hydra_crossover::GraphicsBackend::Dxmt),
                "d3dmetal" => Some(hydra_crossover::GraphicsBackend::D3dMetal),
                "dxvk" => Some(hydra_crossover::GraphicsBackend::Dxvk),
                "wined3d" => Some(hydra_crossover::GraphicsBackend::Wined3d),
                _ => None,
            };
            set_crossover_settings(next, cx);
        },
    )];
    selects.push(crossover_toggle(
        "msync",
        t("game_details.crossover_setting_msync"),
        settings.msync,
        settings,
        |s, v| s.msync = v,
    ));
    selects.push(crossover_toggle(
        "metalFx",
        t("game_details.crossover_setting_metalFx"),
        settings.metal_fx,
        settings,
        |s, v| s.metal_fx = v,
    ));
    selects.push(crossover_toggle(
        "nvExtensions",
        t("game_details.crossover_setting_nvExtensions"),
        settings.nv_extensions,
        settings,
        |s, v| s.nv_extensions = v,
    ));
    if ray_tracing {
        selects.push(crossover_toggle(
            "dxr",
            t("game_details.crossover_setting_dxr"),
            settings.dxr,
            settings,
            |s, v| s.dxr = v,
        ));
    }
    selects.push(crossover_toggle(
        "mtl4",
        t("game_details.crossover_setting_mtl4"),
        settings.mtl4,
        settings,
        |s, v| s.mtl4 = v,
    ));
    selects.push(crossover_toggle(
        "metalHud",
        t("game_details.crossover_setting_metalHud"),
        settings.metal_hud,
        settings,
        |s, v| s.metal_hud = v,
    ));

    div()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(header(
                    t("game_details.crossover_bottle"),
                    Some(t("game_details.crossover_bottle_description")),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(40.))
                                .px(px(8.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(theme::border())
                                .bg(hex(theme::DARK_BACKGROUND))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .when(prefix.is_empty(), |d| d.text_ellipsis())
                                .text_size(px(theme::BUTTON_SIZE))
                                .text_color(field_text.1)
                                .child(field_text.0),
                        )
                        .child(
                            button("compat-prefix-select", ButtonTheme::Outline)
                                .glyph("file-directory", 16.)
                                .label(t("game_details.select_executable"))
                                .on_click({
                                    let prefix = prefix.clone();
                                    move |_, _, _| select_wine_prefix(prefix.clone())
                                }),
                        )
                        .when(has_custom_prefix, |d| {
                            d.child(
                                button("compat-prefix-clear", ButtonTheme::Outline)
                                    .label(t("game_details.clear"))
                                    .on_click(|_, _, cx| {
                                        let previous = record()
                                            .get("winePrefixPath")
                                            .and_then(Value::as_str)
                                            .filter(|p| !p.is_empty())
                                            .map(str::to_string);
                                        let had_prefix = previous.is_some();
                                        update(
                                            |g| {
                                                g.insert("winePrefixPath".into(), Value::Null);
                                            },
                                            cx,
                                        );
                                        if had_prefix {
                                            prefix_changed(previous, None);
                                        }
                                    }),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(
                    t("game_details.crossover_settings"),
                    Some(t("game_details.crossover_settings_description")),
                ))
                .child(div().flex().flex_col().gap(px(12.)).children(selects)),
        )
        .into_any_element()
}
