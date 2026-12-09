use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub const KIND_PRESETS: [&str; 10] = [
    "film",
    "series",
    "anime",
    "manga",
    "book",
    "game",
    "music",
    "podcast",
    "course",
    "other",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Planned,
    InProgress,
    OnHold,
    Completed,
    Dropped,
}

impl Status {
    pub const ALL: [Status; 5] = [
        Status::Planned,
        Status::InProgress,
        Status::OnHold,
        Status::Completed,
        Status::Dropped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Status::Planned => "planned",
            Status::InProgress => "in_progress",
            Status::OnHold => "on_hold",
            Status::Completed => "completed",
            Status::Dropped => "dropped",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Planned => "Planned",
            Status::InProgress => "In progress",
            Status::OnHold => "On hold",
            Status::Completed => "Completed",
            Status::Dropped => "Dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Status> {
        let normalized = value
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_");
        match normalized.as_str() {
            "planned" | "plan" | "to_watch" | "to_read" | "watchlist" | "wishlist"
            | "want_to" => Some(Status::Planned),
            "in_progress" | "current" | "currently" | "watching" | "reading" | "playing"
            | "ongoing" => Some(Status::InProgress),
            "on_hold" | "paused" | "hold" | "stalled" => Some(Status::OnHold),
            "completed" | "complete" | "consumed" | "rated" | "watched" | "read"
            | "finished" | "done" | "played" => Some(Status::Completed),
            "dropped" | "abandoned" | "did_not_finish" | "dnf" | "quit" => {
                Some(Status::Dropped)
            }
            _ => None,
        }
    }
}

impl std::str::FromStr for Status {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Status::parse(value).ok_or_else(|| ModelError::Status(value.to_string()))
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModelError {
    #[error("a title is required")]
    Title,
    #[error("rating must be between 1 and 10")]
    Rating,
    #[error("progress current cannot be greater than progress total")]
    Progress,
    #[error("entry id is invalid")]
    Id,
    #[error("cover path must stay inside the vault")]
    CoverPath,
    #[error("unknown status: {0}")]
    Status(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: Uuid,
    pub title: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub rating: Option<u8>,
    #[serde(default)]
    pub progress_current: Option<u32>,
    #[serde(default)]
    pub progress_total: Option<u32>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub cover_source: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub created: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    #[serde(default)]
    pub modified_by: String,
}

fn default_kind() -> String {
    "other".into()
}

fn default_category() -> String {
    "Uncategorized".into()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDraft {
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub rating: Option<u8>,
    #[serde(default)]
    pub progress_current: Option<u32>,
    #[serde(default)]
    pub progress_total: Option<u32>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub notes: String,
}

impl Entry {
    pub fn from_draft(
        draft: EntryDraft,
        id: Uuid,
        now: DateTime<Utc>,
        device_id: &str,
    ) -> Result<Entry, ModelError> {
        let mut entry = Entry {
            id,
            title: draft.title,
            kind: draft.kind,
            category: draft.category,
            tags: draft.tags,
            status: draft.status,
            rating: draft.rating,
            progress_current: draft.progress_current,
            progress_total: draft.progress_total,
            favorite: draft.favorite,
            cover: None,
            cover_source: None,
            source: draft.source,
            notes: draft.notes,
            created: now,
            updated: now,
            modified_by: device_id.to_string(),
        };
        entry.normalize();
        entry.validate()?;
        Ok(entry)
    }

    pub fn validate(&self) -> Result<(), ModelError> {
        if self.id.is_nil() {
            return Err(ModelError::Id);
        }
        if self.title.trim().is_empty() {
            return Err(ModelError::Title);
        }
        if let Some(rating) = self.rating
            && !(1..=10).contains(&rating)
        {
            return Err(ModelError::Rating);
        }
        if let (Some(current), Some(total)) = (self.progress_current, self.progress_total)
            && current > total
        {
            return Err(ModelError::Progress);
        }
        if let Some(cover) = &self.cover
            && !is_safe_cover_path(cover)
        {
            return Err(ModelError::CoverPath);
        }
        Ok(())
    }

    pub fn normalize(&mut self) {
        self.title = normalize_title(&self.title);
        self.kind = normalize_label(&self.kind, "other", true);
        self.category = normalize_label(&self.category, "Uncategorized", false);
        self.tags = normalize_tags(std::mem::take(&mut self.tags));
        self.source = null_if_blank(self.source.take());
        self.cover_source = null_if_blank(self.cover_source.take());
        self.cover = self.cover.take().map(|value| {
            value
                .trim()
                .replace('\\', "/")
                .trim_start_matches('/')
                .to_string()
        });
        self.notes = self.notes.trim().to_string();
        self.modified_by = self.modified_by.trim().to_string();
    }

    pub fn edited_by(&mut self, device_id: &str) {
        self.updated = Utc::now();
        self.modified_by = device_id.to_string();
    }

    pub fn touch(&mut self, at: DateTime<Utc>, device_id: &str) {
        self.updated = at;
        self.modified_by = device_id.to_string();
    }

    pub fn version(&self) -> (DateTime<Utc>, &str) {
        (self.updated, self.modified_by.as_str())
    }

    pub fn progress_label(&self) -> Option<String> {
        match (self.progress_current, self.progress_total) {
            (Some(current), Some(total)) => Some(format!("{current} / {total}")),
            (Some(current), None) => Some(current.to_string()),
            (None, Some(total)) => Some(format!("0 / {total}")),
            (None, None) => None,
        }
    }

    pub fn cover_thumb(&self) -> Option<String> {
        self.cover.as_ref().map(|path| thumb_path_for(path))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: usize,
    pub planned: usize,
    pub in_progress: usize,
    pub on_hold: usize,
    pub completed: usize,
    pub dropped: usize,
    pub favorites: usize,
    pub rated: usize,
    pub average_rating: Option<f32>,
}

impl Stats {
    pub fn from_entries(entries: &[Entry]) -> Stats {
        let mut stats = Stats {
            total: entries.len(),
            ..Stats::default()
        };
        let mut rating_sum = 0u32;
        for entry in entries {
            match entry.status {
                Status::Planned => stats.planned += 1,
                Status::InProgress => stats.in_progress += 1,
                Status::OnHold => stats.on_hold += 1,
                Status::Completed => stats.completed += 1,
                Status::Dropped => stats.dropped += 1,
            }
            if entry.favorite {
                stats.favorites += 1;
            }
            if let Some(rating) = entry.rating {
                stats.rated += 1;
                rating_sum += u32::from(rating);
            }
        }
        if stats.rated > 0 {
            stats.average_rating = Some(rating_sum as f32 / stats.rated as f32);
        }
        stats
    }
}

pub fn is_safe_cover_path(path: &str) -> bool {
    path.starts_with("covers/")
        && !path.contains("..")
        && !path.contains('\\')
        && !path.contains(':')
        && !path.starts_with('/')
        && path.len() > "covers/".len()
}

pub fn thumb_path_for(path: &str) -> String {
    match path.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}.t.{extension}"),
        None => format!("{path}.t"),
    }
}

fn normalize_title(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_label(value: &str, fallback: &str, lowercase: bool) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    if lowercase {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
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

fn null_if_blank(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}
