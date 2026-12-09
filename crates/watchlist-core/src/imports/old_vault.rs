//! Import from the old Watchlist Markdown vault.

use std::fs;
use std::path::{Path, PathBuf};

use serde_yaml_ng::Value;

use crate::model::Status;

use super::{ImportError, ImportRow, normalize_kind, parse_progress};

pub fn parse_dir(root: &Path) -> Result<Vec<ImportRow>, ImportError> {
    let entries_dir = root.join("entries");
    if !entries_dir.is_dir() {
        return Err(ImportError::Invalid(
            "That folder does not contain an entries/ directory.".into(),
        ));
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(&entries_dir)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    paths.sort();

    let mut rows = Vec::new();
    for path in paths {
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        let mut row = match parse_entry(&content) {
            Ok(Some(row)) => row,
            _ => continue,
        };
        if let Some(local) = row.local_cover.take() {
            let relative = local.replace('\\', "/");
            if relative.starts_with("covers/") && !relative.contains("..") {
                let absolute = root.join(&relative);
                if absolute.is_file() {
                    row.local_cover = Some(absolute.display().to_string());
                }
            }
        }
        rows.push(row);
    }

    if rows.is_empty() {
        return Err(ImportError::Invalid(
            "The old vault has no readable entries.".into(),
        ));
    }
    Ok(rows)
}

pub fn parse_files(files: Vec<(String, String)>) -> Vec<ImportRow> {
    files
        .into_iter()
        .filter_map(|(_, content)| parse_entry(&content).ok().flatten())
        .collect()
}

fn parse_entry(content: &str) -> Result<Option<ImportRow>, ImportError> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let text = normalized.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Ok(None);
    }
    let mut yaml = String::new();
    let mut body = String::new();
    let mut closed = false;
    for line in lines {
        if !closed {
            if line.trim() == "---" {
                closed = true;
            } else {
                yaml.push_str(line);
                yaml.push('\n');
            }
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    if !closed {
        return Ok(None);
    }

    let value: Value = serde_yaml_ng::from_str(&yaml)
        .map_err(|error| ImportError::Invalid(format!("old vault frontmatter: {error}")))?;
    let Some(map) = value.as_mapping() else {
        return Ok(None);
    };

    let get = |key: &str| -> Option<String> {
        map.iter()
            .find(|(candidate, _)| {
                candidate
                    .as_str()
                    .is_some_and(|candidate| candidate.eq_ignore_ascii_case(key))
            })
            .and_then(|(_, value)| match value {
                Value::String(value) => Some(value.clone()),
                Value::Number(value) => Some(value.to_string()),
                Value::Bool(value) => Some(value.to_string()),
                _ => None,
            })
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };

    let Some(title) = get("title") else {
        return Ok(None);
    };
    let kind = match get("customKind") {
        Some(custom) if !custom.trim().is_empty() => normalize_kind(&custom),
        _ => get("kind")
            .map(|kind| normalize_kind(&kind))
            .unwrap_or_else(|| "other".into()),
    };
    let status = match get("status")
        .map(|status| status.to_ascii_lowercase())
        .as_deref()
    {
        Some("consumed") | Some("rated") => Status::Completed,
        Some("planned") => Status::Planned,
        other => other
            .and_then(Status::parse)
            .unwrap_or(Status::Planned),
    };
    let rating = get("rating")
        .and_then(|rating| rating.parse::<i64>().ok())
        .filter(|rating| (1..=10).contains(rating))
        .map(|rating| rating as u8);
    let (progress_current, progress_total) = get("progress")
        .map(|progress| parse_progress(&progress))
        .unwrap_or((None, None));
    let tags = map
        .iter()
        .find(|(key, _)| key.as_str().is_some_and(|key| key.eq_ignore_ascii_case("tags")))
        .map(|(_, value)| match value {
            Value::Sequence(items) => items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            Value::String(value) => value
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        })
        .unwrap_or_default();

    let cover = get("cover");
    let cover_source = get("coverSource");
    let notes = clean_body(&body, &title);
    let mut row = ImportRow::new(
        title.clone(),
        kind,
        get("category").unwrap_or_else(|| "Imported".into()),
        status,
    );
    row.source_key = get("id");
    row.rating = rating;
    row.progress_current = progress_current;
    row.progress_total = progress_total;
    row.tags = tags;
    row.notes = notes;
    row.source_url = get("source");
    row.local_cover = cover;
    row.cover_url = cover_source.filter(|url| url.starts_with("http://") || url.starts_with("https://"));
    Ok(Some(row))
}

fn clean_body(body: &str, title: &str) -> String {
    let mut body = body.trim().to_string();
    if body.starts_with("# ") {
        let newline = body.find('\n');
        let heading = match newline {
            Some(index) => &body[2..index],
            None => &body[2..],
        };
        if heading.trim().eq_ignore_ascii_case(title.trim()) || newline.is_some() {
            body = newline
                .map(|index| body[index + 1..].to_string())
                .unwrap_or_default();
        }
    }
    body.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_old_vault_entry() {
        let content = r#"---
id: 7
title: The Matrix
kind: Film
category: Science fiction
tags: [cyberpunk, rewatch]
status: consumed
rating: 9
progress: 1/1
cover: covers/0007.jpg
coverSource: https://example.com/cover.jpg
source: https://example.com/movie
---

# The Matrix

Watched again.
"#;
        let row = parse_entry(content).unwrap().unwrap();
        assert_eq!(row.title, "The Matrix");
        assert_eq!(row.kind, "film");
        assert_eq!(row.status, Status::Completed);
        assert_eq!(row.rating, Some(9));
        assert_eq!(row.progress_current, Some(1));
        assert_eq!(row.progress_total, Some(1));
        assert_eq!(row.tags, vec!["cyberpunk", "rewatch"]);
        assert_eq!(row.local_cover.as_deref(), Some("covers/0007.jpg"));
        assert_eq!(row.notes, "Watched again.");
    }
}
