//! AniList public-profile importer (GraphQL, no token).

use reqwest::Client;
use serde_json::Value;

use crate::model::Status;

use super::{ImportError, ImportRow};

const QUERY: &str = r#"
query Watchlist($user: String) {
  anime: MediaListCollection(userName: $user, type: ANIME) {
    lists {
      name
      entries {
        status
        score(format: POINT_10)
        progress
        media {
          id
          siteUrl
          format
          episodes
          genres
          title { romaji english native }
          coverImage { extraLarge large }
        }
      }
    }
  }
  manga: MediaListCollection(userName: $user, type: MANGA) {
    lists {
      name
      entries {
        status
        score(format: POINT_10)
        progress
        progressVolumes
        media {
          id
          siteUrl
          format
          chapters
          volumes
          genres
          title { romaji english native }
          coverImage { extraLarge large }
        }
      }
    }
  }
}
"#;

pub async fn fetch(client: &Client, username: &str) -> Result<Vec<ImportRow>, ImportError> {
    let username = username.trim();
    if username.is_empty() {
        return Err(ImportError::Invalid("Enter an AniList username.".into()));
    }
    let body = serde_json::json!({
        "query": QUERY,
        "variables": { "user": username },
    });
    let response = client
        .post("https://graphql.anilist.co")
        .json(&body)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|json| {
                json.get("errors")
                    .and_then(Value::as_array)
                    .map(|errors| {
                        errors
                            .iter()
                            .filter_map(|error| error.get("message").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
            })
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| format!("AniList returned {status}"));
        return Err(ImportError::Invalid(message));
    }
    let json: Value = serde_json::from_str(&text)?;
    if let Some(errors) = json.get("errors").and_then(Value::as_array)
        && !errors.is_empty()
    {
        let message = errors
            .iter()
            .filter_map(|error| error.get("message").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(ImportError::Invalid(if message.is_empty() {
            "AniList rejected the request.".into()
        } else {
            message
        }));
    }
    Ok(parse_payload(&text))
}

pub fn parse_payload(text: &str) -> Vec<ImportRow> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    read_collection(&json, "anime", "anime", &mut rows);
    read_collection(&json, "manga", "manga", &mut rows);
    rows
}

fn read_collection(json: &Value, key: &str, kind: &str, rows: &mut Vec<ImportRow>) {
    let Some(lists) = json.pointer(&format!("/data/{key}/lists")).and_then(Value::as_array) else {
        return;
    };
    for list in lists {
        let Some(entries) = list.get("entries").and_then(Value::as_array) else {
            continue;
        };
        for entry in entries {
            let Some(media) = entry.get("media") else {
                continue;
            };
            let Some(title) = ["english", "romaji", "native"].iter().find_map(|key| {
                media
                    .pointer(&format!("/title/{key}"))
                    .and_then(Value::as_str)
            }) else {
                continue;
            };
            if title.trim().is_empty() {
                continue;
            }
            let status = entry
                .get("status")
                .and_then(Value::as_str)
                .map(map_status)
                .unwrap_or(Status::Planned);
            let score = entry.get("score").and_then(Value::as_i64).unwrap_or(0);
            let rating = (1..=10).contains(&score).then_some(score as u8);
            let progress = entry.get("progress").and_then(Value::as_u64).map(|v| v as u32);
            let total = if kind == "anime" {
                media.get("episodes").and_then(Value::as_u64).map(|v| v as u32)
            } else {
                media.get("chapters").and_then(Value::as_u64).map(|v| v as u32)
            };
            let (progress_current, progress_total) = if kind == "manga"
                && progress.is_none()
                && total.is_none()
            {
                (
                    entry
                        .get("progressVolumes")
                        .and_then(Value::as_u64)
                        .map(|v| v as u32),
                    media
                        .get("volumes")
                        .and_then(Value::as_u64)
                        .map(|v| v as u32),
                )
            } else {
                (progress, total)
            };
            let mut row = ImportRow::new(
                title,
                kind,
                media
                    .get("format")
                    .and_then(Value::as_str)
                    .map(display_format)
                    .unwrap_or_else(|| if kind == "anime" { "Anime".into() } else { "Manga".into() }),
                status,
            );
            row.source_key = media
                .get("id")
                .and_then(Value::as_i64)
                .map(|id| format!("anilist:{id}"));
            row.rating = rating;
            row.progress_current = progress_current;
            row.progress_total = progress_total;
            row.cover_url = media
                .pointer("/coverImage/extraLarge")
                .and_then(Value::as_str)
                .or_else(|| media.pointer("/coverImage/large").and_then(Value::as_str))
                .map(str::to_string);
            row.source_url = media
                .get("siteUrl")
                .and_then(Value::as_str)
                .map(str::to_string);
            row.tags = media
                .get("genres")
                .and_then(Value::as_array)
                .map(|genres| {
                    genres
                        .iter()
                        .filter_map(Value::as_str)
                        .take(12)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            rows.push(row);
        }
    }
}

fn map_status(value: &str) -> Status {
    match value.to_ascii_uppercase().as_str() {
        "CURRENT" | "REPEATING" => Status::InProgress,
        "COMPLETED" => Status::Completed,
        "DROPPED" => Status::Dropped,
        "PAUSED" => Status::OnHold,
        _ => Status::Planned,
    }
}

fn display_format(value: &str) -> String {
    value
        .split('_')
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
    fn parses_anilist_lists() {
        let json = r#"{
          "data": {
            "anime": { "lists": [{ "name": "Watching", "entries": [{
              "status": "CURRENT", "score": 8, "progress": 5,
              "media": {
                "id": 1, "siteUrl": "https://anilist.co/anime/1", "format": "TV",
                "episodes": 12, "genres": ["Action"],
                "title": { "english": "Cowboy Bebop", "romaji": "Cowboy Bebop" },
                "coverImage": { "extraLarge": "https://img.example/xl.jpg" }
              }
            }] }] },
            "manga": { "lists": [] }
          }
        }"#;
        let rows = parse_payload(json);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Cowboy Bebop");
        assert_eq!(rows[0].kind, "anime");
        assert_eq!(rows[0].category, "Tv");
        assert_eq!(rows[0].status, Status::InProgress);
        assert_eq!(rows[0].rating, Some(8));
        assert_eq!(rows[0].progress_current, Some(5));
        assert_eq!(rows[0].progress_total, Some(12));
        assert_eq!(rows[0].tags, vec!["Action"]);
    }
}
