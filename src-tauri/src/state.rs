use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

use watchlist_core::config::{ConfigError, ConfigStore, Device, Peer, Settings};
use watchlist_core::covers::providers::USER_AGENT;
use watchlist_core::covers::CoverSearch;
use watchlist_core::model::{Entry, Stats};
use watchlist_core::sync::discovery::{start_discovery, DiscoveryHandle};
use watchlist_core::sync::server::{start_server, ServerHandle};
use watchlist_core::sync::{SyncHost, sync_all};
use watchlist_core::vault::{CachedEntry, HashCache, Vault, VaultIssue};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub addr: Option<String>,
    pub paired_at: chrono::DateTime<chrono::Utc>,
    pub last_sync: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<&Peer> for PeerView {
    fn from(peer: &Peer) -> Self {
        Self {
            id: peer.id.clone(),
            name: peer.name.clone(),
            addr: peer.addr.clone(),
            paired_at: peer.paired_at,
            last_sync: peer.last_sync,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    pub name: String,
    pub path: String,
    pub modified_at: Option<chrono::DateTime<chrono::Utc>>,
    pub preview: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub entries: Vec<Entry>,
    pub issues: Vec<VaultIssue>,
    pub stats: Stats,
    pub vault_path: String,
    pub vault_version: u32,
    pub vault_error: Option<String>,
    pub device: Device,
    pub settings: Settings,
    pub peers: Vec<PeerView>,
    pub conflicts: Vec<ConflictFile>,
    pub cover_base: String,
    pub sync_port: u16,
    pub sync_error: Option<String>,
    pub platform: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub server_port: u16,
    pub pairing_active: bool,
    pub sync_error: Option<String>,
    pub device: Device,
}

pub struct AppState {
    pub config: Arc<ConfigStore>,
    pub host: SyncHost,
    pub settings: Arc<Mutex<Settings>>,
    pub http: reqwest::Client,
    pub cover_search: CoverSearch,
    pub server: Arc<Mutex<Option<ServerHandle>>>,
    pub discovery: Arc<Mutex<Option<DiscoveryHandle>>>,
    pub server_port: Arc<AtomicU16>,
    pub hash_cache: Arc<Mutex<HashCache>>,
    pub sync_lock: Arc<Mutex<()>>,
    pub sync_error: Arc<Mutex<Option<String>>>,
    pub vault_error: Arc<Mutex<Option<String>>>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let config_root = std::env::var_os("WATCHLIST_CONFIG")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty())
            .map(Ok)
            .unwrap_or_else(|| {
                app.path()
                    .app_config_dir()
                    .map_err(|error| format!("config directory: {error}"))
            })?;
        let config = Arc::new(ConfigStore::new(config_root).map_err(|error| error.to_string())?);
        let env_vault = std::env::var_os("WATCHLIST_VAULT")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty());
        let mut settings = config.load_settings().map_err(|error| error.to_string())?;
        let default_name = if cfg!(target_os = "android") {
            "Android device".to_string()
        } else {
            watchlist_core::config::default_device_name()
        };
        let device = config
            .load_device(&default_name)
            .map_err(|error| error.to_string())?;
        let peers = config.load_peers().map_err(|error| error.to_string())?;

        let default_root = default_vault_root(app)?;
        let explicit = settings
            .vault_path
            .as_ref()
            .filter(|path| !path.is_empty());
        let requested = env_vault
            .clone()
            .or_else(|| explicit.map(PathBuf::from))
            .unwrap_or_else(|| default_root.clone());
        let explicit_requested = env_vault.is_some() || explicit.is_some();

        let (vault, vault_error) = if explicit_requested && !requested.exists() {
            let message = format!(
                "The saved vault folder {} is unavailable. Using {} instead.",
                requested.display(),
                default_root.display()
            );
            let vault = Vault::open(default_root.clone(), device.id.clone())
                .map_err(|fallback| format!("{message} Fallback failed: {fallback}"))?;
            (vault, Some(message))
        } else {
            match Vault::open(requested.clone(), device.id.clone()) {
                Ok(vault) => (vault, None),
                Err(error) => {
                    let message = format!(
                        "Could not open {}: {error}. Using {} instead.",
                        requested.display(),
                        default_root.display()
                    );
                    let vault = Vault::open(default_root.clone(), device.id.clone())
                        .map_err(|fallback| format!("{message} Fallback failed: {fallback}"))?;
                    (vault, Some(message))
                }
            }
        };

        let actual_root = vault.root().to_path_buf();
        if env_vault.is_none()
            && !explicit_requested
            && settings.vault_path.as_deref() != Some(actual_root.to_string_lossy().as_ref())
        {
            settings.vault_path = Some(actual_root.to_string_lossy().to_string());
            let _ = config.save_settings(&settings);
        }

        purge_old_trash(&vault, settings.trash_retention_days);
        let mut cache = config.load_hash_cache(&actual_root).unwrap_or_default();
        let _ = vault.refresh_external_edits(&mut cache);
        let _ = config.save_hash_cache(&actual_root, &cache);

        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|error| format!("HTTP client: {error}"))?;

        let hash_cache = Arc::new(Mutex::new(cache));
        let host = SyncHost::new(
            Arc::new(Mutex::new(vault)),
            config.clone(),
            device,
            peers,
            hash_cache.clone(),
        );

        Ok(Self {
            config,
            host,
            settings: Arc::new(Mutex::new(settings)),
            http,
            cover_search: CoverSearch::new(),
            server: Arc::new(Mutex::new(None)),
            discovery: Arc::new(Mutex::new(None)),
            server_port: Arc::new(AtomicU16::new(0)),
            hash_cache,
            sync_lock: Arc::new(Mutex::new(())),
            sync_error: Arc::new(Mutex::new(None)),
            vault_error: Arc::new(Mutex::new(vault_error)),
        })
    }

    pub async fn snapshot(&self) -> Result<Snapshot, String> {
        let (scan, vault_path, vault_version, vault_error) = {
            let vault = self.host.vault.lock().await;
            let scan = vault.scan().map_err(|error| error.to_string())?;
            let inspection = Vault::inspect(vault.root());
            (
                scan,
                vault.root().display().to_string(),
                inspection.format_version.unwrap_or(1),
                self.vault_error.lock().await.clone(),
            )
        };
        let stats = Stats::from_entries(&scan.entries);
        let device = self.host.device().await;
        let settings = self.settings.lock().await.clone();
        let peers = self
            .host
            .peers()
            .await
            .iter()
            .map(PeerView::from)
            .collect();
        let conflicts = list_conflicts(Path::new(&vault_path)).await;
        let sync_error = self.sync_error.lock().await.clone();
        Ok(Snapshot {
            entries: scan.entries,
            issues: scan.issues,
            stats,
            vault_path,
            vault_version,
            vault_error,
            device,
            settings,
            peers,
            conflicts,
            cover_base: cover_base().into(),
            sync_port: self.server_port.load(Ordering::Relaxed),
            sync_error,
            platform: platform_name().into(),
        })
    }

    pub async fn refresh_hash_cache(&self) -> Result<(), String> {
        refresh_hash_cache_shared(&self.host.vault, &self.hash_cache, &self.config)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn reload_external_edits(&self) -> Result<Vec<uuid::Uuid>, String> {
        let vault = self.host.vault.lock().await;
        let mut cache = self.hash_cache.lock().await;
        let edited = vault
            .refresh_external_edits(&mut cache)
            .map_err(|error| error.to_string())?;
        let _ = self.config.save_hash_cache(vault.root(), &cache);
        Ok(edited)
    }

    pub async fn sync_status(&self) -> SyncStatus {
        SyncStatus {
            server_port: self.server_port.load(Ordering::Relaxed),
            pairing_active: self.host.pairing_active().await,
            sync_error: self.sync_error.lock().await.clone(),
            device: self.host.device().await,
        }
    }

    pub async fn set_vault(&self, path: PathBuf) -> Result<(), String> {
        let device = self.host.device().await;
        let vault = Vault::open(path.clone(), device.id.clone()).map_err(|error| error.to_string())?;
        let root = vault.root().to_path_buf();
        let mut cache = self
            .config
            .load_hash_cache(&root)
            .unwrap_or_default();
        let _ = vault.refresh_external_edits(&mut cache);
        let _ = self.config.save_hash_cache(&root, &cache);
        let trash_days = self.settings.lock().await.trash_retention_days;
        purge_old_trash(&vault, trash_days);
        {
            let mut settings = self.settings.lock().await;
            settings.vault_path = Some(root.to_string_lossy().to_string());
            self.config
                .save_settings(&settings)
                .map_err(|error| error.to_string())?;
        }
        *self.host.vault.lock().await = vault;
        *self.hash_cache.lock().await = cache;
        *self.vault_error.lock().await = None;
        Ok(())
    }

    pub async fn update_settings(&self, settings: Settings) -> Result<Settings, String> {
        self.config
            .save_settings(&settings)
            .map_err(|error| error.to_string())?;
        {
            let vault = self.host.vault.lock().await;
            purge_old_trash(&vault, settings.trash_retention_days);
        }
        *self.settings.lock().await = settings.clone();
        Ok(settings)
    }

    pub async fn update_device_name(&self, name: &str) -> Result<Device, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Device name cannot be empty.".into());
        }
        let mut device = self.host.device.write().await;
        device.name = name.to_string();
        self.config
            .save_device(&device)
            .map_err(|error| error.to_string())?;
        Ok(device.clone())
    }
}

pub fn start_background(app: AppHandle) {
    let state = app.state::<AppState>();
    let host = state.host.clone();
    let server_slot = state.server.clone();
    let discovery_slot = state.discovery.clone();
    let server_port = state.server_port.clone();
    let sync_error = state.sync_error.clone();
    let settings = state.settings.clone();
    let sync_lock = state.sync_lock.clone();
    let hash_cache = state.hash_cache.clone();
    let config = state.config.clone();

    let mut library_events = host.subscribe();
    let event_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while library_events.recv().await.is_ok() {
            let _ = event_app.emit("library-changed", ());
        }
    });

    tauri::async_runtime::spawn(async move {
        match start_server(host.clone()).await {
            Ok(server) => {
                let port = server.port();
                server_port.store(port, Ordering::Relaxed);
                *server_slot.lock().await = Some(server);
                match start_discovery(host.device.clone(), server_port.clone()) {
                    Ok(discovery) => *discovery_slot.lock().await = Some(discovery),
                    Err(error) => {
                        *sync_error.lock().await =
                            Some(format!("LAN discovery is unavailable: {error}"));
                    }
                }
                let _ = app.emit("library-changed", ());
            }
            Err(error) => {
                *sync_error.lock().await = Some(format!("Sync server could not start: {error}"));
            }
        }

        tokio::time::sleep(Duration::from_secs(3)).await;
        let mut first = true;
        loop {
            let auto_sync = settings.lock().await.auto_sync;
            if auto_sync && server_port.load(Ordering::Relaxed) > 0 {
                if let Ok(_guard) = sync_lock.try_lock() {
                    let reports = sync_all(&host).await;
                    let changed = reports.iter().any(|report| {
                        report.pulled + report.pushed + report.deleted + report.conflicts > 0
                    });
                    if changed {
                        let _ = refresh_hash_cache_shared(&host.vault, &hash_cache, &config).await;
                        let _ = app.emit("library-changed", ());
                    }
                    let _ = app.emit("sync-status", &reports);
                }
            }
            let delay = if first { 3 } else { 300 };
            first = false;
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
    });
}

pub async fn refresh_hash_cache_shared(
    vault: &Arc<Mutex<Vault>>,
    cache: &Arc<Mutex<HashCache>>,
    config: &ConfigStore,
) -> Result<(), ConfigError> {
    let vault = vault.lock().await;
    let scan = vault.scan().map_err(|error| {
        ConfigError::Io(std::io::Error::other(format!("vault scan: {error}")))
    })?;
    let mut cache = cache.lock().await;
    cache.entries = scan
        .entries
        .iter()
        .filter_map(|entry| {
            scan.hashes
                .get(&entry.id)
                .map(|hash| {
                    (
                        entry.id.to_string(),
                        CachedEntry {
                            content_hash: hash.clone(),
                            updated: entry.updated,
                        },
                    )
                })
        })
        .collect();
    config.save_hash_cache(vault.root(), &cache)
}

pub async fn list_conflicts(vault_root: &Path) -> Vec<ConflictFile> {
    let directory = vault_root.join("conflicts");
    let Ok(read_dir) = std::fs::read_dir(&directory) else {
        return Vec::new();
    };
    let mut conflicts: Vec<ConflictFile> = read_dir
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| {
            let path = entry.path();
            let metadata = entry.metadata().ok();
            let modified_at = metadata
                .as_ref()
                .and_then(|metadata| metadata.modified().ok())
                .map(chrono::DateTime::<chrono::Utc>::from);
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let preview = content
                .lines()
                .filter(|line| !line.trim().is_empty() && *line != "---")
                .take(6)
                .collect::<Vec<_>>()
                .join("\n");
            ConflictFile {
                name: entry.file_name().to_string_lossy().to_string(),
                path: path.display().to_string(),
                modified_at,
                preview,
            }
        })
        .collect();
    conflicts.sort_by(|left, right| right.modified_at.cmp(&left.modified_at));
    conflicts
}

fn purge_old_trash(vault: &Vault, days: u32) {
    if days == 0 {
        return;
    }
    let cutoff = chrono::Utc::now() - chrono::Duration::days(i64::from(days));
    let _ = vault.purge_trash_before(cutoff);
}

pub fn cover_base() -> &'static str {
    if cfg!(windows) || cfg!(target_os = "android") {
        "http://cover.localhost"
    } else {
        "cover://localhost"
    }
}

fn platform_name() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "desktop"
    }
}

fn default_vault_root(app: &AppHandle) -> Result<PathBuf, String> {
    if cfg!(target_os = "android") {
        return Ok(app
            .path()
            .app_data_dir()
            .map_err(|error| format!("app data directory: {error}"))?
            .join("library"));
    }
    Ok(documents_dir(app)?.join("Watchlist"))
}

// Some Linux systems have no XDG documents dir; fall back to $HOME rather than aborting startup.
fn documents_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let path = app.path();
    path.document_dir()
        .or_else(|_| path.home_dir())
        .map_err(|error| format!("documents directory: {error}"))
}

pub fn exports_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let base = if cfg!(target_os = "android") {
        app.path()
            .app_data_dir()
            .map_err(|error| format!("app data directory: {error}"))?
    } else {
        documents_dir(app)?.join("Watchlist Exports")
    };
    std::fs::create_dir_all(&base).map_err(|error| error.to_string())?;
    Ok(base)
}
