mod commands;
mod cover_commands;
mod import_commands;
mod state;
mod sync_commands;

use tauri::Manager;
use watchlist_core::covers::CoverStore;
use watchlist_core::vault::validate_hash;

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("cover", |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let path = request.uri().path().trim_start_matches('/');
                let hash = path.rsplit('/').next().unwrap_or_default().to_string();
                let thumb = request
                    .uri()
                    .query()
                    .is_some_and(|query| query.split('&').any(|part| part == "thumb=1"));
                let response = if validate_hash(&hash).is_err() {
                    http::Response::builder()
                        .status(http::StatusCode::NOT_FOUND)
                        .body(Vec::new())
                        .unwrap()
                } else {
                    let state = app.state::<AppState>();
                    let result = {
                        let vault = state.host.vault.lock().await;
                        let store = CoverStore::new(&vault, state.http.clone());
                        store.read(&hash, thumb)
                    };
                    match result {
                        Ok(bytes) => http::Response::builder()
                            .status(http::StatusCode::OK)
                            .header(http::header::CONTENT_TYPE, "image/jpeg")
                            .header(
                                http::header::CACHE_CONTROL,
                                "public, max-age=31536000, immutable",
                            )
                            .body(bytes)
                            .unwrap(),
                        Err(_) => http::Response::builder()
                            .status(http::StatusCode::NOT_FOUND)
                            .body(Vec::new())
                            .unwrap(),
                    }
                };
                responder.respond(response);
            });
        })
        .setup(|app| {
            let state = AppState::new(app.handle()).map_err(|error| {
                Box::<dyn std::error::Error>::from(std::io::Error::other(error))
            })?;
            app.manage(state);
            state::start_background(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::reload_library,
            commands::create_entry,
            commands::save_entry,
            commands::delete_entry,
            commands::restore_entry,
            commands::list_trash,
            commands::restore_trashed,
            commands::purge_trashed,
            commands::empty_trash,
            commands::quick_update,
            commands::bulk_update,
            commands::bulk_delete,
            commands::get_settings,
            commands::save_settings,
            commands::update_device_name,
            commands::inspect_vault,
            commands::choose_vault,
            commands::export_library,
            commands::get_sync_status,
            commands::list_conflicts,
            commands::restore_conflict,
            commands::delete_conflict,
            cover_commands::search_covers,
            cover_commands::set_cover_candidate,
            cover_commands::set_cover_url,
            cover_commands::set_cover_base64,
            cover_commands::remove_cover,
            cover_commands::fetch_missing_covers,
            import_commands::preview_import,
            import_commands::preview_old_vault_files,
            import_commands::apply_import,
            sync_commands::start_pairing,
            sync_commands::stop_pairing,
            sync_commands::list_peers,
            sync_commands::list_discovered_peers,
            sync_commands::pair_peer,
            sync_commands::forget_peer,
            sync_commands::sync_peer,
            sync_commands::sync_all,
            sync_commands::list_sync_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tauri application");
}
