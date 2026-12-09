use std::path::PathBuf;

use chrono::Utc;
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, State};

use watchlist_core::config::Settings;
use watchlist_core::export;
use watchlist_core::model::{Entry, EntryDraft, Status};
use watchlist_core::vault::{Tombstone, TrashEntry, VaultInspection};

use crate::state::{
    AppState, ConflictFile, Snapshot, SyncStatus, exports_dir, list_conflicts as read_conflicts,
};

#[tauri::command(rename_all = "snake_case")]
pub async fn get_snapshot(state: State<'_, AppState>) -> Result<Snapshot, String> {
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reload_library(state: State<'_, AppState>) -> Result<Snapshot, String> {
    state.reload_external_edits().await?;
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    draft: EntryDraft,
) -> Result<Entry, String> {
    let device_id = state.host.device().await.id;
    let entry = {
        let vault = state.host.vault.lock().await;
        vault
            .create(draft, &device_id)
            .map_err(|error| error.to_string())?
    };
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    if state.settings.lock().await.auto_fetch_covers && entry.cover.is_none() {
        let app_handle = app.clone();
        let entry_id = entry.id;
        tauri::async_runtime::spawn(async move {
            let state = app_handle.state::<AppState>();
            let _ = crate::cover_commands::auto_cover_entry(&app_handle, &state, entry_id).await;
        });
    }
    Ok(entry)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn save_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    mut entry: Entry,
) -> Result<Entry, String> {
    let device_id = state.host.device().await.id;
    entry.updated = Utc::now();
    entry.modified_by = device_id;
    {
        let vault = state.host.vault.lock().await;
        vault
            .save(&mut entry)
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    Ok(entry)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub snapshot: Snapshot,
    /// The deleted Markdown, kept in the UI so an immediate undo can restore it.
    pub undo: Option<String>,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<DeleteResult, String> {
    let id = id.parse::<uuid::Uuid>().map_err(|_| "Invalid entry id")?;
    let undo = {
        let vault = state.host.vault.lock().await;
        let content = vault
            .read_entry_content(id)
            .map_err(|error| error.to_string())?;
        if let Some(content) = &content {
            vault
                .trash_entry(content)
                .map_err(|error| error.to_string())?;
        }
        vault.delete(id).map_err(|error| error.to_string())?;
        content
    };
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    Ok(DeleteResult {
        snapshot: state.snapshot().await?,
        undo,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn restore_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    content: String,
) -> Result<Snapshot, String> {
    {
        let vault = state.host.vault.lock().await;
        vault
            .restore_entry(&content)
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_trash(state: State<'_, AppState>) -> Result<Vec<TrashEntry>, String> {
    let vault = state.host.vault.lock().await;
    vault.list_trash().map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn restore_trashed(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let id = id.parse::<uuid::Uuid>().map_err(|_| "Invalid entry id")?;
    {
        let vault = state.host.vault.lock().await;
        vault
            .restore_trash(id)
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn purge_trashed(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TrashEntry>, String> {
    let id = id.parse::<uuid::Uuid>().map_err(|_| "Invalid entry id")?;
    let vault = state.host.vault.lock().await;
    vault.purge_trash(id).map_err(|error| error.to_string())?;
    vault.list_trash().map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn empty_trash(state: State<'_, AppState>) -> Result<Vec<TrashEntry>, String> {
    let vault = state.host.vault.lock().await;
    vault.empty_trash().map_err(|error| error.to_string())?;
    vault.list_trash().map_err(|error| error.to_string())
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QuickPatch {
    pub status: Option<Status>,
    pub rating: Option<u8>,
    pub clear_rating: bool,
    pub favorite: Option<bool>,
    pub progress_current: Option<u32>,
    pub progress_total: Option<u32>,
    pub clear_progress: bool,
}

fn apply_patch(entry: &mut Entry, patch: &QuickPatch) {
    if let Some(status) = patch.status {
        entry.status = status;
    }
    if patch.clear_rating {
        entry.rating = None;
    } else if let Some(rating) = patch.rating {
        entry.rating = Some(rating);
    }
    if let Some(favorite) = patch.favorite {
        entry.favorite = favorite;
    }
    if patch.clear_progress {
        entry.progress_current = None;
        entry.progress_total = None;
    } else {
        if patch.progress_current.is_some() {
            entry.progress_current = patch.progress_current;
        }
        if patch.progress_total.is_some() {
            entry.progress_total = patch.progress_total;
        }
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn quick_update(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    patch: QuickPatch,
) -> Result<Entry, String> {
    let id = id.parse::<uuid::Uuid>().map_err(|_| "Invalid entry id")?;
    let device_id = state.host.device().await.id;
    let mut entry = {
        let vault = state.host.vault.lock().await;
        vault.load(id).map_err(|error| error.to_string())?
    };
    apply_patch(&mut entry, &patch);
    entry.edited_by(&device_id);
    {
        let vault = state.host.vault.lock().await;
        vault
            .save(&mut entry)
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    Ok(entry)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn bulk_update(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    patch: QuickPatch,
) -> Result<Snapshot, String> {
    let device_id = state.host.device().await.id;
    let parsed: Vec<uuid::Uuid> = ids
        .iter()
        .map(|id| id.parse::<uuid::Uuid>())
        .collect::<Result<_, _>>()
        .map_err(|_| "Invalid entry id")?;
    {
        let vault = state.host.vault.lock().await;
        for id in parsed {
            let Ok(mut entry) = vault.load(id) else {
                continue;
            };
            apply_patch(&mut entry, &patch);
            entry.edited_by(&device_id);
            vault
                .save_unindexed(&mut entry)
                .map_err(|error| error.to_string())?;
        }
        vault
            .rewrite_index()
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn bulk_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Snapshot, String> {
    let device_id = state.host.device().await.id;
    let parsed: Vec<uuid::Uuid> = ids
        .iter()
        .map(|id| id.parse::<uuid::Uuid>())
        .collect::<Result<_, _>>()
        .map_err(|_| "Invalid entry id")?;
    {
        let vault = state.host.vault.lock().await;
        for id in parsed {
            let content = vault
                .read_entry_content(id)
                .map_err(|error| error.to_string())?;
            if let Some(content) = content {
                vault
                    .trash_entry(&content)
                    .map_err(|error| error.to_string())?;
                if vault
                    .remove_entry_file(id)
                    .map_err(|error| error.to_string())?
                {
                    vault
                        .put_tombstone(Tombstone {
                            id,
                            deleted_at: Utc::now(),
                            device_id: device_id.clone(),
                        })
                        .map_err(|error| error.to_string())?;
                }
            }
        }
        let _ = vault.cleanup_covers();
        vault
            .rewrite_index()
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.lock().await.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn save_settings(
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings, String> {
    if !matches!(settings.theme.as_str(), "system" | "light" | "dark") {
        return Err("Unknown theme.".into());
    }
    if !matches!(settings.accent.as_str(), "vermilion" | "teal" | "plum" | "gold") {
        return Err("Unknown accent.".into());
    }
    if !matches!(settings.default_view.as_str(), "grid" | "list") {
        return Err("Unknown library view.".into());
    }
    if !matches!(
        settings.default_sort.as_str(),
        "updated" | "created" | "title" | "rating" | "progress" | "status"
    ) {
        return Err("Unknown sort order.".into());
    }
    settings.vault_path = state.settings.lock().await.vault_path.clone();
    state.update_settings(settings).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_device_name(
    state: State<'_, AppState>,
    name: String,
) -> Result<watchlist_core::config::Device, String> {
    state.update_device_name(&name).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn inspect_vault(path: String) -> VaultInspection {
    watchlist_core::vault::Vault::inspect(std::path::Path::new(&path))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn choose_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Snapshot, String> {
    state.set_vault(PathBuf::from(path)).await?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn export_library(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
) -> Result<String, String> {
    let (entries, root) = {
        let vault = state.host.vault.lock().await;
        let scan = vault.scan().map_err(|error| error.to_string())?;
        (scan.entries, vault.root().to_path_buf())
    };
    let directory = exports_dir(&app)?;
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    match format.to_ascii_lowercase().as_str() {
        "csv" => {
            let path = directory.join(format!("watchlist-{stamp}.csv"));
            std::fs::write(
                &path,
                export::to_csv(&entries).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            Ok(path.display().to_string())
        }
        "json" => {
            let path = directory.join(format!("watchlist-{stamp}.json"));
            std::fs::write(
                &path,
                export::to_json(&entries).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            Ok(path.display().to_string())
        }
        "markdown" | "vault" => {
            let path = directory.join(format!("watchlist-vault-{stamp}"));
            let report = export::copy_vault(&root, &path).map_err(|error| error.to_string())?;
            Ok(format!(
                "{} ({} entries, {} covers)",
                path.display(),
                report.entries,
                report.covers
            ))
        }
        _ => Err("Export format must be csv, json or markdown.".into()),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_sync_status(state: State<'_, AppState>) -> Result<SyncStatus, String> {
    Ok(state.sync_status().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_conflicts(state: State<'_, AppState>) -> Result<Vec<ConflictFile>, String> {
    let root = {
        let vault = state.host.vault.lock().await;
        vault.root().to_path_buf()
    };
    Ok(read_conflicts(&root).await)
}

fn conflict_path(root: &std::path::Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return Err("Invalid conflict name".into());
    }
    Ok(root.join("conflicts").join(name))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn restore_conflict(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Snapshot, String> {
    let root = {
        let vault = state.host.vault.lock().await;
        let root = vault.root().to_path_buf();
        let content = std::fs::read_to_string(conflict_path(&root, &name)?)
            .map_err(|error| error.to_string())?;
        vault
            .restore_entry(&content)
            .map_err(|error| error.to_string())?;
        root
    };
    std::fs::remove_file(conflict_path(&root, &name)?).map_err(|error| error.to_string())?;
    state.refresh_hash_cache().await?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_conflict(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Snapshot, String> {
    let root = {
        let vault = state.host.vault.lock().await;
        vault.root().to_path_buf()
    };
    std::fs::remove_file(conflict_path(&root, &name)?).map_err(|error| error.to_string())?;
    let _ = app.emit("library-changed", ());
    state.snapshot().await
}
