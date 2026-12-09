use serde::Deserialize;
use tauri::{AppHandle, Emitter, State};

use watchlist_core::imports::{
    ImportOptions, ImportPreview, ImportReport, ImportRow, ImportSource,
    apply_import as apply_rows, preview_import as build_preview,
    preview_old_vault_files as build_old_preview,
};

use crate::cover_commands::{CoverProgress, auto_cover_entry, store_cover_bytes};
use crate::state::AppState;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OldVaultFile {
    pub name: String,
    pub content: String,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn preview_import(
    state: State<'_, AppState>,
    source: ImportSource,
    input: String,
    file_name: Option<String>,
) -> Result<ImportPreview, String> {
    let existing = {
        let vault = state.host.vault.lock().await;
        vault
            .scan()
            .map_err(|error| error.to_string())?
            .entries
    };
    build_preview(source, &input, &existing, file_name.as_deref())
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn preview_old_vault_files(
    state: State<'_, AppState>,
    files: Vec<OldVaultFile>,
) -> Result<ImportPreview, String> {
    let existing = {
        let vault = state.host.vault.lock().await;
        vault
            .scan()
            .map_err(|error| error.to_string())?
            .entries
    };
    Ok(build_old_preview(
        files
            .into_iter()
            .map(|file| (file.name, file.content))
            .collect(),
        &existing,
    ))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn apply_import(
    app: AppHandle,
    state: State<'_, AppState>,
    rows: Vec<ImportRow>,
    include_duplicates: bool,
) -> Result<ImportReport, String> {
    let device_id = state.host.device().await.id;
    let mut report = {
        let vault = state.host.vault.lock().await;
        apply_rows(
            &vault,
            rows,
            &ImportOptions {
                include_duplicates,
                device_id,
            },
        )
        .map_err(|error| error.to_string())?
    };
    let auto_fetch = state.settings.lock().await.auto_fetch_covers;
    let work: Vec<_> = report
        .entries
        .iter()
        .filter(|entry| {
            auto_fetch || entry.local_cover.is_some() || entry.cover_url.is_some()
        })
        .collect();
    let total = work.len();
    for (index, entry) in work.into_iter().enumerate() {
        let mut found = false;
        if let Some(local) = &entry.local_cover {
            match std::fs::read(local) {
                Ok(bytes) => {
                    match store_cover_bytes(&app, &state, entry.id, &bytes, None).await {
                        Ok(_) => found = true,
                        Err(error) => report.errors.push(format!("{}: {error}", entry.title)),
                    }
                }
                Err(error) => report
                    .errors
                    .push(format!("{}: local cover: {error}", entry.title)),
            }
        } else if let Some(url) = &entry.cover_url {
            match watchlist_core::covers::download_cover(&state.http, url).await {
                Ok(bytes) => {
                    match store_cover_bytes(&app, &state, entry.id, &bytes, Some(url.clone())).await {
                        Ok(_) => found = true,
                        Err(error) => report.errors.push(format!("{}: {error}", entry.title)),
                    }
                }
                Err(error) => report
                    .errors
                    .push(format!("{}: cover download: {error}", entry.title)),
            }
        } else if auto_fetch {
            match auto_cover_entry(&app, &state, entry.id).await {
                Ok(Some(updated)) => found = updated.cover.is_some(),
                Ok(None) => {}
                Err(error) => report.errors.push(format!("{}: {error}", entry.title)),
            }
        }
        let _ = app.emit(
            "cover-progress",
            CoverProgress {
                done: index + 1,
                total,
                title: entry.title.clone(),
                found,
            },
        );
        if total > 1 {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    Ok(report)
}
