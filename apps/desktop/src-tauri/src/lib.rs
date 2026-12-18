mod commands;
mod settings;
mod state;

#[cfg(target_os = "macos")]
use tauri::RunEvent;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

use crate::state::AppState;

const TRAY_ID: &str = "skillloom-tray";

fn show_main_window(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn hide_main_window_to_tray(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
}

fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let open_item = MenuItem::with_id(app, "open", "Open SkillLoom", true, None::<&str>)?;
    let scan_item = MenuItem::with_id(app, "scan", "Scan Agent Skills Now", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit SkillLoom", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&open_item, &scan_item, &sep, &quit_item])?;

    let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon_templated(tray_icon)
        .tooltip("SkillLoom — Multi-Agent Skill Guardian")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "scan" => {
                show_main_window(app);
                let _ = tauri::Emitter::emit(app, "skillloom://navigate", "intake");
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::initialize();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_agents,
            commands::get_status,
            commands::run_doctor,
            commands::plan_sync,
            commands::apply_sync,
            commands::diff_agent_skill,
            commands::toggle_agent_skill,
            commands::search_registry_skills,
            commands::install_skill,
            commands::inspect_refs,
            commands::uninstall_skill,
            commands::check_updates,
            commands::update_skill,
            commands::promote_skill,
            commands::scan_intake,
            commands::list_intake,
            commands::resolve_intake,
            commands::run_audit,
            commands::archive_skill,
            commands::list_archived,
            commands::restore_skill,
            commands::list_transactions,
            commands::undo_transaction,
            commands::prune_backups,
            commands::get_dev_roots,
            commands::pick_dev_root_folder,
            commands::add_dev_root,
            commands::remove_dev_root,
            commands::mount_dev_to_hub,
            commands::unmount_dev_from_hub,
            commands::get_app_settings,
            commands::update_app_settings,
        ])
        .setup(|app| {
            setup_tray(app)?;
            let state = app.state::<AppState>();
            let cfg = state.current_settings();
            let _ = state.restart_watcher(app.handle(), &cfg);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                hide_main_window_to_tray(window.app_handle());
            }
        });

    let app = match builder.build(tauri::generate_context!()) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("failed to build SkillLoom desktop app: {err}");
            return;
        }
    };

    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            show_main_window(app_handle);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (app_handle, event);
    });
}
