use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, State};

use watchlist_core::config::SyncLogEntry;
use watchlist_core::sync::client::pair_with;
use watchlist_core::sync::{DiscoveredPeer, PairingSession, SyncReport, sync_all as run_sync_all, sync_peer as run_sync};

use crate::state::{AppState, PeerView};

#[tauri::command(rename_all = "snake_case")]
pub async fn start_pairing(state: State<'_, AppState>) -> Result<PairingSession, String> {
    if state.server_port.load(Ordering::Relaxed) == 0 {
        return Err("The sync server is still starting. Try again in a moment.".into());
    }
    Ok(state.host.begin_pairing().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn stop_pairing(state: State<'_, AppState>) -> Result<(), String> {
    state.host.stop_pairing().await;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_peers(state: State<'_, AppState>) -> Result<Vec<PeerView>, String> {
    Ok(state
        .host
        .peers()
        .await
        .iter()
        .map(PeerView::from)
        .collect())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_discovered_peers(
    state: State<'_, AppState>,
) -> Result<Vec<DiscoveredPeer>, String> {
    if let Some(discovery) = state.discovery.lock().await.as_ref() {
        Ok(discovery.list().await)
    } else {
        Ok(Vec::new())
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pair_peer(
    app: AppHandle,
    state: State<'_, AppState>,
    addr: String,
    code: String,
) -> Result<PeerView, String> {
    let port = state.server_port.load(Ordering::Relaxed);
    if port == 0 {
        return Err("The sync server is still starting. Try again in a moment.".into());
    }
    let peer = pair_with(&state.host, &addr, &code, port)
        .await
        .map_err(|error| error.to_string())?;
    let _ = app.emit("peers-changed", ());
    Ok(PeerView::from(&peer))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn forget_peer(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state
        .host
        .remove_peer(&id)
        .await
        .map_err(|error| error.to_string())?;
    let _ = app.emit("peers-changed", ());
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_peer(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<SyncReport, String> {
    let peer = state
        .host
        .peers()
        .await
        .into_iter()
        .find(|peer| peer.id == id)
        .ok_or_else(|| "That device is not paired.".to_string())?;
    let _guard = state
        .sync_lock
        .try_lock()
        .map_err(|_| "A sync is already running.".to_string())?;
    let report = run_sync(&state.host, &peer).await;
    finish_sync(&app, &state, &report).await?;
    Ok(report)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<SyncReport>, String> {
    let _guard = state
        .sync_lock
        .try_lock()
        .map_err(|_| "A sync is already running.".to_string())?;
    let reports = run_sync_all(&state.host).await;
    for report in &reports {
        finish_sync(&app, &state, report).await?;
    }
    Ok(reports)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_sync_log(state: State<'_, AppState>) -> Result<Vec<SyncLogEntry>, String> {
    state
        .config
        .read_sync_log(200)
        .map_err(|error| error.to_string())
}

async fn finish_sync(
    app: &AppHandle,
    state: &AppState,
    report: &SyncReport,
) -> Result<(), String> {
    state.refresh_hash_cache().await?;
    if report.pulled + report.pushed + report.deleted + report.conflicts > 0 {
        let _ = app.emit("library-changed", ());
    }
    let _ = app.emit("sync-status", report);
    Ok(())
}
