pub mod codec;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::model::{Entry, EntryDraft, ModelError, Status, thumb_path_for};
use codec::CodecError;

const MARKER_FILE: &str = ".watchlist/vault.json";
const TOMBSTONE_FILE: &str = ".watchlist/tombstones.json";
const JOURNAL_FILE: &str = ".watchlist/import-journal.json";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashEntry {
    pub id: Uuid,
    pub title: String,
    pub deleted_at: DateTime<Utc>,
}

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("markdown error: {0}")]
    Codec(#[from] CodecError),
    #[error("entry model error: {0}")]
    Model(#[from] ModelError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("yaml error: {0}")]
    Yaml(String),
    #[error("vault uses newer format version {0}")]
    NewerFormat(u32),
    #[error("entry not found: {0}")]
    NotFound(Uuid),
    #[error("invalid vault: {0}")]
    Invalid(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultMarker {
    pub format_version: u32,
    pub app: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tombstone {
    pub id: Uuid,
    pub deleted_at: DateTime<Utc>,
    pub device_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct TombstoneFile {
    #[serde(default)]
    tombstones: Vec<Tombstone>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum JournalState {
    Applying,
    Committed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportJournal {
    state: JournalState,
    ids: Vec<Uuid>,
    started_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultIssue {
    pub path: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInspection {
    pub path: String,
    pub exists: bool,
    pub has_marker: bool,
    pub format_version: Option<u32>,
    pub entry_count: usize,
    pub is_empty: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedEntry {
    pub content_hash: String,
    pub updated: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HashCache {
    #[serde(default)]
    pub entries: BTreeMap<String, CachedEntry>,
}

#[derive(Clone, Debug)]
pub struct ScanResult {
    pub entries: Vec<Entry>,
    pub issues: Vec<VaultIssue>,
    pub hashes: HashMap<Uuid, String>,
    pub paths: HashMap<Uuid, PathBuf>,
}

#[derive(Clone, Debug)]
struct ParsedFile {
    path: PathBuf,
    entry: Entry,
    hash: String,
}

#[derive(Clone, Debug)]
pub struct Vault {
    root: PathBuf,
    device_id: String,
}

impl Vault {
    pub fn open(root: PathBuf, device_id: String) -> Result<Vault, VaultError> {
        fs::create_dir_all(root.join("entries"))?;
        fs::create_dir_all(root.join("covers"))?;
        fs::create_dir_all(root.join(".watchlist"))?;
        fs::create_dir_all(root.join("conflicts"))?;

        let marker_path = root.join(MARKER_FILE);
        if marker_path.exists() {
            let content = fs::read_to_string(&marker_path)?;
            let marker: VaultMarker = serde_json::from_str(&content)
                .map_err(|error| VaultError::Invalid(format!("invalid vault marker: {error}")))?;
            if marker.format_version > 1 {
                return Err(VaultError::NewerFormat(marker.format_version));
            }
        } else {
            let marker = VaultMarker {
                format_version: 1,
                app: "watchlist".into(),
                created_at: Utc::now(),
            };
            atomic_write(
                &marker_path,
                serde_json::to_vec_pretty(&marker).map_err(VaultError::Json)?,
            )?;
        }

        let vault = Vault { root, device_id };
        vault.recover_import_journal()?;
        if !vault.root.join("index.md").exists() {
            vault.rewrite_index()?;
        }
        Ok(vault)
    }

    pub fn inspect(path: &Path) -> VaultInspection {
        let marker = fs::read_to_string(path.join(MARKER_FILE))
            .ok()
            .and_then(|content| serde_json::from_str::<VaultMarker>(&content).ok());
        let entry_count = fs::read_dir(path.join("entries"))
            .map(|read_dir| {
                read_dir
                    .flatten()
                    .filter(|entry| {
                        entry
                            .path()
                            .extension()
                            .is_some_and(|extension| extension == "md")
                    })
                    .count()
            })
            .unwrap_or(0);
        let is_empty = fs::read_dir(path)
            .map(|mut read_dir| read_dir.next().is_none())
            .unwrap_or(true);
        VaultInspection {
            path: path.display().to_string(),
            exists: path.exists(),
            has_marker: marker.is_some(),
            format_version: marker.map(|marker| marker.format_version),
            entry_count,
            is_empty,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn entries_dir(&self) -> PathBuf {
        self.root.join("entries")
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.root.join("covers")
    }

    pub fn meta_dir(&self) -> PathBuf {
        self.root.join(".watchlist")
    }

    pub fn conflicts_dir(&self) -> PathBuf {
        self.root.join("conflicts")
    }

    /// Filenames that start with this entry id. Cheap directory listing only.
    fn prefix_matches(&self, id: Uuid) -> Result<Vec<PathBuf>, VaultError> {
        let dir = self.entries_dir();
        fs::create_dir_all(&dir)?;
        let prefix = id.to_string();
        let mut matches = Vec::new();
        for item in fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            if !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            {
                continue;
            }
            let name = item.file_name();
            let name = name.to_string_lossy();
            if name.len() >= 36 && name[..36].eq_ignore_ascii_case(&prefix) {
                matches.push(path);
            }
        }
        Ok(matches)
    }

    /// The file for an entry, without parsing the vault. Falls back to a full
    /// scan for mismatched filenames or duplicate ids.
    pub fn find_entry_path(&self, id: Uuid) -> Result<Option<PathBuf>, VaultError> {
        let mut matches = self.prefix_matches(id)?;
        if matches.len() == 1 {
            return Ok(matches.pop());
        }
        Ok(self.scan()?.paths.get(&id).cloned())
    }

    /// Like `find_entry_path`, but never scans. Used by sync, where a missing
    /// match means the entry is new; a hand-renamed file is resolved on the
    /// next full scan instead of costing a scan per received entry.
    fn find_entry_path_fast(&self, id: Uuid) -> Result<Option<PathBuf>, VaultError> {
        let mut matches = self.prefix_matches(id)?;
        if matches.len() == 1 {
            Ok(matches.pop())
        } else {
            Ok(None)
        }
    }

    /// Loads one entry without parsing the whole vault.
    pub fn load_fast(&self, id: Uuid) -> Result<Option<Entry>, VaultError> {
        let Some(path) = self.find_entry_path_fast(id)? else {
            return Ok(None);
        };
        let content = fs::read_to_string(path)?;
        Ok(Some(codec::parse(&content)?.entry))
    }

    pub fn scan(&self) -> Result<ScanResult, VaultError> {
        let entries_dir = self.entries_dir();
        fs::create_dir_all(&entries_dir)?;
        let mut files = Vec::new();
        let mut issues = Vec::new();

        let mut paths: Vec<PathBuf> = fs::read_dir(&entries_dir)?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            })
            .collect();
        paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        for path in paths {
            let content = match fs::read_to_string(&path) {
                Ok(content) => content,
                Err(error) => {
                    issues.push(issue(&path, format!("cannot read file: {error}")));
                    continue;
                }
            };
            let hash = sha256_hex(content.as_bytes());
            let parsed = match codec::parse(&content) {
                Ok(parsed) => parsed,
                Err(error) => {
                    issues.push(issue(&path, error.to_string()));
                    continue;
                }
            };

            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default();
            let id_string = parsed.entry.id.to_string();
            let filename_matches = stem
                .get(..36)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&id_string));
            if !filename_matches {
                issues.push(issue(
                    &path,
                    format!(
                        "filename does not start with the entry id {id_string}; it loads by frontmatter id and will be renamed on the next save"
                    ),
                ));
            }

            files.push(ParsedFile {
                path,
                entry: parsed.entry,
                hash,
            });
        }

        let mut grouped: BTreeMap<Uuid, Vec<ParsedFile>> = BTreeMap::new();
        for file in files {
            grouped.entry(file.entry.id).or_default().push(file);
        }

        let mut entries = Vec::new();
        let mut hashes = HashMap::new();
        let mut path_map = HashMap::new();

        for (id, mut candidates) in grouped {
            candidates.sort_by(|left, right| {
                left.entry
                    .version()
                    .cmp(&right.entry.version())
                    .then_with(|| left.hash.cmp(&right.hash))
            });
            let chosen = candidates.pop().expect("group is non-empty");
            for duplicate in &candidates {
                issues.push(issue(
                    &duplicate.path,
                    format!(
                        "Duplicate entry id {id}; kept {}",
                        chosen.path.display()
                    ),
                ));
            }
            hashes.insert(id, chosen.hash);
            path_map.insert(id, chosen.path);
            entries.push(chosen.entry);
        }

        entries.sort_by(|left, right| left.title.to_lowercase().cmp(&right.title.to_lowercase()));

        Ok(ScanResult {
            entries,
            issues,
            hashes,
            paths: path_map,
        })
    }

    pub fn load(&self, id: Uuid) -> Result<Entry, VaultError> {
        let Some(path) = self.find_entry_path(id)? else {
            return Err(VaultError::NotFound(id));
        };
        let content = fs::read_to_string(path)?;
        Ok(codec::parse(&content)?.entry)
    }

    pub fn create(
        &self,
        draft: EntryDraft,
        device_id: &str,
    ) -> Result<Entry, VaultError> {
        let now = Utc::now();
        let mut entry = Entry::from_draft(draft, Uuid::new_v4(), now, device_id)?;
        self.save_new_unindexed(&mut entry)?;
        self.rewrite_index()?;
        Ok(entry)
    }

    /// Writes an entry with a brand-new id without scanning or rebuilding the
    /// index. Bulk callers must call `rewrite_index` once when done.
    pub fn save_new_unindexed(&self, entry: &mut Entry) -> Result<(), VaultError> {
        entry.normalize();
        entry.validate()?;
        let desired = self.entries_dir().join(file_name(entry));
        atomic_write(&desired, codec::write(entry, &[]).into_bytes())
    }

    pub fn save(&self, entry: &mut Entry) -> Result<(), VaultError> {
        self.save_inner(entry, true)
    }

    /// Same as `save` but leaves index.md for the caller to rebuild once
    /// after a batch.
    pub fn save_unindexed(&self, entry: &mut Entry) -> Result<(), VaultError> {
        self.save_inner(entry, false)
    }

    fn save_inner(&self, entry: &mut Entry, rewrite_index: bool) -> Result<(), VaultError> {
        entry.normalize();
        entry.validate()?;

        let existing = self.find_entry_path(entry.id)?;
        let desired = self.entries_dir().join(file_name(entry));

        let mut old_cover = None;
        let unknown = if let Some(path) = &existing {
            let content = fs::read_to_string(path)?;
            let parsed = codec::parse(&content)?;
            old_cover = parsed.entry.cover;
            parsed.unknown
        } else {
            Vec::new()
        };

        let content = codec::write(entry, &unknown);
        atomic_write(&desired, content.into_bytes())?;
        if let Some(path) = existing
            && path != desired
        {
            let _ = fs::remove_file(path);
        }
        if rewrite_index {
            self.rewrite_index()?;
        }
        if old_cover != entry.cover {
            let _ = self.cleanup_covers();
        }
        Ok(())
    }

    pub fn store_raw_entry(&self, content: &str) -> Result<Entry, VaultError> {
        let entry = self.store_raw_entry_unindexed(content)?;
        self.rewrite_index()?;
        Ok(entry)
    }

    /// Stores a received entry without rebuilding index.md; sync batches the
    /// index write once at the end. Never scans: an unmatched id is new.
    pub fn store_raw_entry_unindexed(&self, content: &str) -> Result<Entry, VaultError> {
        let parsed = codec::parse(content)?;
        let entry = parsed.entry;
        let existing = self.find_entry_path_fast(entry.id)?;
        let desired = self.entries_dir().join(file_name(&entry));
        atomic_write(&desired, content.as_bytes().to_vec())?;
        if let Some(path) = existing
            && path != desired
        {
            let _ = fs::remove_file(path);
        }
        Ok(entry)
    }

    pub fn read_entry_content(&self, id: Uuid) -> Result<Option<String>, VaultError> {
        let Some(path) = self.find_entry_path(id)? else {
            return Ok(None);
        };
        Ok(Some(fs::read_to_string(path)?))
    }

    pub fn delete(&self, id: Uuid) -> Result<(), VaultError> {
        if !self.remove_entry_file(id)? {
            return Err(VaultError::NotFound(id));
        }
        self.put_tombstone(Tombstone {
            id,
            deleted_at: Utc::now(),
            device_id: self.device_id.clone(),
        })?;
        let _ = self.cleanup_covers();
        self.rewrite_index()?;
        Ok(())
    }

    /// Puts a deleted entry's Markdown back with a fresh timestamp, so the
    /// restore wins over the deletion tombstone locally and on peers.
    pub fn restore_entry(&self, content: &str) -> Result<Entry, VaultError> {
        let parsed = codec::parse(content)?;
        let mut entry = parsed.entry;
        entry.touch(Utc::now(), &self.device_id);
        let rendered = codec::write(&entry, &parsed.unknown);
        self.store_raw_entry(&rendered)?;
        self.remove_tombstone(entry.id)?;
        let _ = self.purge_trash(entry.id);
        Ok(entry)
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.meta_dir().join("trash")
    }

    /// Keeps a local copy of a deleted entry. Trash is not synced; the synced
    /// record of a delete stays the tombstone.
    pub fn trash_entry(&self, content: &str) -> Result<TrashEntry, VaultError> {
        let parsed = codec::parse(content)?;
        let path = self.trash_dir().join(format!("{}.md", parsed.entry.id));
        fs::create_dir_all(self.trash_dir())?;
        atomic_write(&path, content.as_bytes().to_vec())?;
        Ok(TrashEntry {
            id: parsed.entry.id,
            title: parsed.entry.title,
            deleted_at: Utc::now(),
        })
    }

    pub fn list_trash(&self) -> Result<Vec<TrashEntry>, VaultError> {
        let dir = self.trash_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        for item in fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            if !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(parsed) = codec::parse(&content) else {
                continue;
            };
            let deleted_at = item
                .metadata()
                .and_then(|metadata| metadata.modified())
                .map(DateTime::<Utc>::from)
                .unwrap_or_else(|_| Utc::now());
            entries.push(TrashEntry {
                id: parsed.entry.id,
                title: parsed.entry.title,
                deleted_at,
            });
        }
        entries.sort_by(|left, right| right.deleted_at.cmp(&left.deleted_at));
        Ok(entries)
    }

    pub fn restore_trash(&self, id: Uuid) -> Result<Entry, VaultError> {
        let path = self.trash_dir().join(format!("{id}.md"));
        let content = fs::read_to_string(path)?;
        self.restore_entry(&content)
    }

    pub fn purge_trash(&self, id: Uuid) -> Result<(), VaultError> {
        let path = self.trash_dir().join(format!("{id}.md"));
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn purge_trash_before(&self, cutoff: DateTime<Utc>) -> Result<usize, VaultError> {
        let dir = self.trash_dir();
        if !dir.exists() {
            return Ok(0);
        }
        let mut removed = 0;
        for item in fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            if !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            {
                continue;
            }
            let modified = item
                .metadata()
                .and_then(|metadata| metadata.modified())
                .map(DateTime::<Utc>::from)
                .ok();
            if modified.is_some_and(|at| at < cutoff) {
                fs::remove_file(path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn empty_trash(&self) -> Result<usize, VaultError> {
        let dir = self.trash_dir();
        if !dir.exists() {
            return Ok(0);
        }
        let mut removed = 0;
        for item in fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            {
                fs::remove_file(path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn remove_entry_file(&self, id: Uuid) -> Result<bool, VaultError> {
        let Some(path) = self.find_entry_path(id)? else {
            return Ok(false);
        };
        fs::remove_file(path)?;
        Ok(true)
    }

    pub fn tombstones(&self) -> Result<Vec<Tombstone>, VaultError> {
        let path = self.root.join(TOMBSTONE_FILE);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let content = fs::read_to_string(path)?;
        let file: TombstoneFile = serde_json::from_str(&content)?;
        Ok(file.tombstones)
    }

    pub fn put_tombstone(&self, tombstone: Tombstone) -> Result<(), VaultError> {
        let mut tombstones = self.tombstones()?;
        if let Some(existing) = tombstones.iter_mut().find(|item| item.id == tombstone.id) {
            if (tombstone.deleted_at, &tombstone.device_id)
                > (existing.deleted_at, &existing.device_id)
            {
                *existing = tombstone;
            }
        } else {
            tombstones.push(tombstone);
        }
        tombstones.sort_by(|a, b| a.id.cmp(&b.id));
        let file = TombstoneFile { tombstones };
        atomic_write(
            &self.root.join(TOMBSTONE_FILE),
            serde_json::to_vec_pretty(&file)?,
        )
    }

    pub fn remove_tombstone(&self, id: Uuid) -> Result<(), VaultError> {
        let mut tombstones = self.tombstones()?;
        let before = tombstones.len();
        tombstones.retain(|tombstone| tombstone.id != id);
        if tombstones.len() != before {
            let file = TombstoneFile { tombstones };
            atomic_write(
                &self.root.join(TOMBSTONE_FILE),
                serde_json::to_vec_pretty(&file)?,
            )?;
        }
        Ok(())
    }

    pub fn begin_import(&self, ids: Vec<Uuid>) -> Result<(), VaultError> {
        let journal = ImportJournal {
            state: JournalState::Applying,
            ids,
            started_at: Utc::now(),
        };
        atomic_write(
            &self.root.join(JOURNAL_FILE),
            serde_json::to_vec_pretty(&journal)?,
        )
    }

    pub fn abort_import(&self) -> Result<(), VaultError> {
        let path = self.root.join(JOURNAL_FILE);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn commit_import(&self) -> Result<(), VaultError> {
        let path = self.root.join(JOURNAL_FILE);
        if !path.exists() {
            return Ok(());
        }
        let content = fs::read_to_string(&path)?;
        let mut journal: ImportJournal = serde_json::from_str(&content)?;
        journal.state = JournalState::Committed;
        atomic_write(&path, serde_json::to_vec_pretty(&journal)?)?;
        fs::remove_file(&path)?;
        Ok(())
    }

    pub fn recover_import_journal(&self) -> Result<(), VaultError> {
        let path = self.root.join(JOURNAL_FILE);
        if !path.exists() {
            return Ok(());
        }
        let content = fs::read_to_string(&path)?;
        let journal: ImportJournal = serde_json::from_str(&content)
            .map_err(|error| VaultError::Invalid(format!("invalid import journal: {error}")))?;
        if journal.state == JournalState::Applying {
            for id in journal.ids {
                let _ = self.remove_entry_file(id);
            }
            let _ = self.cleanup_covers();
        }
        fs::remove_file(&path)?;
        self.rewrite_index()?;
        Ok(())
    }

    pub fn refresh_external_edits(
        &self,
        cache: &mut HashCache,
    ) -> Result<Vec<Uuid>, VaultError> {
        let scan = self.scan()?;
        let mut edited = Vec::new();
        let mut seen = HashSet::new();

        for entry in scan.entries {
            let Some(hash) = scan.hashes.get(&entry.id).cloned() else {
                continue;
            };
            let key = entry.id.to_string();
            seen.insert(key.clone());
            match cache.entries.get(&key) {
                Some(cached) if cached.content_hash != hash => {
                    if entry.updated <= cached.updated {
                        let mut edited_entry = entry.clone();
                        let now = Utc::now();
                        let at = if now > cached.updated {
                            now
                        } else {
                            cached.updated + chrono::Duration::milliseconds(1)
                        };
                        edited_entry.touch(at, &self.device_id);
                        self.save(&mut edited_entry)?;
                        if let Ok(Some(content)) = self.read_entry_content(entry.id) {
                            cache.entries.insert(
                                key,
                                CachedEntry {
                                    content_hash: sha256_hex(content.as_bytes()),
                                    updated: edited_entry.updated,
                                },
                            );
                            edited.push(entry.id);
                        }
                    } else {
                        cache.entries.insert(
                            key,
                            CachedEntry {
                                content_hash: hash,
                                updated: entry.updated,
                            },
                        );
                    }
                }
                Some(_) => {}
                None => {
                    cache.entries.insert(
                        key,
                        CachedEntry {
                            content_hash: hash,
                            updated: entry.updated,
                        },
                    );
                }
            }
        }

        cache.entries.retain(|key, _| seen.contains(key));
        Ok(edited)
    }

    pub fn cover_rel_path(hash: &str, thumb: bool) -> Result<String, VaultError> {
        validate_hash(hash)?;
        Ok(format!(
            "covers/{}/{}{}.jpg",
            &hash[..2],
            hash,
            if thumb { ".t" } else { "" }
        ))
    }

    pub fn cover_abs_path(&self, hash: &str, thumb: bool) -> Result<PathBuf, VaultError> {
        let relative = Self::cover_rel_path(hash, thumb)?;
        Ok(self.root.join(relative))
    }

    pub fn read_cover(&self, hash: &str, thumb: bool) -> Result<Vec<u8>, VaultError> {
        fs::read(self.cover_abs_path(hash, thumb)?).map_err(VaultError::Io)
    }

    pub fn write_cover(&self, hash: &str, main: &[u8], thumb: Option<&[u8]>) -> Result<String, VaultError> {
        validate_hash(hash)?;
        if sha256_hex(main) != hash {
            return Err(VaultError::Invalid("cover hash does not match its bytes".into()));
        }
        let main_path = self.cover_abs_path(hash, false)?;
        atomic_write(&main_path, main.to_vec())?;
        if let Some(thumb) = thumb {
            let thumb_path = self.cover_abs_path(hash, true)?;
            atomic_write(&thumb_path, thumb.to_vec())?;
        }
        Self::cover_rel_path(hash, false)
    }

    pub fn write_cover_main(&self, hash: &str, main: &[u8]) -> Result<String, VaultError> {
        self.write_cover(hash, main, None)
    }

    pub fn cleanup_covers(&self) -> Result<usize, VaultError> {
        let scan = self.scan()?;
        let mut referenced = HashSet::new();
        for entry in &scan.entries {
            if let Some(cover) = &entry.cover {
                referenced.insert(cover.clone());
                referenced.insert(thumb_path_for(cover));
            }
        }

        let mut removed = 0;
        let covers = self.covers_dir();
        if !covers.exists() {
            return Ok(0);
        }
        let mut files = Vec::new();
        collect_files(&covers, &mut files)?;
        for path in files {
            let relative = path
                .strip_prefix(&self.root)
                .map_err(|_| VaultError::Invalid("cover outside vault".into()))?
                .to_string_lossy()
                .replace('\\', "/");
            if !referenced.contains(&relative) {
                fs::remove_file(&path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn rewrite_index(&self) -> Result<(), VaultError> {
        let scan = self.scan()?;
        self.write_index(&scan.entries)
    }

    pub fn write_index(&self, entries: &[Entry]) -> Result<(), VaultError> {
        atomic_write(
            &self.root.join("index.md"),
            self.index_markdown(entries).into_bytes(),
        )
    }

    pub fn index_markdown(&self, entries: &[Entry]) -> String {
        let stats = crate::model::Stats::from_entries(entries);
        let mut out = String::new();
        out.push_str("# Watchlist\n\n");
        out.push_str(&format!(
            "_Generated {} — do not edit; the app rewrites this file._\n\n",
            Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
        ));
        out.push_str(&format!(
            "**{} entries** · {} planned · {} in progress · {} completed · {} dropped · {} favourites",
            stats.total,
            stats.planned,
            stats.in_progress,
            stats.completed,
            stats.dropped,
            stats.favorites
        ));
        if let Some(average) = stats.average_rating {
            out.push_str(&format!(" · {average:.1} average"));
        }
        out.push_str("\n\n");

        for status in Status::ALL {
            let mut group: Vec<&Entry> = entries
                .iter()
                .filter(|entry| entry.status == status)
                .collect();
            if group.is_empty() {
                continue;
            }
            group.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
            out.push_str(&format!("## {}\n\n", status.label()));
            out.push_str("| Title | Kind | Category | Rating | Progress |\n");
            out.push_str("| --- | --- | --- | --- | --- |\n");
            for entry in group {
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    escape_table(&entry.title),
                    escape_table(&entry.kind),
                    escape_table(&entry.category),
                    entry
                        .rating
                        .map(|rating| rating.to_string())
                        .unwrap_or_else(|| "—".into()),
                    entry.progress_label().unwrap_or_else(|| "—".into())
                ));
            }
            out.push('\n');
        }

        out
    }

    pub fn write_conflict_copy(&self, entry_id: Uuid, content: &str, peer: &str) -> Result<PathBuf, VaultError> {
        let directory = self.conflicts_dir();
        fs::create_dir_all(&directory)?;
        let safe_peer = peer
            .chars()
            .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
            .collect::<String>();
        let name = format!(
            "{}-{}-from-{}.md",
            Utc::now().format("%Y-%m-%dT%H-%M-%S"),
            entry_id,
            if safe_peer.is_empty() { "peer" } else { &safe_peer }
        );
        let path = directory.join(name);
        atomic_write(&path, content.as_bytes().to_vec())?;
        Ok(path)
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("index.md")
    }

    pub fn index_exists(&self) -> bool {
        self.index_path().exists()
    }
}

fn issue(path: &Path, message: impl Into<String>) -> VaultIssue {
    VaultIssue {
        path: path.display().to_string(),
        message: message.into(),
    }
}

fn file_name(entry: &Entry) -> String {
    format!("{}-{}.md", entry.id, slugify(&entry.title))
}

fn slugify(title: &str) -> String {
    let mut output = String::new();
    let mut last_dash = false;
    for character in title.nfkd() {
        if unicode_normalization::char::is_combining_mark(character) {
            continue;
        }
        if character.is_alphanumeric() {
            for lowercase in character.to_lowercase() {
                output.push(lowercase);
            }
            last_dash = false;
        } else if !last_dash && !output.is_empty() {
            output.push('-');
            last_dash = true;
        }
        if output.len() >= 60 {
            break;
        }
    }
    let output = output.trim_matches('-');
    if output.is_empty() {
        "entry".into()
    } else {
        output.chars().take(60).collect::<String>().trim_matches('-').to_string()
    }
}

fn escape_table(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

pub fn validate_hash(hash: &str) -> Result<(), VaultError> {
    if hash.len() == 64 && hash.chars().all(|character| character.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(VaultError::Invalid("invalid cover hash".into()))
    }
}

fn atomic_write(path: &Path, bytes: Vec<u8>) -> Result<(), VaultError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temp = NamedTempFile::new_in(
        path.parent()
            .ok_or_else(|| VaultError::Invalid("target has no parent".into()))?,
    )?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| VaultError::Io(error.error))?;
    Ok(())
}

fn collect_files(directory: &Path, output: &mut Vec<PathBuf>) -> Result<(), VaultError> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, output)?;
        } else {
            output.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_stable_and_safe() {
        assert_eq!(slugify("The Matrix"), "the-matrix");
        assert_eq!(slugify("Amélie & the  Café"), "amelie-the-cafe");
        assert_eq!(slugify("!!!"), "entry");
        assert!(slugify(&"x".repeat(100)).len() <= 60);
    }

    #[test]
    fn hashes_are_validated() {
        assert!(validate_hash(&"a".repeat(64)).is_ok());
        assert!(validate_hash("../oops").is_err());
    }
}
