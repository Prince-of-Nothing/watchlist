use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use watchlist_core::covers::{
    CoverCandidate, CoverSearchResult, CoverStore, download_cover, pick_auto_cover,
};

use crate::state::AppState;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverProgress {
    pub done: usize,
    pub total: usize,
    pub title: String,
    pub found: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchReport {
    pub checked: usize,
    pub found: usize,
    pub errors: Vec<String>,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_covers(
    state: State<'_, AppState>,
    query: String,
    kind: String,
) -> Result<CoverSearchResult, String> {
    Ok(state.cover_search.search(&query, &kind).await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_cover_candidate(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    candidate: CoverCandidate,
) -> Result<watchlist_core::model::Entry, String> {
    let id = id.parse::<Uuid>().map_err(|_| "Invalid entry id")?;
    let bytes = download_cover(&state.http, &candidate.image_url)
        .await
        .map_err(|error| error.to_string())?;
    let source = candidate
        .source_url
        .clone()
        .or_else(|| Some(candidate.image_url.clone()));
    store_cover_bytes(&app, &state, id, &bytes, source).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_cover_url(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    url: String,
) -> Result<watchlist_core::model::Entry, String> {
    let id = id.parse::<Uuid>().map_err(|_| "Invalid entry id")?;
    let bytes = download_cover(&state.http, &url)
        .await
        .map_err(|error| error.to_string())?;
    store_cover_bytes(&app, &state, id, &bytes, Some(url)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_cover_base64(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    data: String,
) -> Result<watchlist_core::model::Entry, String> {
    let id = id.parse::<Uuid>().map_err(|_| "Invalid entry id")?;
    let data = data
        .split_once(',')
        .map(|(_, data)| data)
        .unwrap_or(data.as_str());
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| format!("Invalid image data: {error}"))?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("Image is larger than 20 MB.".into());
    }
    store_cover_bytes(&app, &state, id, &bytes, None).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn remove_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<watchlist_core::model::Entry, String> {
    let id = id.parse::<Uuid>().map_err(|_| "Invalid entry id")?;
    {
        let vault = state.host.vault.lock().await;
        let store = CoverStore::new(&vault, state.http.clone());
        store.remove(id).map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let entry = {
        let vault = state.host.vault.lock().await;
        vault.load(id).map_err(|error| error.to_string())?
    };
    let _ = app.emit("library-changed", ());
    Ok(entry)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fetch_missing_covers(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FetchReport, String> {
    let entries = {
        let vault = state.host.vault.lock().await;
        vault
            .scan()
            .map_err(|error| error.to_string())?
            .entries
            .into_iter()
            .filter(|entry| entry.cover.is_none())
            .collect::<Vec<_>>()
    };
    let total = entries.len();
    let mut report = FetchReport {
        checked: 0,
        found: 0,
        errors: Vec::new(),
    };
    for (index, entry) in entries.into_iter().enumerate() {
        report.checked += 1;
        let result = auto_cover_entry(&app, &state, entry.id).await;
        let found = match result {
            Ok(Some(updated)) => updated.cover.is_some(),
            Ok(None) => false,
            Err(error) => {
                report.errors.push(format!("{}: {error}", entry.title));
                false
            }
        };
        if found {
            report.found += 1;
        }
        let _ = app.emit(
            "cover-progress",
            CoverProgress {
                done: index + 1,
                total,
                title: entry.title,
                found,
            },
        );
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    }
    Ok(report)
}

pub async fn auto_cover_entry(
    app: &AppHandle,
    state: &AppState,
    id: Uuid,
) -> Result<Option<watchlist_core::model::Entry>, String> {
    let entry = {
        let vault = state.host.vault.lock().await;
        vault.load(id).map_err(|error| error.to_string())?
    };
    if entry.cover.is_some() || entry.title.trim().is_empty() {
        return Ok(Some(entry));
    }
    let search = state.cover_search.search(&entry.title, &entry.kind).await;
    let Some(candidate) = pick_auto_cover(&entry.title, &search.candidates) else {
        return Ok(None);
    };
    let bytes = download_cover(&state.http, &candidate.image_url)
        .await
        .map_err(|error| error.to_string())?;
    let still_missing = {
        let vault = state.host.vault.lock().await;
        vault
            .load(id)
            .map(|entry| entry.cover.is_none())
            .unwrap_or(false)
    };
    if !still_missing {
        return Ok(None);
    }
    let source = candidate
        .source_url
        .clone()
        .or_else(|| Some(candidate.image_url.clone()));
    let updated = store_cover_bytes(app, state, id, &bytes, source).await?;
    Ok(Some(updated))
}

pub(crate) async fn store_cover_bytes(
    app: &AppHandle,
    state: &AppState,
    id: Uuid,
    bytes: &[u8],
    source: Option<String>,
) -> Result<watchlist_core::model::Entry, String> {
    {
        let vault = state.host.vault.lock().await;
        let store = CoverStore::new(&vault, state.http.clone());
        store
            .set_from_bytes(id, bytes, source)
            .map_err(|error| error.to_string())?;
    }
    state.refresh_hash_cache().await?;
    let entry = {
        let vault = state.host.vault.lock().await;
        vault.load(id).map_err(|error| error.to_string())?
    };
    let _ = app.emit("library-changed", ());
    Ok(entry)
}
