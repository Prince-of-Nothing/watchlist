//! MyAnimeList XML export importer.

use serde::Deserialize;

use crate::model::Status;

use super::{ImportError, ImportRow};

#[derive(Debug, Default, Deserialize)]
struct MalRoot {
    #[serde(default)]
    anime: Vec<MalAnime>,
    #[serde(default)]
    manga: Vec<MalManga>,
}

#[derive(Debug, Default, Deserialize)]
struct MalAnime {
    series_animedb_id: Option<String>,
    series_title: Option<String>,
    series_type: Option<String>,
    series_episodes: Option<String>,
    my_watched_episodes: Option<String>,
    my_score: Option<String>,
    my_status: Option<String>,
    series_image: Option<String>,
    my_tags: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct MalManga {
    series_mangadb_id: Option<String>,
    series_title: Option<String>,
    series_type: Option<String>,
    series_chapters: Option<String>,
    series_volumes: Option<String>,
    my_read_chapters: Option<String>,
    my_read_volumes: Option<String>,
    my_score: Option<String>,
    my_status: Option<String>,
    series_image: Option<String>,
    my_tags: Option<String>,
}

pub fn parse(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let root: MalRoot =
        quick_xml::de::from_str(text).map_err(|error| ImportError::Xml(error.to_string()))?;
    let mut rows = Vec::new();

    for entry in root.anime {
        let Some(title) = clean(entry.series_title) else {
            continue;
        };
        let id = clean(entry.series_animedb_id);
        let mut row = ImportRow::new(
            title,
            "anime",
            entry
                .series_type
                .as_deref()
                .map(display_type)
                .unwrap_or_else(|| "Anime".into()),
            map_status(entry.my_status.as_deref()),
        );
        row.source_key = id.as_ref().map(|id| format!("mal:anime:{id}"));
        row.rating = rating(entry.my_score.as_deref());
        row.progress_current = parse_u32(entry.my_watched_episodes.as_deref());
        row.progress_total = parse_u32(entry.series_episodes.as_deref());
        row.cover_url = clean(entry.series_image);
        row.source_url = id.map(|id| format!("https://myanimelist.net/anime/{id}"));
        row.tags = tags(entry.my_tags.as_deref());
        rows.push(row);
    }

    for entry in root.manga {
        let Some(title) = clean(entry.series_title) else {
            continue;
        };
        let id = clean(entry.series_mangadb_id);
        let mut row = ImportRow::new(
            title,
            "manga",
            entry
                .series_type
                .as_deref()
                .map(display_type)
                .unwrap_or_else(|| "Manga".into()),
            map_status(entry.my_status.as_deref()),
        );
        row.source_key = id.as_ref().map(|id| format!("mal:manga:{id}"));
        row.rating = rating(entry.my_score.as_deref());
        row.progress_current = parse_u32(entry.my_read_chapters.as_deref());
        row.progress_total = parse_u32(entry.series_chapters.as_deref());
        if row.progress_current.is_none() && row.progress_total.is_none() {
            row.progress_current = parse_u32(entry.my_read_volumes.as_deref());
            row.progress_total = parse_u32(entry.series_volumes.as_deref());
        }
        row.cover_url = clean(entry.series_image);
        row.source_url = id.map(|id| format!("https://myanimelist.net/manga/{id}"));
        row.tags = tags(entry.my_tags.as_deref());
        rows.push(row);
    }

    if rows.is_empty() {
        return Err(ImportError::Invalid(
            "The MAL XML did not contain any anime or manga entries.".into(),
        ));
    }
    Ok(rows)
}

fn clean(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim().to_string();
        (!value.is_empty()).then_some(value)
    })
}

fn parse_u32(value: Option<&str>) -> Option<u32> {
    value?.trim().parse().ok()
}

fn rating(value: Option<&str>) -> Option<u8> {
    let value = value?.trim().parse::<i64>().ok()?;
    (1..=10).contains(&value).then_some(value as u8)
}

fn map_status(value: Option<&str>) -> Status {
    match value.and_then(|value| value.trim().parse::<i64>().ok()) {
        Some(1) => Status::InProgress,
        Some(2) => Status::Completed,
        Some(3) => Status::OnHold,
        Some(4) => Status::Dropped,
        _ => Status::Planned,
    }
}

fn display_type(value: &str) -> String {
    match value.trim().to_ascii_uppercase().as_str() {
        "TV" => "TV".into(),
        "OVA" => "OVA".into(),
        "ONA" => "ONA".into(),
        "MOVIE" => "Movie".into(),
        "SPECIAL" => "Special".into(),
        "MANGA" => "Manga".into(),
        "NOVEL" => "Novel".into(),
        "ONE_SHOT" => "One Shot".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
                None => String::new(),
            }
        }
    }
}

fn tags(value: Option<&str>) -> Vec<String> {
    value
        .unwrap_or_default()
        .split([',', ';'])
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mal_export() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <myanimelist>
          <myinfo><user_name>test</user_name></myinfo>
          <anime>
            <series_animedb_id>1</series_animedb_id>
            <series_title>Cowboy Bebop</series_title>
            <series_type>TV</series_type>
            <series_episodes>26</series_episodes>
            <my_watched_episodes>26</my_watched_episodes>
            <my_score>9</my_score>
            <my_status>2</my_status>
            <series_image>https://cdn.myanimelist.net/images/anime/4/19644.jpg</series_image>
          </anime>
          <manga>
            <series_mangadb_id>2</series_mangadb_id>
            <series_title>Berserk</series_title>
            <series_type>Manga</series_type>
            <series_chapters>380</series_chapters>
            <my_read_chapters>100</my_read_chapters>
            <my_score>10</my_score>
            <my_status>1</my_status>
            <series_image>https://cdn.myanimelist.net/images/manga/1/1.jpg</series_image>
          </manga>
        </myanimelist>"#;
        let rows = parse(xml).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, "anime");
        assert_eq!(rows[0].status, Status::Completed);
        assert_eq!(rows[0].rating, Some(9));
        assert_eq!(rows[0].progress_total, Some(26));
        assert_eq!(rows[1].kind, "manga");
        assert_eq!(rows[1].status, Status::InProgress);
        assert_eq!(rows[1].progress_current, Some(100));
    }
}
