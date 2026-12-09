use std::collections::HashMap;

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_yaml_ng::{Mapping, Value};
use thiserror::Error;
use uuid::Uuid;

use crate::model::{Entry, ModelError, Status, is_safe_cover_path};

const CANONICAL_KEYS: [&str; 17] = [
    "id",
    "title",
    "kind",
    "category",
    "tags",
    "status",
    "rating",
    "progress_current",
    "progress_total",
    "favorite",
    "cover",
    "coversource",
    "source",
    "created",
    "updated",
    "modifiedby",
    "notes",
];

const ALIAS_KEYS: [&str; 4] = ["customkind", "coversourceurl", "sourcestatus", "progress"];

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("missing frontmatter")]
    MissingFrontmatter,
    #[error("frontmatter is not closed")]
    UnclosedFrontmatter,
    #[error("frontmatter is not a mapping")]
    NotAMapping,
    #[error("invalid YAML frontmatter: {0}")]
    Yaml(String),
    #[error("{0}")]
    Invalid(String),
}

#[derive(Clone, Debug)]
pub struct ParsedEntry {
    pub entry: Entry,
    pub unknown: Vec<(String, Value)>,
}

pub fn parse(content: &str) -> Result<ParsedEntry, CodecError> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let text = normalized.trim_start_matches('\u{feff}');
    let mut lines = text.lines();

    if lines.next().map(str::trim) != Some("---") {
        return Err(CodecError::MissingFrontmatter);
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
        return Err(CodecError::UnclosedFrontmatter);
    }

    let value: Value =
        serde_yaml_ng::from_str(&yaml).map_err(|error| CodecError::Yaml(error.to_string()))?;
    let mapping = value.as_mapping().ok_or(CodecError::NotAMapping)?;

    let mut fields: HashMap<String, Value> = HashMap::new();
    let mut unknown = Vec::new();
    for (key, value) in mapping {
        let key = key
            .as_str()
            .ok_or_else(|| CodecError::Invalid("frontmatter keys must be strings".into()))?;
        let lower = key.to_ascii_lowercase();
        if CANONICAL_KEYS.contains(&lower.as_str()) || ALIAS_KEYS.contains(&lower.as_str()) {
            fields.insert(lower, value.clone());
        } else {
            unknown.push((key.to_string(), value.clone()));
        }
    }

    let id = required_string(&fields, "id")?
        .parse::<Uuid>()
        .map_err(|_| CodecError::Invalid("id must be a UUID".into()))?;
    let title = required_string(&fields, "title")?;
    if title.trim().is_empty() {
        return Err(CodecError::Invalid("title is required".into()));
    }

    let mut kind = string_field(&fields, "kind").unwrap_or_else(|| "other".into());
    if kind.eq_ignore_ascii_case("custom") {
        if let Some(custom) = string_field(&fields, "customkind") {
            kind = custom;
        }
    }
    if kind.trim().is_empty() {
        kind = "other".into();
    }

    let status = match string_field(&fields, "status") {
        Some(value) => Status::parse(&value)
            .ok_or_else(|| CodecError::Invalid(format!("unknown status: {value}")))?,
        None => Status::Planned,
    };

    let rating = match int_field(&fields, "rating")? {
        Some(0) | None => None,
        Some(value) if (1..=10).contains(&value) => Some(value as u8),
        Some(_) => return Err(CodecError::Invalid("rating must be 1-10".into())),
    };

    let (mut progress_current, mut progress_total) = (
        unsigned_field(&fields, "progress_current")?,
        unsigned_field(&fields, "progress_total")?,
    );
    if progress_current.is_none() && progress_total.is_none() {
        if let Some(progress) = string_field(&fields, "progress") {
            let (current, total) = parse_progress(&progress);
            progress_current = current;
            progress_total = total;
        }
    }

    let tags = read_tags(fields.get("tags"))?;
    let created = read_date(fields.get("created"))?.unwrap_or_else(Utc::now);
    let updated = read_date(fields.get("updated"))?.unwrap_or(created);
    let cover = string_field(&fields, "cover");
    if let Some(cover) = &cover
        && !is_safe_cover_path(cover)
    {
        return Err(CodecError::Invalid(
            "cover path must stay inside the vault".into(),
        ));
    }
    let cover_source = string_field(&fields, "coversource")
        .or_else(|| string_field(&fields, "coversourceurl"));
    let source = string_field(&fields, "source");
    let modified_by = string_field(&fields, "modifiedby").unwrap_or_else(|| "unknown".into());
    let notes = clean_body(&body, &title);

    let mut entry = Entry {
        id,
        title,
        kind,
        category: string_field(&fields, "category").unwrap_or_default(),
        tags,
        status,
        rating,
        progress_current,
        progress_total,
        favorite: bool_field(&fields, "favorite"),
        cover,
        cover_source,
        source,
        notes: if notes.is_empty() {
            string_field(&fields, "notes").unwrap_or_default()
        } else {
            notes
        },
        created,
        updated,
        modified_by,
    };
    entry.normalize();

    entry
        .validate()
        .map_err(|error: ModelError| CodecError::Invalid(error.to_string()))?;

    Ok(ParsedEntry { entry, unknown })
}

pub fn write(entry: &Entry, unknown: &[(String, Value)]) -> String {
    let mut map = Mapping::new();
    insert_string(&mut map, "id", &entry.id.to_string());
    insert_string(&mut map, "title", &entry.title);
    insert_string(&mut map, "kind", &entry.kind);
    insert_string(&mut map, "category", &entry.category);
    map.insert(
        Value::String("tags".into()),
        Value::Sequence(entry.tags.iter().cloned().map(Value::String).collect()),
    );
    insert_string(&mut map, "status", entry.status.as_str());
    if let Some(rating) = entry.rating {
        map.insert(
            Value::String("rating".into()),
            Value::Number(serde_yaml_ng::Number::from(rating)),
        );
    }
    if let Some(current) = entry.progress_current {
        map.insert(
            Value::String("progress_current".into()),
            Value::Number(serde_yaml_ng::Number::from(current)),
        );
    }
    if let Some(total) = entry.progress_total {
        map.insert(
            Value::String("progress_total".into()),
            Value::Number(serde_yaml_ng::Number::from(total)),
        );
    }
    if entry.favorite {
        map.insert(Value::String("favorite".into()), Value::Bool(true));
    }
    if let Some(cover) = &entry.cover {
        insert_string(&mut map, "cover", cover);
    }
    if let Some(cover_source) = &entry.cover_source {
        insert_string(&mut map, "coverSource", cover_source);
    }
    if let Some(source) = &entry.source {
        insert_string(&mut map, "source", source);
    }
    insert_string(&mut map, "created", &format_date(entry.created));
    insert_string(&mut map, "updated", &format_date(entry.updated));
    insert_string(&mut map, "modifiedBy", &entry.modified_by);

    let known: Vec<String> = CANONICAL_KEYS
        .iter()
        .chain(ALIAS_KEYS.iter())
        .map(|key| key.to_ascii_lowercase())
        .collect();
    for (key, value) in unknown {
        if known.contains(&key.to_ascii_lowercase()) {
            continue;
        }
        map.insert(Value::String(key.clone()), value.clone());
    }

    let yaml = serde_yaml_ng::to_string(&Value::Mapping(map))
        .unwrap_or_default()
        .trim()
        .trim_start_matches("---")
        .trim()
        .to_string();

    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&yaml);
    out.push_str("\n---\n# ");
    out.push_str(&entry.title);
    out.push('\n');
    if !entry.notes.trim().is_empty() {
        out.push('\n');
        out.push_str(entry.notes.trim());
        out.push('\n');
    }
    out
}

pub fn format_date(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn insert_string(map: &mut Mapping, key: &str, value: &str) {
    map.insert(
        Value::String(key.into()),
        Value::String(value.to_string()),
    );
}

fn required_string(fields: &HashMap<String, Value>, key: &str) -> Result<String, CodecError> {
    string_field(fields, key).ok_or_else(|| CodecError::Invalid(format!("{key} is required")))
}

fn string_field(fields: &HashMap<String, Value>, key: &str) -> Option<String> {
    fields.get(key).and_then(|value| match value {
        Value::String(value) => {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    })
}

fn int_field(fields: &HashMap<String, Value>, key: &str) -> Result<Option<i64>, CodecError> {
    let Some(value) = fields.get(key) else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    if let Some(value) = value.as_i64() {
        return Ok(Some(value));
    }
    if let Some(value) = value.as_str()
        && value.trim().is_empty()
    {
        return Ok(None);
    }
    Err(CodecError::Invalid(format!("{key} must be an integer")))
}

fn unsigned_field(fields: &HashMap<String, Value>, key: &str) -> Result<Option<u32>, CodecError> {
    match int_field(fields, key)? {
        None => Ok(None),
        Some(value) if value >= 0 => Ok(Some(value as u32)),
        Some(_) => Err(CodecError::Invalid(format!("{key} cannot be negative"))),
    }
}

fn bool_field(fields: &HashMap<String, Value>, key: &str) -> bool {
    fields
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn read_tags(value: Option<&Value>) -> Result<Vec<String>, CodecError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.is_null() {
        return Ok(Vec::new());
    }
    if let Some(items) = value.as_sequence() {
        return Ok(items
            .iter()
            .filter_map(|item| item.as_str())
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect());
    }
    if let Some(text) = value.as_str() {
        return Ok(text
            .split([',', ';'])
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect());
    }
    Err(CodecError::Invalid("tags must be a list".into()))
}

fn read_date(value: Option<&Value>) -> Result<Option<DateTime<Utc>>, CodecError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Some(text) = value.as_str() else {
        return Err(CodecError::Invalid("dates must be strings".into()));
    };
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if let Ok(date) = DateTime::parse_from_rfc3339(text) {
        return Ok(Some(date.with_timezone(&Utc)));
    }
    for format in [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
    ] {
        if let Ok(date) = NaiveDateTime::parse_from_str(text, format) {
            return Ok(Some(date.and_utc()));
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(Some(date.and_hms_opt(0, 0, 0).unwrap().and_utc()));
    }
    Err(CodecError::Invalid(format!("invalid date: {text}")))
}

fn parse_progress(text: &str) -> (Option<u32>, Option<u32>) {
    let text = text.trim();
    if let Some((current, total)) = text.split_once('/') {
        return (
            current.trim().parse().ok(),
            total.trim().parse().ok(),
        );
    }
    match text.parse::<u32>() {
        Ok(value) => (Some(value), None),
        Err(_) => (None, None),
    }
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
            body = newline.map(|index| body[index + 1..].to_string()).unwrap_or_default();
        }
    }
    body.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates_with_millis() {
        let date = DateTime::parse_from_rfc3339("2026-12-05T10:30:00.123Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(format_date(date), "2026-12-05T10:30:00.123Z");
    }
}
