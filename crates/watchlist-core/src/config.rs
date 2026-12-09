//! App-level configuration: device identity, settings, paired peers, sync bases and log.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::vault::HashCache;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub addr: Option<String>,
    pub token: String,
    pub paired_at: DateTime<Utc>,
    pub last_sync: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub amoled: bool,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_view")]
    pub default_view: String,
    #[serde(default = "default_sort")]
    pub default_sort: String,
    #[serde(default = "default_category_filter")]
    pub default_category_filter: String,
    #[serde(default = "default_true")]
    pub confirm_delete: bool,
    #[serde(default = "default_true")]
    pub auto_fetch_covers: bool,
    #[serde(default = "default_true")]
    pub auto_sync: bool,
    #[serde(default)]
    pub vault_path: Option<String>,
    /// 0 keeps deleted copies forever.
    #[serde(default)]
    pub trash_retention_days: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            amoled: false,
            accent: default_accent(),
            default_view: default_view(),
            default_sort: default_sort(),
            default_category_filter: "all".into(),
            confirm_delete: true,
            auto_fetch_covers: true,
            auto_sync: true,
            vault_path: None,
            trash_retention_days: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncBase {
    pub peer_id: String,
    pub entries: BTreeMap<String, String>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncLogEntry {
    pub at: DateTime<Utc>,
    pub peer_id: String,
    pub peer_name: String,
    pub pulled: usize,
    pub pushed: usize,
    pub deleted: usize,
    pub conflicts: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ConfigStore {
    root: PathBuf,
}

impl ConfigStore {
    pub fn new(root: PathBuf) -> Result<Self, ConfigError> {
        fs::create_dir_all(root.join("sync-state"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn device_path(&self) -> PathBuf {
        self.root.join("device.json")
    }

    pub fn peers_path(&self) -> PathBuf {
        self.root.join("peers.json")
    }

    pub fn hash_cache_path(&self, vault_root: &Path) -> PathBuf {
        let key = crate::covers::image::sha256_hex(vault_root.to_string_lossy().as_bytes());
        self.root.join(format!("vault-cache-{}.json", &key[..16]))
    }

    fn base_path(&self, peer_id: &str) -> PathBuf {
        let safe: String = peer_id
            .chars()
            .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
            .collect();
        self.root
            .join("sync-state")
            .join(format!("{}.json", if safe.is_empty() { "peer" } else { &safe }))
    }

    pub fn load_settings(&self) -> Result<Settings, ConfigError> {
        Ok(self.read_json(&self.settings_path())?.unwrap_or_default())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), ConfigError> {
        self.write_json(&self.settings_path(), settings)
    }

    pub fn load_device(&self, default_name: &str) -> Result<Device, ConfigError> {
        if let Some(device) = self.read_json::<Device>(&self.device_path())? {
            return Ok(device);
        }
        let device = Device {
            id: Uuid::new_v4().to_string(),
            name: if default_name.trim().is_empty() {
                "Watchlist device".into()
            } else {
                default_name.trim().to_string()
            },
        };
        self.save_device(&device)?;
        Ok(device)
    }

    pub fn save_device(&self, device: &Device) -> Result<(), ConfigError> {
        self.write_json(&self.device_path(), device)
    }

    pub fn load_peers(&self) -> Result<Vec<Peer>, ConfigError> {
        Ok(self.read_json::<Vec<Peer>>(&self.peers_path())?.unwrap_or_default())
    }

    pub fn save_peers(&self, peers: &[Peer]) -> Result<(), ConfigError> {
        self.write_json(&self.peers_path(), peers)
    }

    pub fn load_sync_base(&self, peer_id: &str) -> Result<SyncBase, ConfigError> {
        Ok(self
            .read_json::<SyncBase>(&self.base_path(peer_id))?
            .unwrap_or_else(|| SyncBase {
                peer_id: peer_id.to_string(),
                ..SyncBase::default()
            }))
    }

    pub fn save_sync_base(&self, base: &SyncBase) -> Result<(), ConfigError> {
        self.write_json(&self.base_path(&base.peer_id), base)
    }

    pub fn append_sync_log(&self, entry: &SyncLogEntry) -> Result<(), ConfigError> {
        let path = self.root.join("sync-log.jsonl");
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        serde_json::to_writer(&mut file, entry)?;
        file.write_all(b"\n")?;
        Ok(())
    }

    pub fn read_sync_log(&self, limit: usize) -> Result<Vec<SyncLogEntry>, ConfigError> {
        let path = self.root.join("sync-log.jsonl");
        if !path.exists() {
            return Ok(Vec::new());
        }
        let content = fs::read_to_string(path)?;
        let mut entries: Vec<SyncLogEntry> = content
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        if entries.len() > limit {
            entries = entries.split_off(entries.len() - limit);
        }
        entries.reverse();
        Ok(entries)
    }

    pub fn load_hash_cache(&self, vault_root: &Path) -> Result<HashCache, ConfigError> {
        Ok(self
            .read_json::<HashCache>(&self.hash_cache_path(vault_root))?
            .unwrap_or_default())
    }

    pub fn save_hash_cache(
        &self,
        vault_root: &Path,
        cache: &HashCache,
    ) -> Result<(), ConfigError> {
        self.write_json(&self.hash_cache_path(vault_root), cache)
    }

    fn read_json<T: DeserializeOwned>(&self, path: &Path) -> Result<Option<T>, ConfigError> {
        if !path.exists() {
            return Ok(None);
        }
        let content = fs::read_to_string(path)?;
        Ok(Some(serde_json::from_str(&content)?))
    }

    fn write_json<T: Serialize + ?Sized>(&self, path: &Path, value: &T) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_write(path, serde_json::to_vec_pretty(value)?)
    }
}

fn atomic_write(path: &Path, bytes: Vec<u8>) -> Result<(), ConfigError> {
    let parent = path
        .parent()
        .ok_or_else(|| ConfigError::Io(std::io::Error::other("config path has no parent")))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)
        .map_err(|error| ConfigError::Io(error.error))?;
    Ok(())
}

fn default_theme() -> String {
    "system".into()
}

fn default_accent() -> String {
    "vermilion".into()
}

fn default_view() -> String {
    "grid".into()
}

fn default_sort() -> String {
    "updated".into()
}

fn default_category_filter() -> String {
    "all".into()
}

fn default_true() -> bool {
    true
}

pub fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Watchlist device".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_device_peers_and_log_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().to_path_buf()).unwrap();
        let settings = store.load_settings().unwrap();
        assert!(settings.auto_sync);
        store.save_settings(&settings).unwrap();

        let device = store.load_device("Test device").unwrap();
        assert_eq!(device.name, "Test device");
        let reloaded = store.load_device("Other").unwrap();
        assert_eq!(reloaded.id, device.id);

        let peer = Peer {
            id: "peer-1".into(),
            name: "Phone".into(),
            addr: Some("192.168.1.5:1234".into()),
            token: "secret".into(),
            paired_at: Utc::now(),
            last_sync: None,
        };
        store.save_peers(std::slice::from_ref(&peer)).unwrap();
        assert_eq!(store.load_peers().unwrap()[0].name, "Phone");

        let mut base = store.load_sync_base("peer-1").unwrap();
        base.entries.insert("id".into(), "hash".into());
        store.save_sync_base(&base).unwrap();
        assert_eq!(
            store.load_sync_base("peer-1").unwrap().entries["id"],
            "hash"
        );

        store
            .append_sync_log(&SyncLogEntry {
                at: Utc::now(),
                peer_id: "peer-1".into(),
                peer_name: "Phone".into(),
                pulled: 1,
                pushed: 2,
                deleted: 0,
                conflicts: 0,
                error: None,
            })
            .unwrap();
        assert_eq!(store.read_sync_log(10).unwrap()[0].pushed, 2);
    }
}
