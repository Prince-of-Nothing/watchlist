//! Kitsu public-profile importer (JSON:API, no token).

use std::collections::HashMap;

use reqwest::Client;
use serde_json::Value;

use crate::model::Status;

use super::{ImportError, ImportRow};

pub async fn fetch(client: &Client, username: &str) -> Result<Vec<ImportRow>, ImportError> {
    let username = username.trim();
    if username.is_empty() {
        return Err(ImportError::Invalid("Enter a Kitsu username.".into()));
    }

    let user: Value = client
        .get("https://kitsu.io/api/edge/users")
        .query(&[("filter[name]", username)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let user_id = user
        .pointer("/data/0/id")
        .and_then(Value::as_str)
        .ok_or_else(|| ImportError::Invalid(format!("No public Kitsu user named {username}.")))?;

    let mut url = format!(
        "https://kitsu.io/api/edge/library-entries?filter%5BuserId%5D={user_id}&include=media&page%5Blimit%5D=500"
    );
    let mut rows = Vec::new();
    let mut pages = 0;
    loop {
        pages += 1;
        if pages > 50 {
            break;
        }
        let response: Value = client.get(&url).send().await?.error_for_status()?.json().await?;
        rows.extend(parse_page_value(&response));
        let next = response
            .pointer("/links/next")
            .and_then(Value::as_str)
            .filter(|next| !next.is_empty());
        let Some(next) = next else {
            break;
        };
        url = next.to_string();
    }

    if rows.is_empty() {
        return Err(ImportError::Invalid(
            "Kitsu returned no library entries for that user.".into(),
        ));
    }
    Ok(rows)
}

pub fn parse_page(text: &str) -> Vec<ImportRow> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    parse_page_value(&value)
}

fn parse_page_value(value: &Value) -> Vec<ImportRow> {
    let mut media_by_id: HashMap<&str, &Value> = HashMap::new();
    if let Some(included) = value.get("included").and_then(Value::as_array) {
        for item in included {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                media_by_id.insert(id, item);
            }
        }
    }

    let Some(entries) = value.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };

    entries
        .iter()
        .filter_map(|entry| {
            let attributes = entry.get("attributes")?;
            let media_id = entry
                .pointer("/relationships/media/data/id")
                .and_then(Value::as_str)?;
            let media = media_by_id.get(media_id)?;
            let media_attributes = media.get("attributes")?;
            let title = media_attributes
                .get("canonicalTitle")
                .and_then(Value::as_str)
                .or_else(|| {
                    media_attributes
                        .pointer("/titles/en")
                        .and_then(Value::as_str)
                })
                .or_else(|| {
                    media_attributes
                        .pointer("/titles/en_jp")
                        .and_then(Value::as_str)
                })?
                .trim();
            if title.is_empty() {
                return None;
            }

            let status = map_status(attributes.get("status").and_then(Value::as_str));
            let media_type = media.get("type").and_then(Value::as_str).unwrap_or("anime");
            let kind = if media_type == "manga" { "manga" } else { "anime" };
            let rating = attributes
                .get("ratingTwenty")
                .and_then(|value| {
                    value
                        .as_f64()
                        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
                })
                .map(|value| (value / 2.0).round().clamp(1.0, 10.0) as u8);
            let progress = attributes
                .get("progress")
                .and_then(Value::as_u64)
                .map(|value| value as u32);
            let total = match kind {
                "manga" => media_attributes
                    .get("chapterCount")
                    .and_then(Value::as_u64)
                    .map(|value| value as u32),
                _ => media_attributes
                    .get("episodeCount")
                    .and_then(Value::as_u64)
                    .map(|value| value as u32),
            };
            let slug = media_attributes.get("slug").and_then(Value::as_str);
            let mut row = ImportRow::new(
                title,
                kind,
                media_attributes
                    .get("subtype")
                    .and_then(Value::as_str)
                    .map(display_type)
                    .unwrap_or_else(|| if kind == "manga" { "Manga".into() } else { "Anime".into() }),
                status,
            );
            row.source_key = Some(format!("kitsu:{media_id}"));
            row.rating = rating;
            row.progress_current = progress;
            row.progress_total = total;
            row.cover_url = media_attributes
                .pointer("/posterImage/large")
                .and_then(Value::as_str)
                .or_else(|| media_attributes.pointer("/posterImage/medium").and_then(Value::as_str))
                .or_else(|| media_attributes.pointer("/posterImage/original").and_then(Value::as_str))
                .map(str::to_string);
            row.source_url = slug.map(|slug| format!("https://kitsu.io/{media_type}/{slug}"));
            Some(row)
        })
        .collect()
}

fn map_status(value: Option<&str>) -> Status {
    match value.unwrap_or_default().to_ascii_lowercase().as_str() {
        "current" => Status::InProgress,
        "completed" => Status::Completed,
        "on_hold" | "on hold" => Status::OnHold,
        "dropped" => Status::Dropped,
        _ => Status::Planned,
    }
}

fn display_type(value: &str) -> String {
    value
        .split(['_', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kitsu_library_page() {
        let json = r#"{
          "data": [{
            "id": "1",
            "attributes": { "status": "current", "ratingTwenty": 18, "progress": 5 },
            "relationships": { "media": { "data": { "id": "10", "type": "anime" } } }
          }],
          "included": [{
            "id": "10",
            "type": "anime",
            "attributes": {
              "canonicalTitle": "Cowboy Bebop",
              "subtype": "TV",
              "slug": "cowboy-bebop",
              "episodeCount": 26,
              "posterImage": { "large": "https://img.example/large.jpg" }
            }
          }],
          "links": { "next": null }
        }"#;
        let rows = parse_page(json);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Cowboy Bebop");
        assert_eq!(rows[0].category, "Tv");
        assert_eq!(rows[0].status, Status::InProgress);
        assert_eq!(rows[0].rating, Some(9));
        assert_eq!(rows[0].progress_current, Some(5));
        assert_eq!(rows[0].progress_total, Some(26));
    }
}
