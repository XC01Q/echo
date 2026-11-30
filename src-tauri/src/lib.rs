pub mod commands;
pub mod db;
pub mod state;

use crate::commands::stop_session_internal;
use crate::db::AppDatabase;
use crate::state::AppState;
use diagnostics::{ComponentId, DiagnosticsEngine, EventSeverity, HealthStatus};
use echo_core::AppSettings;
use knowledge_base::KnowledgeBaseStore;
use quota_manager::QuotaManager;
use secure_storage::KeyringSecretStore;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WindowEvent};
use tokio::sync::Mutex as AsyncMutex;
use tracing::{info, warn};

fn register_global_shortcuts(app: &tauri::AppHandle, settings: &AppSettings) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

        let handle = app.clone();
        let toggle_overlay_id = Shortcut::from_str(&settings.shortcuts.toggle_overlay)
            .ok()
            .map(|s| s.id());
        let toggle_listen_id = Shortcut::from_str(&settings.shortcuts.toggle_listening)
            .ok()
            .map(|s| s.id());
        let answer_now_id = Shortcut::from_str(&settings.shortcuts.answer_now)
            .ok()
            .map(|s| s.id());

        if let Err(e) = app.plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app_h, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let id = shortcut.id();
                    if Some(id) == toggle_overlay_id {
                        if let Some(win) = app_h.get_webview_window("overlay") {
                            if win.is_visible().unwrap_or(false) {
                                let _ = win.hide();
                            } else {
                                let _ = win.show();
                            }
                        }
                    } else if Some(id) == toggle_listen_id {
                        let _ = app_h.emit("echo://shortcut-toggle-listening", ());
                    } else if Some(id) == answer_now_id {
                        let _ = app_h.emit("echo://shortcut-answer-now", ());
                    }
                })
                .build(),
        ) {
            warn!(
                "Global shortcut plugin initialization failed (expected on restricted Wayland): {e}"
            );
            return;
        }

        for sc in [
            &settings.shortcuts.toggle_overlay,
            &settings.shortcuts.toggle_listening,
            &settings.shortcuts.answer_now,
        ] {
            if let Err(e) = handle.global_shortcut().register(sc.as_str()) {
                warn!("Could not register global shortcut '{sc}' (Wayland/OS restriction): {e}");
            }
        }
    }
}

fn shutdown_and_exit(app_h: tauri::AppHandle) {
    let st = app_h.state::<AppState>();
    if st
        .is_shutting_down
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let state = app_h.state::<AppState>();
        {
            let mut guard = state.audio_test.lock().await;
            if let Some(prev) = guard.take() {
                prev.cancel.cancel();
            }
        }
        {
            let mut downloads = state.model_downloads.lock().await;
            for (_, token) in downloads.drain() {
                token.cancel();
            }
        }
        stop_session_internal(&app_h, &state).await;
        app_h.exit(0);
    });
}

fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show_main", "Show Echo AI", true, None::<&str>)?;
    let overlay_item =
        MenuItem::with_id(app, "toggle_overlay", "Toggle Overlay", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Echo AI", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &overlay_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Echo AI — Real-Time Multimodal Assistant")
        .on_menu_event(|app_h, event| match event.id.as_ref() {
            "show_main" => {
                if let Some(win) = app_h.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "toggle_overlay" => {
                if let Some(win) = app_h.get_webview_window("overlay") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        let _ = win.show();
                    }
                }
            }
            "quit" => {
                shutdown_and_exit(app_h.clone());
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize rustls ring CryptoProvider once before any WebSocket or HTTP TLS task starts.
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();

    let _ = tracing_subscriber::fmt()
        .with_env_filter("echo_ai=info,gemini_client=info,session_manager=info,local_stt=info")
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|arg| arg == "--toggle") {
                if let Some(win) = app.get_webview_window("overlay") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        let _ = win.show();
                    }
                }
            } else if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data_dir)?;

            let db = AppDatabase::open(&app_data_dir.join("echo.db"))
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let kb = KnowledgeBaseStore::open(&app_data_dir.join("echo_kb.db"))
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let kb_cache_dir = app_data_dir.join("kb_cache");

            let settings = db.load_settings().unwrap_or_default();
            let quota = QuotaManager::new(settings.billing_tier, settings.usage_limits.clone());
            if let Ok(Some(saved_usage)) = db.load_usage() {
                quota.restore_from_snapshot(saved_usage);
            }
            if let Ok(provider_usage) = db.list_provider_usage() {
                quota.restore_provider_usage(provider_usage);
            }

            let secrets = KeyringSecretStore::default();
            let diagnostics = DiagnosticsEngine::default();
            diagnostics.set_component_health(
                ComponentId::Database,
                HealthStatus::Healthy,
                Some("SQLite WAL initialized"),
            );
            diagnostics.record_event(
                EventSeverity::Info,
                ComponentId::Session,
                "Echo AI desktop runtime initialized",
            );

            register_global_shortcuts(app.handle(), &settings);
            if let Err(e) = setup_tray(app.handle()) {
                warn!("System tray setup warning: {e}");
            }

            let state = AppState {
                app_data_dir,
                db,
                kb,
                kb_cache_dir,
                quota,
                secrets,
                diagnostics,
                settings: Arc::new(Mutex::new(settings)),
                active_session: Arc::new(AsyncMutex::new(None)),
                session_start_lock: Arc::new(AsyncMutex::new(())),
                audio_test: Arc::new(AsyncMutex::new(None)),
                model_downloads: Arc::new(AsyncMutex::new(HashMap::new())),
                llm_model_downloads: Arc::new(AsyncMutex::new(HashMap::new())),
                latest_live_event_sink: Arc::new(Mutex::new(None)),
                last_screen_thumb: Arc::new(Mutex::new(None)),
                is_shutting_down: Arc::new(AtomicBool::new(false)),
            };

            app.manage(state);
            info!("Echo AI Tauri 2 setup complete");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "overlay" {
                    api.prevent_close();
                    let _ = window.hide();
                } else if window.label() == "main" {
                    api.prevent_close();
                    shutdown_and_exit(window.app_handle().clone());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::update_settings,
            commands::get_api_key_status,
            commands::save_api_key,
            commands::delete_api_key,
            commands::verify_api_key,
            commands::list_audio_devices,
            commands::list_audio_processes,
            commands::start_audio_test,
            commands::stop_audio_test,
            commands::start_live_session,
            commands::pause_session,
            commands::resume_session,
            commands::stop_session,
            commands::answer_now,
            commands::send_text_query,
            commands::clear_context,
            commands::list_models,
            commands::get_usage_snapshot,
            commands::reset_daily_usage,
            commands::list_sessions,
            commands::get_session_turns,
            commands::delete_session,
            commands::export_session_markdown,
            commands::list_workspaces,
            commands::create_workspace,
            commands::delete_workspace,
            commands::list_documents,
            commands::upload_document,
            commands::delete_document,
            commands::list_screen_targets,
            commands::capture_screen_now,
            commands::get_diagnostics,
            commands::export_diagnostics,
            commands::run_connection_test,
            commands::toggle_overlay,
            commands::update_overlay_settings,
            commands::list_providers,
            commands::save_provider,
            commands::delete_provider,
            commands::set_provider_enabled,
            commands::test_provider_connection,
            commands::discover_provider_models,
            commands::get_provider_usage,
            commands::list_stt_models,
            commands::download_stt_model,
            commands::cancel_model_download,
            commands::delete_stt_model,
            commands::import_local_stt_model,
            commands::test_local_stt,
            commands::detect_local_llm_engines,
            commands::get_hardware_profile,
            commands::check_offline_memory_budget,
            commands::list_local_llm_models,
            commands::download_local_llm_model,
            commands::cancel_local_llm_download,
            commands::import_local_gguf_model,
            commands::delete_local_llm_model,
            commands::create_offline_provider_preset,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Echo AI Tauri application");
}
