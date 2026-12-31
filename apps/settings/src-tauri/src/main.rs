//! Veluna settings: a separate process that exists only while its window is
//! open. It edits the configuration file and tells the dock to reload it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat;
mod diagnostics;
mod navigation;
mod search;
mod wallpapers;
mod weather;
mod weather_cities;
mod weather_locality;

use std::{env, io, path::PathBuf, process::Command};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindowBuilder};
use veluna_config::Config;
use veluna_shell::{autostart, dock_link, launcher};

/// The dock is installed next to this app.
fn dock_exe() -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name("veluna.exe"))
}

#[tauri::command]
fn get_config() -> Config {
    veluna_config::load(&veluna_config::default_path())
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Writes a front-end failure to `veluna.log`, so problems the window
/// recovers from quietly still leave a trace for bug reports. Input is
/// trimmed and kept to one line: the log must not grow from a runaway caller.
#[tauri::command]
fn log_frontend_error(context: String, message: String) {
    let one_line = |text: &str, limit: usize| -> String {
        text.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(limit)
            .collect()
    };
    veluna_shell::log::line(&format!(
        "settings: {}: {}",
        one_line(&context, 80),
        one_line(&message, 400)
    ));
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateStatus {
    state: Option<&'static str>,
    version: String,
    checked_at: u64,
}

/// What the dock noted about its last look for an update. One that has been
/// installed since is the newest, not one that waits.
#[tauri::command]
fn update_status() -> UpdateStatus {
    use veluna_shell::updates::{self, State};
    let own = env!("CARGO_PKG_VERSION");
    match updates::state() {
        Some((State::Ready, version, checked_at)) if !updates::newer(&version, own) => {
            UpdateStatus {
                state: Some(State::Newest.name()),
                version: own.to_owned(),
                checked_at,
            }
        }
        // Nothing looks for ten minutes: the dock was closed in the middle.
        Some((State::Looking, _, asked_at)) if updates::seconds_since(asked_at) > 600 => {
            UpdateStatus {
                state: None,
                version: String::new(),
                checked_at: 0,
            }
        }
        Some((state, version, checked_at)) => UpdateStatus {
            state: Some(state.name()),
            version,
            checked_at,
        },
        None => UpdateStatus {
            state: None,
            version: String::new(),
            checked_at: 0,
        },
    }
}

/// Has the running dock look for an update, or install the one that is ready.
#[tauri::command]
fn ask_update(install: bool) -> Result<(), String> {
    let what = if install {
        dock_link::UPDATE_INSTALL
    } else {
        dock_link::UPDATE_LOOK
    };
    if dock_link::ask_update(what) {
        Ok(())
    } else {
        Err("no dock".to_owned())
    }
}

/// The defaults live in `veluna-config`; the window asks for them to reset.
#[tauri::command]
fn default_config() -> Config {
    Config::default()
}

#[tauri::command]
async fn set_config(
    patch: serde_json::Map<String, serde_json::Value>,
    preview_mascot: Option<bool>,
) -> Result<Config, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let preview_mascot =
            preview_mascot.unwrap_or(false) && patch.contains_key("mascotCharacter");
        let config = veluna_config::update_preferences(&veluna_config::default_path(), patch)
            .map_err(|error| {
                veluna_shell::log::line(&format!("save settings: {error}"));
                error.to_string()
            })?;
        dock_link::notify_config_changed_with_preview(preview_mascot);
        Ok(config)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Read-only animation preference for the Settings view. Windows remains
/// the source of truth; the dock owns status-item preference notifications.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowsPreferences {
    animations: bool,
    displays: Vec<DisplayChoice>,
}

#[derive(Serialize)]
struct DisplayChoice {
    id: String,
    name: String,
    width: i32,
    height: i32,
    primary: bool,
}

#[tauri::command]
async fn windows_preferences() -> Result<WindowsPreferences, String> {
    tauri::async_runtime::spawn_blocking(|| WindowsPreferences {
        animations: veluna_shell::system::animations_enabled(),
        displays: veluna_shell::system::displays::connected()
            .into_iter()
            .map(|display| DisplayChoice {
                id: display.id,
                name: display.name,
                width: display.monitor.screen.right - display.monitor.screen.left,
                height: display.monitor.screen.bottom - display.monitor.screen.top,
                primary: display.primary,
            })
            .collect(),
    })
    .await
    .map_err(|error| error.to_string())
}

/// The page of Windows Settings with that switch: "Animation effects" on
/// Windows 11, "Show animations in Windows" on Windows 10.
#[tauri::command]
fn open_animation_settings() -> Result<(), String> {
    let page = if veluna_shell::system::is_windows_11() {
        "ms-settings:easeofaccess-visualeffects"
    } else {
        "ms-settings:easeofaccess-display"
    };
    launcher::open(page).map_err(|error| error.to_string())
}

/// The days the guardian has written down, for its page.
#[tauri::command]
async fn activity_days() -> Result<Vec<veluna_shell::activity::Day>, String> {
    tauri::async_runtime::spawn_blocking(|| veluna_shell::activity::Log::load().days)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn activity_forget() -> Result<(), String> {
    veluna_shell::activity::Log::forget().map_err(|error| error.to_string())
}

/// The island says a kind word now, so that one sees what it is like.
#[tauri::command]
fn care_try() -> Result<(), String> {
    dock_link::ask_update(dock_link::CARE_TRY).then_some(()).ok_or_else(|| "no dock".to_owned())
}

/// Windows asks who is there: a face, a finger or the PIN. `None` when this PC
/// has none of them.
#[tauri::command]
async fn ask_who(window: tauri::WebviewWindow, reason: String) -> Result<Option<bool>, String> {
    let owner = window.hwnd().map(|hwnd| hwnd.0 as isize).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || veluna_shell::who::ask(owner, &reason))
        .await
        .map_err(|error| error.to_string())
}

/// Asks for the folder the dock shows as a menu, opened at `current`;
/// `None` if the user cancels. The dialog runs on its own thread, so the
/// window keeps drawing behind it.
#[tauri::command]
async fn pick_folder(
    window: tauri::WebviewWindow,
    current: Option<String>,
) -> Result<Option<String>, String> {
    let owner = window
        .hwnd()
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        veluna_shell::folder::pick(owner, current.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
}

/// An app, shortcut or file for the menu bar clock to open. `apps` and `all`
/// name the dialog's file types in the language Settings shows.
#[tauri::command]
async fn pick_clock_target(
    window: tauri::WebviewWindow,
    current: Option<String>,
    apps: String,
    all: String,
) -> Result<Option<String>, String> {
    let owner = window
        .hwnd()
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        veluna_shell::folder::pick_file(owner, current.as_deref(), &apps, &all)
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
async fn get_autostart() -> Result<bool, String> {
    let dock = dock_exe().map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(
            autostart::enabled_for(&dock.to_string_lossy()).unwrap_or_else(|error| {
                veluna_shell::log::line(&format!("could not query autostart: {error}"));
                // The cached choice still lets Settings open if the scheduler
                // service is unavailable. An explicit change reports its error.
                autostart::is_enabled()
            }),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_autostart(enabled: bool) -> Result<(), String> {
    let dock = dock_exe().map_err(|error| error.to_string())?;
    let target = enabled.then(|| dock.to_string_lossy().into_owned());
    tauri::async_runtime::spawn_blocking(move || {
        autostart::set(target.as_deref()).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A small data URI, never a path or screenshot of the user's desktop.
#[tauri::command]
async fn wallpaper_preview(window: tauri::WebviewWindow) -> Option<String> {
    let hwnd = window.hwnd().ok()?.0 as isize;
    tauri::async_runtime::spawn_blocking(move || {
        data_uri(veluna_shell::imagery::wallpaper_preview(hwnd)?)
    })
    .await
    .ok()
    .flatten()
}

/// A picture as a data URI, which the window may show.
pub(crate) fn data_uri(image: veluna_shell::icons::IconImage) -> Option<String> {
    use base64::Engine;
    let mut rgba = image.bgra;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        // The pixels are premultiplied; PNG keeps straight color and alpha.
        let alpha = u32::from(pixel[3]);
        pixel.swap(0, 2);
        for value in &mut pixel[..3] {
            *value = (u32::from(*value) * 255)
                .checked_div(alpha)
                .unwrap_or(0)
                .min(255) as u8;
        }
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().ok()?.write_image_data(&rgba).ok()?;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Asks for a picture for the menu bar's icon and keeps a copy of it, whose
/// path it returns; `None` if the user cancels. A picture that breaks the
/// rules shown beside the button is refused with its `Problem` code.
#[tauri::command]
async fn pick_menu_icon(
    window: tauri::WebviewWindow,
    current: Option<String>,
    images: String,
) -> Result<Option<String>, String> {
    let owner = window
        .hwnd()
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = veluna_shell::folder::pick_image(owner, &images) else {
            return Ok(None);
        };
        veluna_shell::menu_icon::import(
            std::path::Path::new(&picked),
            current.as_deref().map(std::path::Path::new),
        )
        .map(|copy| Some(copy.to_string_lossy().into_owned()))
        .map_err(|problem| problem.code().to_owned())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The chosen picture, to show in the window.
#[tauri::command]
async fn menu_icon_preview(path: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        data_uri(veluna_shell::menu_icon::load(std::path::Path::new(&path), 64).ok()?)
    })
    .await
    .ok()
    .flatten()
}

/// Opens the Settings window, or brings it forward if it is open.
fn show_window(app: &AppHandle, point: Option<(i32, i32)>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let Some(config) = app.config().app.windows.first() else {
        return;
    };
    match WebviewWindowBuilder::from_config(app, config)
        .and_then(|window| window.visible(false).build())
    {
        Ok(window) => {
            search::install_shortcut_capture(&window);
            if let Some((x, y)) = point
                && let Some(monitor) =
                    veluna_shell::system::monitor_at(windows::Win32::Foundation::POINT { x, y })
            {
                // Move while hidden; querying again accommodates a DPI change.
                for _ in 0..2 {
                    if let Ok(size) = window.outer_size() {
                        let width = monitor.work_right - monitor.work_left;
                        let height = monitor.work_bottom - monitor.work_top;
                        let x = monitor.work_left + ((width - size.width as i32) / 2).max(0);
                        let y = monitor.work_top + ((height - size.height as i32) / 2).max(0);
                        if let Err(error) = window.set_position(tauri::PhysicalPosition::new(x, y))
                        {
                            veluna_shell::log::line(&format!("settings: place window: {error}"));
                            break;
                        }
                    }
                }
            }
            let _ = window.show();
            let _ = window.set_focus();
        }
        Err(error) => eprintln!("veluna-settings: {error}"),
    }
}

fn main() {
    veluna_config::migrate_legacy_folder();
    // The Start menu entry opens this app: it also brings back a dock the user quit.
    if !dock_link::is_running()
        && let Err(error) = dock_exe().and_then(|dock| Command::new(dock).spawn())
    {
        eprintln!("veluna-settings: could not open the dock: {error}");
    }
    let result = tauri::Builder::default()
        // First, so a second launch exits before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(point) = chat::point(&args) {
                chat::show(app, point, &args);
                return;
            }
            let section = search::section_from(args.iter().cloned());
            let weather = args.iter().any(|arg| arg == navigation::WEATHER_ARG);
            if weather {
                app.state::<navigation::Navigation>().request_weather();
            }
            show_window(app, navigation::display_point(&args));
            // A window just opened reads the section for itself.
            if let Some(section) = section {
                let _ = app.emit("show-section", section);
            }
            if weather {
                let _ = app.emit(navigation::EVENT, ());
            }
        }))
        .manage(navigation::Navigation::new(
            env::args().any(|arg| arg == navigation::WEATHER_ARG),
        ))
        .manage(weather::LocationRequest::default())
        .manage(weather_cities::CitySearch::default())
        .manage(chat::Chat::default())
        .setup(|app| {
            let args: Vec<String> = env::args().collect();
            // The buddy's chat opens alone, without the settings behind it.
            match chat::point(&args) {
                Some(point) => chat::show(app.handle(), point, &args),
                None => show_window(app.handle(), navigation::display_point(&args)),
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == chat::LABEL && matches!(event, tauri::WindowEvent::Destroyed) {
                chat::closed(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            chat::chat_open,
            chat::chat_send,
            chat::chat_answer,
            chat::chat_picture,
            chat::chat_write,
            chat::chat_stop,
            chat::chat_new,
            chat::chat_folder,
            chat::set_chat_key,
            chat::chat_free_key,
            chat::chat_show,
            care_try,
            chat::chat_connect,
            chat::has_chat_key,
            chat::chat_models,
            chat::chat_programs,
            chat::chat_settings,
            log_frontend_error,
            navigation::settings_target,
            default_config,
            update_status,
            ask_update,
            set_config,
            get_autostart,
            set_autostart,
            windows_preferences,
            open_animation_settings,
            pick_folder,
            activity_days,
            activity_forget,
            ask_who,
            pick_clock_target,
            pick_menu_icon,
            menu_icon_preview,
            diagnostics::diagnostics,
            diagnostics::import_settings,
            weather::locate_weather,
            weather_cities::search_weather_cities,
            weather::cancel_weather_location,
            weather::open_weather_location_settings,
            weather::open_weather_attribution,
            wallpaper_preview,
            wallpapers::wallpaper_selection,
            wallpapers::apply_wallpaper,
            wallpapers::own::own_wallpapers,
            wallpapers::own::own_wallpaper_preview,
            wallpapers::own::own_wallpaper_selection,
            wallpapers::own::apply_own_wallpaper,
            wallpapers::own::add_own_wallpaper,
            search::search_status,
            search::suspend_search_hotkey,
            search::rebuild_search_index,
            search::clear_search_history,
            search::initial_section,
            wallpapers::slideshow::wallpaper_slideshow,
            wallpapers::slideshow::set_wallpaper_slideshow
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("veluna-settings: {error}");
    }
}
