mod commands;
mod error;
mod state;

use state::SharedAppState;
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let shared = SharedAppState::new(app.handle().clone());
            app.manage(shared);

            // Native desktop menu bar so every primary command is reachable via menu & shortcuts.
            let scan_item = MenuItemBuilder::with_id("scan", "Scan for Devices")
                .accelerator("CmdOrCtrl+Shift+S")
                .build(app)?;
            let stop_scan_item = MenuItemBuilder::with_id("stop_scan", "Stop Scan")
                .accelerator("CmdOrCtrl+Shift+X")
                .build(app)?;
            let refresh_item = MenuItemBuilder::with_id("refresh", "Refresh Device Info")
                .accelerator("CmdOrCtrl+R")
                .build(app)?;
            let manual_item = MenuItemBuilder::with_id("manual_connect", "Connect by MAC…")
                .accelerator("CmdOrCtrl+M")
                .build(app)?;
            let disconnect_item = MenuItemBuilder::with_id("disconnect", "Disconnect")
                .accelerator("CmdOrCtrl+D")
                .build(app)?;
            let demo_item = MenuItemBuilder::with_id("toggle_demo", "Toggle Demo Mode")
                .accelerator("CmdOrCtrl+Shift+D")
                .build(app)?;

            let device_menu = SubmenuBuilder::new(app, "Device")
                .item(&scan_item)
                .item(&stop_scan_item)
                .item(&refresh_item)
                .separator()
                .item(&manual_item)
                .item(&disconnect_item)
                .separator()
                .item(&demo_item)
                .build()?;

            let logs_item = MenuItemBuilder::with_id("toggle_logs", "Toggle Protocol Log")
                .accelerator("CmdOrCtrl+Shift+L")
                .build(app)?;

            let view_menu = SubmenuBuilder::new(app, "View").item(&logs_item).build()?;

            let menu = MenuBuilder::new(app)
                .item(&device_menu)
                .item(&view_menu)
                .build()?;

            app.set_menu(menu)?;

            app.on_menu_event(|app_handle, event| {
                let _ = app_handle.emit("menu.action", event.id().as_ref());
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_get_state,
            commands::app_set_demo_mode,
            commands::bluetooth_scan_start,
            commands::bluetooth_scan_stop,
            commands::bluetooth_connect,
            commands::bluetooth_connect_manual,
            commands::bluetooth_disconnect,
            commands::bluetooth_send_raw,
            commands::device_query_info,
            commands::device_query_firmware,
            commands::device_set_anc_mode,
            commands::device_set_eq_mode,
            commands::device_set_prompt_language,
            commands::device_set_prompt_volume,
            commands::device_set_wear_detection,
            commands::device_set_game_mode,
            commands::device_set_dual_connect,
            commands::device_set_spatial_audio,
            commands::device_set_high_quality,
            commands::device_factory_reset,
            commands::logs_get_all,
            commands::logs_clear,
        ])
        .run(tauri::generate_context!())
        .expect("error while running UGREEN Audio desktop application");
}
