use std::fs;
use std::path::PathBuf;

use chrono::{Duration, TimeZone, Utc};
use tempfile::TempDir;
use uuid::Uuid;
use watchlist_core::model::{Entry, EntryDraft, Status};
use watchlist_core::vault::{Vault, VaultError, codec};

fn temp_vault() -> (TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path().to_path_buf(), "device-test".into()).unwrap();
    (dir, vault)
}

fn draft(title: &str) -> EntryDraft {
    EntryDraft {
        title: title.into(),
        kind: "film".into(),
        category: "Science fiction".into(),
        tags: vec!["rewatch".into()],
        status: Status::Completed,
        rating: Some(9),
        progress_current: Some(1),
        progress_total: Some(1),
        favorite: true,
        source: Some("https://example.com/movie".into()),
        notes: "Still holds up.".into(),
    }
}

#[test]
fn round_trips_entry_with_unknown_keys_and_notes() {
    let id = "5f2b8f43-4b9a-4ff2-a3d5-0ac5c1f6e7a1";
    let content = format!(
        r#"---
id: {id}
title: The Matrix
kind: film
category: Science fiction
tags: [cyberpunk, rewatch]
status: completed
rating: 9
favorite: true
customKey: keep-me
created: 2026-12-05T10:30:00.000Z
updated: 2026-12-05T10:31:12.000Z
modifiedBy: device-a
---

# The Matrix

Watched with friends.
Still holds up.
"#
    );

    let parsed = codec::parse(&content).unwrap();
    assert_eq!(parsed.entry.title, "The Matrix");
    assert_eq!(parsed.entry.status, Status::Completed);
    assert_eq!(parsed.entry.rating, Some(9));
    assert_eq!(parsed.entry.notes, "Watched with friends.\nStill holds up.");
    assert!(parsed
        .unknown
        .iter()
        .any(|(key, value)| key == "customKey" && value.as_str() == Some("keep-me")));

    let rewritten = codec::write(&parsed.entry, &parsed.unknown);
    assert!(rewritten.contains("customKey: keep-me"));
    assert!(rewritten.contains("# The Matrix"));
    assert!(rewritten.contains("Still holds up."));
    let reparsed = codec::parse(&rewritten).unwrap();
    assert_eq!(reparsed.entry.notes, parsed.entry.notes);
}

#[test]
fn create_scan_save_delete_round_trip() {
    let (_dir, vault) = temp_vault();
    let mut entry = vault.create(draft("The Matrix"), "device-test").unwrap();

    assert!(vault.root().join("index.md").exists());
    assert!(vault.root().join(".watchlist").join("vault.json").exists());

    entry.notes = "A newer note.".into();
    entry.edited_by("device-test");
    vault.save(&mut entry).unwrap();

    let scan = vault.scan().unwrap();
    assert_eq!(scan.entries.len(), 1);
    assert_eq!(scan.entries[0].notes, "A newer note.");
    assert_eq!(scan.entries[0].title, "The Matrix");
    assert!(scan.hashes.contains_key(&entry.id));

    vault.delete(entry.id).unwrap();
    assert!(vault.scan().unwrap().entries.is_empty());
    assert!(vault.tombstones().unwrap().iter().any(|t| t.id == entry.id));
    assert!(!fs::read_to_string(vault.root().join("index.md"))
        .unwrap()
        .contains("The Matrix"));
}

#[test]
fn rejects_invalid_rating_and_inverted_progress() {
    let (_dir, vault) = temp_vault();
    let mut entry = vault.create(draft("Bad"), "device-test").unwrap();
    entry.rating = Some(11);
    assert!(matches!(entry.validate(), Err(watchlist_core::model::ModelError::Rating)));

    entry.rating = Some(5);
    entry.progress_current = Some(9);
    entry.progress_total = Some(3);
    assert!(matches!(
        entry.validate(),
        Err(watchlist_core::model::ModelError::Progress)
    ));
}

#[test]
fn duplicate_ids_keep_newest_and_report_the_rest() {
    let (_dir, vault) = temp_vault();
    let id = Uuid::new_v4();
    let now = Utc::now();

    let older = format!(
        "---\nid: {id}\ntitle: Older\nstatus: planned\ncreated: {}\nupdated: {}\nmodifiedBy: a\n---\n# Older\n",
        (now - Duration::hours(2)).to_rfc3339(),
        (now - Duration::hours(2)).to_rfc3339()
    );
    let newer = format!(
        "---\nid: {id}\ntitle: Newer\nstatus: completed\ncreated: {}\nupdated: {}\nmodifiedBy: b\n---\n# Newer\n",
        (now - Duration::hours(1)).to_rfc3339(),
        now.to_rfc3339()
    );

    fs::write(vault.entries_dir().join(format!("{id}-older.md")), older).unwrap();
    fs::write(vault.entries_dir().join(format!("{id}-newer.md")), newer).unwrap();

    let scan = vault.scan().unwrap();
    assert_eq!(scan.entries.len(), 1);
    assert_eq!(scan.entries[0].title, "Newer");
    assert!(scan.issues.iter().any(|issue| issue.message.contains("Duplicate")));
}

#[test]
fn filename_mismatch_loads_and_is_reported() {
    let (_dir, vault) = temp_vault();
    let id = Uuid::new_v4();
    let other = Uuid::new_v4();
    let content = format!(
        "---\nid: {id}\ntitle: Mismatch\ncreated: 2026-12-05T10:00:00.000Z\nupdated: 2026-12-05T10:00:00.000Z\n---\n# Mismatch\n"
    );
    fs::write(vault.entries_dir().join(format!("{other}-mismatch.md")), content).unwrap();

    let scan = vault.scan().unwrap();
    assert_eq!(scan.entries[0].id, id);
    assert!(scan.issues.iter().any(|issue| issue.message.contains("filename")));
}

#[test]
fn newer_vault_format_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".watchlist")).unwrap();
    fs::write(
        dir.path().join(".watchlist").join("vault.json"),
        r#"{ "app": "watchlist", "formatVersion": 99, "createdAt": "2026-12-05T10:00:00Z" }"#,
    )
    .unwrap();

    let result = Vault::open(dir.path().to_path_buf(), "device-test".into());
    assert!(matches!(result, Err(VaultError::NewerFormat(99))));
}

#[test]
fn import_journal_rolls_back_interrupted_import() {
    let (dir, vault) = temp_vault();
    let id = Uuid::new_v4();
    let entry = Entry::from_draft(
        draft("Interrupted"),
        id,
        Utc.timestamp_opt(1_800_000_000, 0).unwrap(),
        "device-test",
    )
    .unwrap();
    vault.save(&mut entry.clone()).unwrap();
    vault.begin_import(vec![id]).unwrap();
    drop(vault);

    let reopened = Vault::open(dir.path().to_path_buf(), "device-test".into()).unwrap();
    assert!(reopened.scan().unwrap().entries.is_empty());
    assert!(!reopened.root().join(".watchlist").join("import-journal.json").exists());
}

#[test]
fn external_edits_are_detected_and_stamped() {
    let (_dir, vault) = temp_vault();
    let entry = vault.create(draft("Edited by hand"), "device-test").unwrap();
    let scan = vault.scan().unwrap();
    let hash = scan.hashes[&entry.id].clone();
    let mut cache = watchlist_core::vault::HashCache::default();
    cache.entries.insert(
        entry.id.to_string(),
        watchlist_core::vault::CachedEntry {
            content_hash: hash,
            updated: entry.updated,
        },
    );

    let path = scan.paths[&entry.id].clone();
    let mut content = fs::read_to_string(&path).unwrap();
    content = content.replace("Watched with friends. Still holds up.", "A hand-written thought.");
    content = content.replace("Still holds up.", "A hand-written thought.");
    fs::write(&path, content).unwrap();

    let edited = vault.refresh_external_edits(&mut cache).unwrap();
    assert_eq!(edited, vec![entry.id]);
    let refreshed = vault.load(entry.id).unwrap();
    assert!(refreshed.notes.contains("A hand-written thought."));
    assert!(refreshed.updated >= entry.updated + Duration::milliseconds(1));
    assert!(vault.refresh_external_edits(&mut cache).unwrap().is_empty());
}

#[test]
fn mismatched_filename_is_renamed_on_save() {
    let (_dir, vault) = temp_vault();
    let id = Uuid::new_v4();
    let other = Uuid::new_v4();
    let content = format!(
        "---\nid: {id}\ntitle: Rename Me\ncreated: 2026-12-05T10:00:00.000Z\nupdated: 2026-12-05T10:00:00.000Z\n---\n# Rename Me\n"
    );
    fs::write(vault.entries_dir().join(format!("{other}-wrong.md")), content).unwrap();
    let mut entry = vault.load(id).unwrap();
    vault.save(&mut entry).unwrap();
    let names = fs::read_dir(vault.entries_dir())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    assert!(names.iter().any(|name| name.starts_with(&id.to_string()) && name.ends_with("-rename-me.md")));
    assert!(!names.iter().any(|name| name.starts_with(&other.to_string())));
}

#[test]
fn delete_can_be_restored_with_a_fresh_timestamp() {
    let (_dir, vault) = temp_vault();
    let entry = vault.create(draft("Restore Me"), "device-test").unwrap();
    let original_updated = entry.updated;
    let content = vault.read_entry_content(entry.id).unwrap().unwrap();
    vault.delete(entry.id).unwrap();
    assert!(vault.load(entry.id).is_err());
    assert!(vault.tombstones().unwrap().iter().any(|item| item.id == entry.id));

    let restored = vault.restore_entry(&content).unwrap();
    assert_eq!(restored.id, entry.id);
    assert_eq!(restored.title, "Restore Me");
    assert_eq!(restored.modified_by, "device-test");
    assert!(restored.updated > original_updated);
    assert!(vault.load(entry.id).is_ok());
    assert!(!vault.tombstones().unwrap().iter().any(|item| item.id == entry.id));
    assert!(vault.scan().unwrap().entries.iter().any(|item| item.id == entry.id));
}

#[test]
fn trash_round_trip_restores_purges_and_empties() {
    let (_dir, vault) = temp_vault();
    let entry = vault.create(draft("Trash Me"), "device-test").unwrap();
    let content = vault.read_entry_content(entry.id).unwrap().unwrap();
    vault.trash_entry(&content).unwrap();
    vault.delete(entry.id).unwrap();

    let trash = vault.list_trash().unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].id, entry.id);
    assert_eq!(trash[0].title, "Trash Me");

    let restored = vault.restore_trash(entry.id).unwrap();
    assert_eq!(restored.title, "Trash Me");
    assert!(vault.list_trash().unwrap().is_empty());
    assert!(vault.tombstones().unwrap().is_empty());
    assert!(vault.load(entry.id).is_ok());

    let purged = vault.create(draft("Purge Me"), "device-test").unwrap();
    let content = vault.read_entry_content(purged.id).unwrap().unwrap();
    vault.trash_entry(&content).unwrap();
    vault.delete(purged.id).unwrap();
    vault.purge_trash(purged.id).unwrap();
    assert!(vault.list_trash().unwrap().is_empty());

    let emptied = vault.create(draft("Empty Me"), "device-test").unwrap();
    let content = vault.read_entry_content(emptied.id).unwrap().unwrap();
    vault.trash_entry(&content).unwrap();
    vault.delete(emptied.id).unwrap();
    assert_eq!(vault.empty_trash().unwrap(), 1);
    assert!(vault.list_trash().unwrap().is_empty());
}

#[test]
fn trash_retention_purges_only_old_copies() {
    let (_dir, vault) = temp_vault();
    let old = vault.create(draft("Old Trash"), "device-test").unwrap();
    let content = vault.read_entry_content(old.id).unwrap().unwrap();
    vault.trash_entry(&content).unwrap();
    vault.delete(old.id).unwrap();

    let new = vault.create(draft("New Trash"), "device-test").unwrap();
    let content = vault.read_entry_content(new.id).unwrap().unwrap();
    vault.trash_entry(&content).unwrap();
    vault.delete(new.id).unwrap();

    let old_path = vault.trash_dir().join(format!("{}.md", old.id));
    let file = std::fs::File::options().write(true).open(&old_path).unwrap();
    file.set_modified(
        std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 24 * 60 * 60),
    )
    .unwrap();

    let removed = vault
        .purge_trash_before(Utc::now() - Duration::days(30))
        .unwrap();
    assert_eq!(removed, 1);
    let remaining = vault.list_trash().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].title, "New Trash");
}

#[test]
fn configurable_vault_path_keeps_markdown_inside() {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("nested").join("Watchlist");
    let vault = Vault::open(path.clone(), "device-test".into()).unwrap();
    vault.create(draft("Dune"), "device-test").unwrap();
    assert!(path.join("entries").is_dir());
    assert!(path.join("covers").is_dir());
    assert!(path.join("index.md").is_file());
}
