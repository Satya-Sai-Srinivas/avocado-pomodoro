mod config;
mod logger;
mod timer;

use std::sync::Mutex;

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    App, Manager, PhysicalPosition, WebviewWindow,
};
use config::SharedConfig;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};
use timer::TimerState;

/// Margin between the widget and the work-area edges on first launch, in points.
const FIRST_LAUNCH_MARGIN: f64 = 24.0;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::POSITION)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            timer::get_state,
            timer::timer_start,
            timer::timer_pause,
            timer::timer_resume,
            timer::timer_stop,
            timer::timer_skip,
            timer::log_session,
            timer::choose_vault,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let config = config::load(app.handle());
            app.manage(Mutex::new(TimerState::with_minutes(config.last_minutes)));
            app.manage::<SharedConfig>(Mutex::new(config.clone()));

            let window = app
                .get_webview_window("main")
                .expect("main window missing from tauri.conf.json");

            // The window-state plugin restores the saved position when the window
            // becomes ready. With no state file yet, this is the first launch.
            if !has_saved_window_state(app) {
                if let Err(e) = place_bottom_right(&window) {
                    eprintln!("first-launch positioning failed: {e}");
                }
            }
            if config.keep_on_top {
                let _ = window.set_always_on_top(true);
            }
            window.show()?;

            build_tray(app, config.keep_on_top)?;
            timer::spawn_ticker(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn has_saved_window_state(app: &App) -> bool {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join(app.handle().filename()).exists())
        .unwrap_or(false)
}

/// Bottom-right of the primary monitor's work area (excludes menu bar and Dock).
fn place_bottom_right(window: &WebviewWindow) -> tauri::Result<()> {
    let Some(monitor) = window.primary_monitor()? else {
        return Ok(());
    };
    let area = monitor.work_area();
    let margin = (FIRST_LAUNCH_MARGIN * monitor.scale_factor()).round() as i32;
    let size = window.outer_size()?;

    let x = area.position.x + area.size.width as i32 - size.width as i32 - margin;
    let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
    window.set_position(PhysicalPosition::new(x, y))
}

fn build_tray(app: &App, keep_on_top_checked: bool) -> tauri::Result<()> {
    let keep_on_top = CheckMenuItem::with_id(
        app,
        "keep_on_top",
        "Keep on top",
        true,
        keep_on_top_checked,
        None::<&str>,
    )?;
    let choose_vault =
        MenuItem::with_id(app, "choose_vault", "Choose Obsidian vault…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&keep_on_top, &choose_vault, &separator, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Avocado Pomodoro")
        .menu(&menu)
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }

    let keep_on_top_item = keep_on_top.clone();
    tray.on_menu_event(move |app, event| match event.id().as_ref() {
        "keep_on_top" => {
            let checked = keep_on_top_item.is_checked().unwrap_or(false);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_always_on_top(checked);
            }
            config::update(app, |c| c.keep_on_top = checked);
        }
        "choose_vault" => {
            // Off the main thread: the picker blocks until dismissed.
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = logger::choose_vault_inner(&app).await {
                    eprintln!("choosing vault failed: {e}");
                }
            });
        }
        "quit" => {
            let _ = app.save_window_state(StateFlags::POSITION);
            app.exit(0);
        }
        _ => {}
    })
    .build(app)?;

    Ok(())
}
