//! Importers for external media lists and the old Watchlist vault.

pub mod anilist;
pub mod csv_import;
pub mod kitsu;
pub mod mal;
pub mod netflix;
pub mod old_vault;

use std::collections::HashSet;
use std::path::Path;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::model::{Entry, EntryDraft, ModelError, Status};
use crate::vault::{Vault, VaultError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportSource {
    #[serde(rename = "anilist")]
    AniList,
    #[serde(rename = "mal_xml")]
    MalXml,
    #[serde(rename = "kitsu")]
    Kitsu,
    #[serde(rename = "letterboxd_csv")]
    LetterboxdCsv,
    #[serde(rename = "goodreads_csv")]
    GoodreadsCsv,
    #[serde(rename = "storygraph_csv")]
    StoryGraphCsv,
    #[serde(rename = "trakt_csv")]
    TraktCsv,
    #[serde(rename = "imdb_csv")]
    ImdbCsv,
    #[serde(rename = "generic_csv")]
    GenericCsv,
    #[serde(rename = "generic_json")]
    GenericJson,
    #[serde(rename = "old_vault")]
    OldVault,
    #[serde(rename = "netflix_csv")]
    NetflixCsv,
}

impl ImportSource {
    pub fn label(self) -> &'static str {
        match self {
            ImportSource::AniList => "AniList",
            ImportSource::MalXml => "MyAnimeList XML",
            ImportSource::Kitsu => "Kitsu",
            ImportSource::LetterboxdCsv => "Letterboxd",
            ImportSource::GoodreadsCsv => "Goodreads",
            ImportSource::StoryGraphCsv => "StoryGraph",
            ImportSource::TraktCsv => "Trakt",
            ImportSource::ImdbCsv => "IMDb",
            ImportSource::GenericCsv => "CSV",
            ImportSource::GenericJson => "JSON",
            ImportSource::OldVault => "Old Watchlist vault",
            ImportSource::NetflixCsv => "Netflix",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRow {
    pub source_key: Option<String>,
    pub title: String,
    pub kind: String,
    pub category: String,
    pub tags: Vec<String>,
    pub status: Status,
    pub rating: Option<u8>,
    pub progress_current: Option<u32>,
    pub progress_total: Option<u32>,
    pub cover_url: Option<String>,
    pub source_url: Option<String>,
    pub notes: String,
    #[serde(default)]
    pub local_cover: Option<String>,
}

impl ImportRow {
    pub fn new(title: impl Into<String>, kind: impl Into<String>, category: impl Into<String>, status: Status) -> Self {
        Self {
            source_key: None,
            title: title.into(),
            kind: kind.into(),
            category: category.into(),
            tags: Vec::new(),
            status,
            rating: None,
            progress_current: None,
            progress_total: None,
            cover_url: None,
            source_url: None,
            notes: String::new(),
            local_cover: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    pub row: ImportRow,
    pub duplicate: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub source: ImportSource,
    pub rows: Vec<PreviewRow>,
    pub new_count: usize,
    pub duplicate_count: usize,
    pub issues: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    pub include_duplicates: bool,
    pub device_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedEntry {
    pub id: Uuid,
    pub title: String,
    pub cover_url: Option<String>,
    pub local_cover: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub created: usize,
    pub skipped: usize,
    pub entries: Vec<ImportedEntry>,
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("network request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("could not read file: {0}")]
    Io(#[from] std::io::Error),
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("XML error: {0}")]
    Xml(String),
    #[error("vault error: {0}")]
    Vault(#[from] VaultError),
    #[error("entry error: {0}")]
    Model(#[from] ModelError),
    #[error("{0}")]
    Invalid(String),
}

pub async fn preview_import(
    source: ImportSource,
    input: &str,
    existing: &[Entry],
    file_name: Option<&str>,
) -> Result<ImportPreview, ImportError> {
    let rows = match source {
        ImportSource::AniList => {
            let client = http_client()?;
            anilist::fetch(&client, input).await?
        }
        ImportSource::MalXml => mal::parse(input)?,
        ImportSource::Kitsu => {
            let client = http_client()?;
            kitsu::fetch(&client, input).await?
        }
        ImportSource::LetterboxdCsv => csv_import::parse_letterboxd(input, file_name)?,
        ImportSource::GoodreadsCsv => csv_import::parse_goodreads(input)?,
        ImportSource::StoryGraphCsv => csv_import::parse_storygraph(input)?,
        ImportSource::TraktCsv => csv_import::parse_trakt(input)?,
        ImportSource::ImdbCsv => csv_import::parse_imdb(input)?,
        ImportSource::GenericCsv => csv_import::parse_generic(input)?,
        ImportSource::GenericJson => csv_import::parse_generic_json(input)?,
        ImportSource::OldVault => old_vault::parse_dir(Path::new(input))?,
        ImportSource::NetflixCsv => netflix::parse_netflix(input)?,
    };
    Ok(build_preview(source, rows, existing))
}

pub fn preview_old_vault_files(
    files: Vec<(String, String)>,
    existing: &[Entry],
) -> ImportPreview {
    build_preview(
        ImportSource::OldVault,
        old_vault::parse_files(files),
        existing,
    )
}

pub fn build_preview(source: ImportSource, rows: Vec<ImportRow>, existing: &[Entry]) -> ImportPreview {
    let mut existing_keys: HashSet<String> = existing
        .iter()
        .map(|entry| dedupe_key(&entry.title, &entry.kind))
        .collect();
    let mut preview = Vec::new();
    let mut issues = Vec::new();
    let mut duplicate_count = 0;
    let mut new_count = 0;

    for mut row in rows {
        sanitize_row(&mut row);
        if row.title.is_empty() {
            issues.push("Skipped a row without a title.".into());
            continue;
        }
        let key = dedupe_key(&row.title, &row.kind);
        let duplicate = existing_keys.contains(&key);
        if duplicate {
            duplicate_count += 1;
        } else {
            existing_keys.insert(key);
            new_count += 1;
        }
        preview.push(PreviewRow { row, duplicate });
    }

    ImportPreview {
        source,
        rows: preview,
        new_count,
        duplicate_count,
        issues,
    }
}

pub fn apply_import(
    vault: &Vault,
    rows: Vec<ImportRow>,
    options: &ImportOptions,
) -> Result<ImportReport, ImportError> {
    let existing = vault.scan()?.entries;
    let mut seen: HashSet<String> = existing
        .iter()
        .map(|entry| dedupe_key(&entry.title, &entry.kind))
        .collect();
    let total = rows.len();
    let mut selected = Vec::new();

    for mut row in rows {
        sanitize_row(&mut row);
        if row.title.is_empty() {
            continue;
        }
        let key = dedupe_key(&row.title, &row.kind);
        let duplicate = seen.contains(&key);
        if duplicate && !options.include_duplicates {
            continue;
        }
        if !duplicate {
            seen.insert(key);
        }
        selected.push(row);
    }

    let ids: Vec<Uuid> = selected.iter().map(|_| Uuid::new_v4()).collect();
    vault.begin_import(ids.clone())?;
    let now = Utc::now();
    let mut imported = Vec::new();

    for (row, id) in selected.iter().zip(ids.iter().copied()) {
        let draft = EntryDraft {
            title: row.title.clone(),
            kind: row.kind.clone(),
            category: if row.category.trim().is_empty() {
                "Imported".into()
            } else {
                row.category.clone()
            },
            tags: row.tags.clone(),
            status: row.status,
            rating: row.rating,
            progress_current: row.progress_current,
            progress_total: row.progress_total,
            favorite: false,
            source: row.source_url.clone(),
            notes: row.notes.clone(),
        };

        let result = Entry::from_draft(draft, id, now, &options.device_id)
            .map_err(ImportError::Model)
            .and_then(|mut entry| vault.save_new_unindexed(&mut entry).map_err(ImportError::Vault));
        if let Err(error) = result {
            for id in &ids {
                let _ = vault.remove_entry_file(*id);
            }
            let _ = vault.abort_import();
            let _ = vault.rewrite_index();
            return Err(error);
        }

        imported.push(ImportedEntry {
            id,
            title: row.title.clone(),
            cover_url: row.cover_url.clone(),
            local_cover: row.local_cover.clone(),
        });
    }

    vault.rewrite_index()?;
    vault.commit_import()?;
    Ok(ImportReport {
        created: imported.len(),
        skipped: total.saturating_sub(imported.len()),
        entries: imported,
        errors: Vec::new(),
    })
}

pub fn sanitize_row(row: &mut ImportRow) {
    row.title = row.title.split_whitespace().collect::<Vec<_>>().join(" ");
    row.kind = normalize_kind(&row.kind);
    row.category = row.category.trim().to_string();
    row.tags = normalize_tags(&row.tags);
    row.rating = row.rating.filter(|rating| (1..=10).contains(rating));
    if let (Some(current), Some(total)) = (row.progress_current, row.progress_total)
        && current > total
    {
        row.progress_total = Some(current);
    }
    row.cover_url = clean_url(row.cover_url.take());
    row.source_url = clean_url(row.source_url.take());
    row.notes = row.notes.trim().to_string();
}

pub fn normalize_kind(value: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    match value.as_str() {
        "" => "other".into(),
        "movie" | "movies" | "film" => "film".into(),
        "tv" | "show" | "shows" | "tv show" | "television" => "series".into(),
        "anime" => "anime".into(),
        "manga" | "comic" | "comics" => "manga".into(),
        "book" | "books" | "novel" | "novels" => "book".into(),
        "game" | "games" | "video game" => "game".into(),
        "music" | "album" | "albums" => "music".into(),
        "podcast" | "podcasts" => "podcast".into(),
        "course" | "courses" => "course".into(),
        other => other.into(),
    }
}

pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        if !result
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(tag))
        {
            result.push(tag.to_string());
        }
    }
    result
}

pub fn dedupe_key(title: &str, kind: &str) -> String {
    format!(
        "{}|{}",
        normalize_title(title),
        normalize_kind(kind)
    )
}

pub fn normalize_title(value: &str) -> String {
    let mut output = String::new();
    let mut space = false;
    for character in value.nfkd() {
        if unicode_normalization::char::is_combining_mark(character) {
            continue;
        }
        if character.is_alphanumeric() {
            for lower in character.to_lowercase() {
                output.push(lower);
            }
            space = false;
        } else if !space && !output.is_empty() {
            output.push(' ');
            space = true;
        }
    }
    output.trim().to_string()
}

pub fn parse_progress(value: &str) -> (Option<u32>, Option<u32>) {
    let value = value.trim();
    if value.is_empty() {
        return (None, None);
    }
    let normalized = value.replace(" of ", "/").replace(' ', "");
    if let Some((current, total)) = normalized.split_once('/') {
        return (
            current.trim_end_matches('%').parse().ok(),
            total.trim_end_matches('%').parse().ok(),
        );
    }
    match normalized.trim_end_matches('%').parse::<u32>() {
        Ok(current) => (Some(current), None),
        Err(_) => (None, None),
    }
}

pub fn parse_rating_10(value: &str) -> Option<u8> {
    let value = value.trim().replace(',', ".");
    let number: f64 = value.parse().ok()?;
    if number <= 0.0 {
        return None;
    }
    Some(number.round().clamp(1.0, 10.0) as u8)
}

pub fn parse_star_rating(value: &str) -> Option<u8> {
    let value = value.trim().replace(',', ".");
    let number: f64 = value.parse().ok()?;
    if number <= 0.0 {
        return None;
    }
    Some((number * 2.0).round().clamp(1.0, 10.0) as u8)
}

pub fn parse_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "y" | "favorite" | "favourite"
    )
}

fn clean_url(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim();
        (value.starts_with("http://") || value.starts_with("https://"))
            .then(|| value.to_string())
    })
}

fn http_client() -> Result<Client, ImportError> {
    Ok(Client::builder()
        .user_agent(crate::covers::providers::USER_AGENT)
        .timeout(std::time::Duration::from_secs(30))
        .build()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupe_ignores_case_punctuation_and_diacritics() {
        assert_eq!(
            dedupe_key("Amélie!", "Movie"),
            dedupe_key("amelie", "film")
        );
        assert_ne!(dedupe_key("Dune", "book"), dedupe_key("Dune", "film"));
    }

    #[test]
    fn progress_parser_handles_common_forms() {
        assert_eq!(parse_progress("5/12"), (Some(5), Some(12)));
        assert_eq!(parse_progress("5 of 12"), (Some(5), Some(12)));
        assert_eq!(parse_progress("7"), (Some(7), None));
        assert_eq!(parse_progress(""), (None, None));
    }
}