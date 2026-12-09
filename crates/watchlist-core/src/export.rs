//! CSV, JSON and Markdown vault exports.

use std::fs;
use std::path::Path;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::model::Entry;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("target folder cannot be inside the vault")]
    TargetInsideVault,
    #[error("vault error: {0}")]
    Vault(#[from] crate::vault::VaultError),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyReport {
    pub entries: usize,
    pub covers: usize,
    pub files: usize,
    pub bytes: u64,
}

pub fn to_csv(entries: &[Entry]) -> Result<String, ExportError> {
    let mut writer = csv::WriterBuilder::new().from_writer(Vec::new());
    writer.write_record([
        "Title",
        "Kind",
        "Category",
        "Tags",
        "Status",
        "Rating",
        "Progress Current",
        "Progress Total",
        "Favorite",
        "Cover",
        "Cover Source",
        "Source",
        "Notes",
        "Created",
        "Updated",
        "Modified By",
        "Id",
    ])?;
    for entry in entries {
        writer.write_record([
            entry.title.as_str(),
            entry.kind.as_str(),
            entry.category.as_str(),
            &entry.tags.join("; "),
            entry.status.as_str(),
            &entry.rating.map(|rating| rating.to_string()).unwrap_or_default(),
            &entry
                .progress_current
                .map(|value| value.to_string())
                .unwrap_or_default(),
            &entry
                .progress_total
                .map(|value| value.to_string())
                .unwrap_or_default(),
            if entry.favorite { "yes" } else { "no" },
            entry.cover.as_deref().unwrap_or_default(),
            entry.cover_source.as_deref().unwrap_or_default(),
            entry.source.as_deref().unwrap_or_default(),
            entry.notes.as_str(),
            &entry.created.to_rfc3339(),
            &entry.updated.to_rfc3339(),
            entry.modified_by.as_str(),
            &entry.id.to_string(),
        ])?;
    }
    let bytes = writer.into_inner().map_err(|error| error.into_error())?;
    String::from_utf8(bytes).map_err(|error| ExportError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        error,
    )))
}

pub fn to_json(entries: &[Entry]) -> Result<String, ExportError> {
    let value = serde_json::json!({
        "app": "watchlist",
        "formatVersion": 1,
        "exportedAt": Utc::now().to_rfc3339(),
        "entries": entries,
    });
    Ok(serde_json::to_string_pretty(&value)?)
}

pub fn copy_vault(vault_root: &Path, target: &Path) -> Result<CopyReport, ExportError> {
    if target.starts_with(vault_root) {
        return Err(ExportError::TargetInsideVault);
    }
    fs::create_dir_all(target)?;
    let mut report = CopyReport {
        entries: 0,
        covers: 0,
        files: 0,
        bytes: 0,
    };
    copy_tree(vault_root, target, vault_root, &mut report)?;
    Ok(report)
}

fn copy_tree(
    source: &Path,
    target: &Path,
    vault_root: &Path,
    report: &mut CopyReport,
) -> Result<(), ExportError> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let relative = path
            .strip_prefix(vault_root)
            .map_err(|_| ExportError::Io(std::io::Error::other("path outside source")))?;
        let destination = target.join(relative);
        if path.is_dir() {
            fs::create_dir_all(&destination)?;
            copy_tree(&path, &destination, vault_root, report)?;
            continue;
        }
        fs::create_dir_all(destination.parent().unwrap_or(target))?;
        let bytes = fs::copy(&path, &destination)?;
        report.files += 1;
        report.bytes += bytes;
        if relative.starts_with("entries") {
            report.entries += 1;
        } else if relative.starts_with("covers") {
            report.covers += 1;
        }
    }
    Ok(())
}

pub fn entry_by_id(entries: &[Entry], id: Uuid) -> Option<&Entry> {
    entries.iter().find(|entry| entry.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EntryDraft;
    use crate::vault::Vault;
    use tempfile::tempdir;

    fn sample() -> (tempfile::TempDir, Vault, Entry) {
        let dir = tempdir().unwrap();
        let vault = Vault::open(dir.path().to_path_buf(), "device-export".into()).unwrap();
        let entry = vault
            .create(
                EntryDraft {
                    title: "The Matrix".into(),
                    kind: "film".into(),
                    category: "Science fiction".into(),
                    tags: vec!["cyberpunk".into()],
                    rating: Some(9),
                    notes: "A note, with a comma".into(),
                    ..EntryDraft::default()
                },
                "device-export",
            )
            .unwrap();
        (dir, vault, entry)
    }

    #[test]
    fn csv_escapes_commas() {
        let (_dir, _vault, entry) = sample();
        let csv = to_csv(&[entry]).unwrap();
        assert!(csv.contains("\"A note, with a comma\""));
        assert!(csv.contains("The Matrix"));
    }

    #[test]
    fn json_contains_entry() {
        let (_dir, _vault, entry) = sample();
        let json = to_json(&[entry]).unwrap();
        assert!(json.contains("\"The Matrix\""));
        assert!(json.contains("\"formatVersion\": 1"));
    }

    #[test]
    fn copies_vault_tree() {
        let (_dir, vault, _entry) = sample();
        let target_dir = tempfile::tempdir().unwrap();
        let target = target_dir.path().join("export");
        let report = copy_vault(vault.root(), &target).unwrap();
        assert!(report.entries >= 1);
        assert!(target.join("entries").is_dir());
        assert!(target.join("index.md").is_file());
    }
}
