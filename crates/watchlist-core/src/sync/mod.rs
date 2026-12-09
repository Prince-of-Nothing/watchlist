//! Local-network pairing and Markdown vault sync.

pub mod client;
pub mod discovery;
pub mod server;

pub use client::{pair_with, sync_all, sync_peer};

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};
use rand::{Rng, RngCore};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{Mutex, RwLock, broadcast};
use uuid::Uuid;

use crate::config::{ConfigError, ConfigStore, Device, Peer, SyncBase, SyncLogEntry};
use crate::covers::cover_hash_from_path;
use crate::covers::image::sha256_hex;
use crate::vault::{CachedEntry, HashCache, Tombstone, Vault, VaultError};

pub const PROTOCOL_VERSION: u8 = 1;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("vault: {0}")]
    Vault(#[from] VaultError),
    #[error("config: {0}")]
    Config(#[from] ConfigError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("pairing: {0}")]
    Pairing(String),
    #[error("peer has no known address; discover or add it manually")]
    NoAddress,
    #[error("{0}")]
    Invalid(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub id: Uuid,
    pub updated: DateTime<Utc>,
    pub modified_by: String,
    pub content_hash: String,
    pub cover_hash: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub protocol: u8,
    pub device_id: String,
    pub device_name: String,
    pub generated_at: DateTime<Utc>,
    pub entries: Vec<ManifestEntry>,
    pub tombstones: Vec<Tombstone>,
    pub covers: Vec<String>,
}

impl Manifest {
    pub fn build(vault: &Vault, device: &Device) -> Result<Manifest, SyncError> {
        let scan = vault.scan()?;
        let mut covers = BTreeSet::new();
        let mut entries = Vec::new();
        for entry in &scan.entries {
            let Some(content_hash) = scan.hashes.get(&entry.id).cloned() else {
                continue;
            };
            let cover_hash = entry.cover.as_deref().and_then(cover_hash_from_path);
            if let Some(hash) = &cover_hash
                && vault.cover_abs_path(hash, false)?.exists()
            {
                covers.insert(hash.clone());
            }
            entries.push(ManifestEntry {
                id: entry.id,
                updated: entry.updated,
                modified_by: entry.modified_by.clone(),
                content_hash,
                cover_hash,
            });
        }
        Ok(Manifest {
            protocol: PROTOCOL_VERSION,
            device_id: device.id.clone(),
            device_name: device.name.clone(),
            generated_at: Utc::now(),
            entries,
            tombstones: vault.tombstones()?,
            covers: covers.into_iter().collect(),
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Version {
    pub updated_ms: i64,
    pub modified_by: String,
    pub tombstone: bool,
    pub content_hash: String,
}

impl Version {
    pub fn entry(entry: &ManifestEntry) -> Self {
        Self {
            updated_ms: entry.updated.timestamp_millis(),
            modified_by: entry.modified_by.clone(),
            tombstone: false,
            content_hash: entry.content_hash.clone(),
        }
    }

    pub fn tombstone(tombstone: &Tombstone) -> Self {
        Self {
            updated_ms: tombstone.deleted_at.timestamp_millis(),
            modified_by: tombstone.device_id.clone(),
            tombstone: true,
            content_hash: String::new(),
        }
    }

    pub fn local_entry(entry: &crate::model::Entry, content_hash: &str) -> Self {
        Self {
            updated_ms: entry.updated.timestamp_millis(),
            modified_by: entry.modified_by.clone(),
            tombstone: false,
            content_hash: content_hash.to_string(),
        }
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.updated_ms
            .cmp(&other.updated_ms)
            .then_with(|| self.modified_by.cmp(&other.modified_by))
            .then_with(|| self.tombstone.cmp(&other.tombstone))
            .then_with(|| self.content_hash.cmp(&other.content_hash))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
pub enum EffectiveState {
    Entry(ManifestEntry),
    Tombstone(Tombstone),
}

impl EffectiveState {
    pub fn version(&self) -> Version {
        match self {
            EffectiveState::Entry(entry) => Version::entry(entry),
            EffectiveState::Tombstone(tombstone) => Version::tombstone(tombstone),
        }
    }
}

pub fn effective_states(manifest: &Manifest) -> HashMap<Uuid, EffectiveState> {
    let mut states = HashMap::new();
    for entry in &manifest.entries {
        states.insert(entry.id, EffectiveState::Entry(entry.clone()));
    }
    for tombstone in &manifest.tombstones {
        let replace = states
            .get(&tombstone.id)
            .is_none_or(|state| Version::tombstone(tombstone) > state.version());
        if replace {
            states.insert(tombstone.id, EffectiveState::Tombstone(tombstone.clone()));
        }
    }
    states
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDiff {
    pub pull_entries: Vec<ManifestEntry>,
    pub push_entries: Vec<ManifestEntry>,
    pub pull_tombstones: Vec<Tombstone>,
    pub push_tombstones: Vec<Tombstone>,
    pub pull_covers: Vec<String>,
    pub push_covers: Vec<String>,
}

pub fn diff(local: &Manifest, remote: &Manifest) -> SyncDiff {
    let local_states = effective_states(local);
    let remote_states = effective_states(remote);
    let ids: BTreeSet<Uuid> = local_states
        .keys()
        .chain(remote_states.keys())
        .copied()
        .collect();

    let mut result = SyncDiff::default();
    for id in ids {
        let local_state = local_states.get(&id);
        let remote_state = remote_states.get(&id);
        let local_version = local_state.map(EffectiveState::version);
        let remote_version = remote_state.map(EffectiveState::version);

        match (local_version, remote_version) {
            (None, Some(_)) => push_remote(remote_state.unwrap(), &mut result),
            (Some(_), None) => push_local(local_state.unwrap(), &mut result),
            (Some(local_version), Some(remote_version)) if local_version < remote_version => {
                push_remote(remote_state.unwrap(), &mut result)
            }
            (Some(local_version), Some(remote_version)) if local_version > remote_version => {
                push_local(local_state.unwrap(), &mut result)
            }
            _ => {}
        }
    }

    let local_covers: BTreeSet<&String> = local.covers.iter().collect();
    let remote_covers: BTreeSet<&String> = remote.covers.iter().collect();
    let mut pull_covers = BTreeSet::new();
    let mut push_covers = BTreeSet::new();
    for state in remote_states.values() {
        if let EffectiveState::Entry(entry) = state
            && let Some(cover) = &entry.cover_hash
            && !local_covers.contains(cover)
        {
            pull_covers.insert(cover.clone());
        }
    }
    for state in local_states.values() {
        if let EffectiveState::Entry(entry) = state
            && let Some(cover) = &entry.cover_hash
            && !remote_covers.contains(cover)
        {
            push_covers.insert(cover.clone());
        }
    }
    result.pull_covers = pull_covers.into_iter().collect();
    result.push_covers = push_covers.into_iter().collect();
    result
}

fn push_remote(state: &EffectiveState, diff: &mut SyncDiff) {
    match state {
        EffectiveState::Entry(entry) => diff.pull_entries.push(entry.clone()),
        EffectiveState::Tombstone(tombstone) => diff.pull_tombstones.push(tombstone.clone()),
    }
}

fn push_local(state: &EffectiveState, diff: &mut SyncDiff) {
    match state {
        EffectiveState::Entry(entry) => diff.push_entries.push(entry.clone()),
        EffectiveState::Tombstone(tombstone) => diff.push_tombstones.push(tombstone.clone()),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    pub applied: bool,
    pub conflict_copy: Option<String>,
    pub reason: String,
}

impl ApplyOutcome {
    pub fn ignored(reason: impl Into<String>) -> Self {
        Self {
            applied: false,
            conflict_copy: None,
            reason: reason.into(),
        }
    }

    pub fn applied(conflict_copy: Option<String>) -> Self {
        Self {
            applied: true,
            conflict_copy,
            reason: "applied".into(),
        }
    }
}

pub fn apply_remote_entry(
    vault: &Vault,
    peer_id: &str,
    remote: &ManifestEntry,
    content: &str,
    base_hash: Option<&str>,
) -> Result<ApplyOutcome, SyncError> {
    let actual_hash = sha256_hex(content.as_bytes());
    if actual_hash != remote.content_hash {
        return Err(SyncError::Protocol(format!(
            "entry {} content hash does not match the manifest",
            remote.id
        )));
    }
    let local_entry = vault.load_fast(remote.id).ok().flatten();
    if let Some(entry) = &local_entry {
        if entry.id != remote.id {
            return Err(SyncError::Protocol("entry id mismatch".into()));
        }
    }
    let local_tombstone = vault
        .tombstones()?
        .into_iter()
        .find(|tombstone| tombstone.id == remote.id);
    let local_version = local_entry
        .as_ref()
        .and_then(|entry| {
            vault
                .read_entry_content(entry.id)
                .ok()
                .flatten()
                .map(|content| Version::local_entry(entry, &sha256_hex(content.as_bytes())))
        })
        .into_iter()
        .chain(local_tombstone.as_ref().map(Version::tombstone))
        .max();
    let remote_version = Version::entry(remote);

    if local_version
        .as_ref()
        .is_some_and(|local| local >= &remote_version)
    {
        return Ok(ApplyOutcome::ignored("local entry is newer or equal"));
    }

    let mut conflict_copy = None;
    if let (Some(local_entry), Some(local_content)) = (
        &local_entry,
        vault.read_entry_content(remote.id).ok().flatten(),
    ) {
        let local_hash = sha256_hex(local_content.as_bytes());
        if local_hash != remote.content_hash && base_hash != Some(local_hash.as_str()) {
            let path = vault.write_conflict_copy(remote.id, &local_content, peer_id)?;
            conflict_copy = Some(path.display().to_string());
        }
        let _ = local_entry;
    }

    if local_tombstone.is_some() {
        vault.remove_tombstone(remote.id)?;
    }
    if local_entry
        .as_ref()
        .and_then(|_| vault.read_entry_content(remote.id).ok().flatten())
        .is_some_and(|content| sha256_hex(content.as_bytes()) == remote.content_hash)
    {
        return Ok(ApplyOutcome::applied(conflict_copy));
    }

    // Callers rebuild index.md once per batch (server: per request).
    vault.store_raw_entry_unindexed(content)?;
    Ok(ApplyOutcome::applied(conflict_copy))
}

pub fn apply_remote_tombstone(
    vault: &Vault,
    peer_id: &str,
    remote: &Tombstone,
    base_hash: Option<&str>,
) -> Result<ApplyOutcome, SyncError> {
    let local_entry = vault.load_fast(remote.id).ok().flatten();
    let local_content = if local_entry.is_some() {
        vault.read_entry_content(remote.id).ok().flatten()
    } else {
        None
    };
    let local_tombstone = vault
        .tombstones()?
        .into_iter()
        .find(|tombstone| tombstone.id == remote.id);
    let local_version = local_entry
        .as_ref()
        .map(|entry| {
            let hash = local_content
                .as_deref()
                .map(|content| sha256_hex(content.as_bytes()))
                .unwrap_or_default();
            Version::local_entry(entry, &hash)
        })
        .into_iter()
        .chain(local_tombstone.as_ref().map(Version::tombstone))
        .max();
    let remote_version = Version::tombstone(remote);
    if local_version
        .as_ref()
        .is_some_and(|local| local >= &remote_version)
    {
        return Ok(ApplyOutcome::ignored("local state is newer or equal"));
    }

    let mut conflict_copy = None;
    if let Some(content) = &local_content {
        let local_hash = sha256_hex(content.as_bytes());
        if base_hash != Some(local_hash.as_str()) {
            let path = vault.write_conflict_copy(remote.id, content, peer_id)?;
            conflict_copy = Some(path.display().to_string());
        }
    }
    let _ = vault.remove_entry_file(remote.id)?;
    vault.put_tombstone(remote.clone())?;
    Ok(ApplyOutcome::applied(conflict_copy))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub peer_id: String,
    pub peer_name: String,
    pub pulled: usize,
    pub pushed: usize,
    pub deleted: usize,
    pub conflicts: usize,
    pub errors: Vec<String>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
}

impl SyncReport {
    pub fn log_entry(&self) -> SyncLogEntry {
        SyncLogEntry {
            at: self.finished_at,
            peer_id: self.peer_id.clone(),
            peer_name: self.peer_name.clone(),
            pulled: self.pulled,
            pushed: self.pushed,
            deleted: self.deleted,
            conflicts: self.conflicts,
            error: (!self.errors.is_empty()).then(|| self.errors.join("; ")),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingSession {
    pub code: String,
    pub expires_at: DateTime<Utc>,
    pub attempts: u32,
}

impl PairingSession {
    pub fn new() -> Self {
        let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000));
        Self {
            code,
            expires_at: Utc::now() + chrono::Duration::minutes(2),
            attempts: 0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.expires_at > Utc::now() && self.attempts < 5
    }
}

impl Default for PairingSession {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequest {
    pub code: String,
    pub device_id: String,
    pub device_name: String,
    pub sync_port: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResponse {
    pub token: String,
    pub device: Device,
    pub server_time: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub protocol: u8,
    pub device_id: String,
    pub device_name: String,
    pub server_time: DateTime<Utc>,
    pub pairing_active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPeer {
    pub id: String,
    pub name: String,
    pub addr: String,
    pub last_seen: DateTime<Utc>,
}

#[derive(Clone)]
pub struct SyncHost {
    pub vault: Arc<Mutex<Vault>>,
    pub config: Arc<ConfigStore>,
    pub device: Arc<RwLock<Device>>,
    pub peers: Arc<Mutex<Vec<Peer>>>,
    pub pairing: Arc<Mutex<Option<PairingSession>>>,
    pub hash_cache: Arc<Mutex<HashCache>>,
    maintenance_dirty: Arc<AtomicBool>,
    events: broadcast::Sender<()>,
}

impl SyncHost {
    pub fn new(
        vault: Arc<Mutex<Vault>>,
        config: Arc<ConfigStore>,
        device: Device,
        peers: Vec<Peer>,
        hash_cache: Arc<Mutex<HashCache>>,
    ) -> Self {
        let (events, _) = broadcast::channel(32);
        Self {
            vault,
            config,
            device: Arc::new(RwLock::new(device)),
            peers: Arc::new(Mutex::new(peers)),
            pairing: Arc::new(Mutex::new(None)),
            hash_cache,
            maintenance_dirty: Arc::new(AtomicBool::new(false)),
            events,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }

    /// A peer wrote entries or tombstones; rebuild index.md and sweep covers
    /// on the next manifest fetch instead of once per received entry.
    pub fn mark_maintenance_dirty(&self) {
        self.maintenance_dirty.store(true, Ordering::Relaxed);
    }

    pub fn take_maintenance_dirty(&self) -> bool {
        self.maintenance_dirty.swap(false, Ordering::Relaxed)
    }

    pub fn notify_changed(&self) {
        let _ = self.events.send(());
    }

    pub async fn device(&self) -> Device {
        self.device.read().await.clone()
    }

    pub async fn begin_pairing(&self) -> PairingSession {
        let session = PairingSession::new();
        *self.pairing.lock().await = Some(session.clone());
        session
    }

    pub async fn stop_pairing(&self) {
        *self.pairing.lock().await = None;
    }

    pub async fn pairing_active(&self) -> bool {
        self.pairing
            .lock()
            .await
            .as_ref()
            .is_some_and(PairingSession::is_active)
    }

    pub async fn peers(&self) -> Vec<Peer> {
        self.peers.lock().await.clone()
    }

    pub async fn upsert_peer(&self, peer: Peer) -> Result<(), SyncError> {
        let mut peers = self.peers.lock().await;
        if let Some(existing) = peers.iter_mut().find(|existing| existing.id == peer.id) {
            *existing = peer;
        } else {
            peers.push(peer);
        }
        peers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.config.save_peers(&peers)?;
        Ok(())
    }

    pub async fn remove_peer(&self, peer_id: &str) -> Result<(), SyncError> {
        let mut peers = self.peers.lock().await;
        peers.retain(|peer| peer.id != peer_id);
        self.config.save_peers(&peers)?;
        Ok(())
    }

    pub async fn update_last_sync(&self, peer_id: &str, at: DateTime<Utc>) {
        let mut peers = self.peers.lock().await;
        if let Some(peer) = peers.iter_mut().find(|peer| peer.id == peer_id) {
            peer.last_sync = Some(at);
        }
        let _ = self.config.save_peers(&peers);
    }

    pub async fn peer_for_token(&self, token: &str) -> Option<Peer> {
        let peers = self.peers.lock().await;
        peers
            .iter()
            .find(|peer| constant_time_eq(peer.token.as_bytes(), token.as_bytes()))
            .cloned()
    }

    pub async fn base_for(&self, peer_id: &str) -> Result<SyncBase, SyncError> {
        Ok(self.config.load_sync_base(peer_id)?)
    }

    pub async fn save_base(&self, base: &SyncBase) -> Result<(), SyncError> {
        Ok(self.config.save_sync_base(base)?)
    }

    /// Update the external-edit cache after this app wrote an entry on the
    /// server side of a sync, so the next reload does not mistake it for a
    /// hand edit and bump its timestamp.
    pub async fn note_entry_cache(&self, id: Uuid) -> Result<(), SyncError> {
        let vault = self.vault.lock().await;
        let Ok(entry) = vault.load(id) else {
            return Ok(());
        };
        let Some(content) = vault.read_entry_content(id)? else {
            return Ok(());
        };
        let mut cache = self.hash_cache.lock().await;
        cache.entries.insert(
            id.to_string(),
            CachedEntry {
                content_hash: sha256_hex(content.as_bytes()),
                updated: entry.updated,
            },
        );
        // Persisted in the next manifest fetch, not once per received entry.
        self.mark_maintenance_dirty();
        Ok(())
    }

    pub async fn forget_entry_cache(&self, id: Uuid) -> Result<(), SyncError> {
        let mut cache = self.hash_cache.lock().await;
        cache.entries.remove(&id.to_string());
        self.mark_maintenance_dirty();
        Ok(())
    }
}

pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn normalize_addr(value: &str) -> Result<String, SyncError> {
    let value = value
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if value.is_empty() {
        return Err(SyncError::Invalid("Enter an address like 192.168.1.5:47830".into()));
    }
    let with_port = if value.contains(':') {
        value.to_string()
    } else {
        format!("{value}:47830")
    };
    with_port
        .parse::<std::net::SocketAddr>()
        .map(|address| address.to_string())
        .map_err(|_| SyncError::Invalid("Address must be host:port".into()))
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right) {
        difference |= a ^ b;
    }
    difference == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: Uuid, updated: DateTime<Utc>, device: &str, hash: &str) -> ManifestEntry {
        ManifestEntry {
            id,
            updated,
            modified_by: device.into(),
            content_hash: hash.into(),
            cover_hash: None,
        }
    }

    #[test]
    fn version_order_is_total() {
        let base = Utc::now();
        let a = Version::entry(&entry(Uuid::new_v4(), base, "a", "hash-a"));
        let b = Version::entry(&entry(Uuid::new_v4(), base, "b", "hash-b"));
        assert!(b > a);
        let later = Version::entry(&entry(Uuid::new_v4(), base + chrono::Duration::milliseconds(1), "a", "hash"));
        assert!(later > b);
        let tombstone = Version::tombstone(&Tombstone {
            id: Uuid::new_v4(),
            deleted_at: base,
            device_id: "a".into(),
        });
        assert!(tombstone > a);
    }

    #[test]
    fn diff_pulls_newer_and_pushes_only_newer() {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let local = Manifest {
            protocol: 1,
            device_id: "local".into(),
            device_name: "Local".into(),
            generated_at: now,
            entries: vec![entry(id, now, "local", "new")],
            tombstones: vec![],
            covers: vec![],
        };
        let remote = Manifest {
            protocol: 1,
            device_id: "remote".into(),
            device_name: "Remote".into(),
            generated_at: now,
            entries: vec![entry(id, now - chrono::Duration::minutes(1), "remote", "old")],
            tombstones: vec![],
            covers: vec![],
        };
        let diff = diff(&local, &remote);
        assert_eq!(diff.push_entries.len(), 1);
        assert!(diff.pull_entries.is_empty());
    }

    #[test]
    fn tombstone_beats_older_entry() {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let local = Manifest {
            protocol: 1,
            device_id: "local".into(),
            device_name: "Local".into(),
            generated_at: now,
            entries: vec![entry(id, now - chrono::Duration::minutes(2), "local", "old")],
            tombstones: vec![Tombstone {
                id,
                deleted_at: now,
                device_id: "local".into(),
            }],
            covers: vec![],
        };
        let remote = Manifest {
            protocol: 1,
            device_id: "remote".into(),
            device_name: "Remote".into(),
            generated_at: now,
            entries: vec![entry(id, now - chrono::Duration::minutes(1), "remote", "still-older")],
            tombstones: vec![],
            covers: vec![],
        };
        let diff = diff(&local, &remote);
        assert_eq!(diff.push_tombstones.len(), 1);
        assert!(diff.push_entries.is_empty());
    }
}
