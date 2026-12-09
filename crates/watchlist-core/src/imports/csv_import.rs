//! CSV and JSON list importers.

use std::collections::HashSet;

use serde_json::Value;

use crate::model::Status;

use super::{
    ImportError, ImportRow, normalize_kind, parse_bool, parse_progress, parse_rating_10,
    parse_star_rating,
};

struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn index(&self, aliases: &[&str]) -> Option<usize> {
        self.headers.iter().position(|header| {
            let normalized = normalize_header(header);
            aliases.contains(&normalized.as_str())
        })
    }

    fn cell<'a>(&self, row: &'a [String], index: Option<usize>) -> Option<&'a str> {
        index
            .and_then(|index| row.get(index))
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }

    fn header_list(&self) -> String {
        self.headers.join(", ")
    }
}

fn read_table(text: &str) -> Result<Table, ImportError> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let headers: Vec<String> = reader
        .headers()?
        .iter()
        .map(|header| header.trim_start_matches('\u{feff}').to_string())
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record?;
        rows.push(record.iter().map(str::to_string).collect());
    }
    Ok(Table { headers, rows })
}

fn normalize_header(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn status_from_text(value: &str) -> Option<Status> {
    let normalized: String = value
        .trim()
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect();
    match normalized.trim_matches('_') {
        "currently_reading" | "currently_watching" | "currently_playing" => {
            Some(Status::InProgress)
        }
        "to_read" | "to_watch" | "to_play" | "want_to_read" | "want_to_watch" => {
            Some(Status::Planned)
        }
        "did_not_finish" | "dnf" => Some(Status::Dropped),
        "on_hold" => Some(Status::OnHold),
        _ => Status::parse(value),
    }
}

fn split_tags(value: &str) -> Vec<String> {
    value
        .split([',', ';', '|'])
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_u32(value: &str) -> Option<u32> {
    value.trim().parse().ok()
}

fn progress_from_fields(
    table: &Table,
    row: &[String],
    current_index: Option<usize>,
    total_index: Option<usize>,
) -> (Option<u32>, Option<u32>) {
    let current = table
        .cell(row, current_index)
        .and_then(parse_u32);
    let total = table.cell(row, total_index).and_then(parse_u32);
    if current.is_some() || total.is_some() {
        return (current, total);
    }
    if let Some(progress) = table.cell(row, current_index) {
        return parse_progress(progress);
    }
    (None, None)
}

pub fn parse_generic(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let table = read_table(text)?;
    let title_index = table
        .index(&["title", "name", "seriestitle", "series", "item"])
        .ok_or_else(|| {
            ImportError::Invalid(format!(
                "CSV needs a title or name column. Found: {}",
                table.header_list()
            ))
        })?;
    let kind_index = table.index(&["kind", "type", "media", "mediatype"]);
    let category_index = table.index(&["category", "collection"]);
    let tags_index = table.index(&["tags", "genres", "genre", "bookshelves", "shelves"]);
    let status_index = table.index(&[
        "status",
        "shelf",
        "exclusiveshelf",
        "readstatus",
        "watchstatus",
        "state",
    ]);
    let rating_index = table.index(&["rating", "myrating", "score", "myscore", "starrating", "stars"]);
    let progress_index = table.index(&[
        "progress",
        "progresscurrent",
        "current",
        "watchedepisodes",
        "readchapters",
        "episodeswatched",
        "chaptersread",
    ]);
    let total_index = table.index(&[
        "progresstotal",
        "total",
        "episodes",
        "chapters",
        "numberofpages",
        "pages",
        "volumes",
    ]);
    let notes_index = table.index(&["notes", "review", "myreview", "comment", "description"]);
    let source_index = table.index(&["source", "url", "link", "uri", "letterboxduri"]);
    let cover_index = table.index(&["cover", "coverurl", "image", "imageurl", "poster", "posterurl", "thumbnail"]);
    let favorite_index = table.index(&["favorite", "favourite", "liked", "loved"]);

    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(title) = table.cell(row, Some(title_index)) else {
            continue;
        };
        let kind = table
            .cell(row, kind_index)
            .map(normalize_kind)
            .unwrap_or_else(|| "other".into());
        let status = table
            .cell(row, status_index)
            .and_then(status_from_text)
            .or_else(|| table.cell(row, rating_index).map(|_| Status::Completed))
            .unwrap_or(Status::Planned);
        let mut imported = ImportRow::new(title, kind, table.cell(row, category_index).unwrap_or("CSV"), status);
        if let Some(rating) = table.cell(row, rating_index) {
            imported.rating = parse_rating_10(rating);
        }
        if let Some(tags) = table.cell(row, tags_index) {
            imported.tags = split_tags(tags);
        }
        (imported.progress_current, imported.progress_total) =
            progress_from_fields(&table, row, progress_index, total_index);
        if let Some(notes) = table.cell(row, notes_index) {
            imported.notes = notes.to_string();
        }
        imported.source_url = table.cell(row, source_index).map(str::to_string);
        imported.cover_url = table.cell(row, cover_index).map(str::to_string);
        imported.source_key = imported
            .source_url
            .clone()
            .or_else(|| Some(format!("{}:{}", imported.kind, imported.title)));
        if let Some(favorite) = table.cell(row, favorite_index) {
            imported.tags.retain(|tag| tag.to_ascii_lowercase() != "favorite");
            if parse_bool(favorite) {
                imported.tags.push("favorite".into());
            }
        }
        rows.push(imported);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid("CSV contains no usable rows".into()));
    }
    Ok(rows)
}

pub fn parse_letterboxd(text: &str, file_name: Option<&str>) -> Result<Vec<ImportRow>, ImportError> {
    let table = read_table(text)?;
    let title_index = table
        .index(&["name", "title"])
        .ok_or_else(|| ImportError::Invalid("Letterboxd CSV needs a Name column".into()))?;
    let uri_index = table.index(&["letterboxduri"]);
    let rating_index = table.index(&["rating"]);
    let watched_index = table.index(&["watcheddate"]);
    let review_index = table.index(&["review"]);
    let tags_index = table.index(&["tags"]);
    let file_name = file_name.unwrap_or_default().to_ascii_lowercase();
    let file_is_watchlist = file_name.contains("watchlist");
    let file_is_watched = file_name.contains("watched")
        || file_name.contains("rating")
        || file_name.contains("diary");

    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(title) = table.cell(row, Some(title_index)) else {
            continue;
        };
        let rating_text = table.cell(row, rating_index);
        let watched = file_is_watched
            || (!file_is_watchlist
                && (table.cell(row, watched_index).is_some() || rating_text.is_some()));
        let status = if watched {
            Status::Completed
        } else {
            Status::Planned
        };
        let mut imported = ImportRow::new(title, "film", "Letterboxd", status);
        if let Some(rating) = rating_text {
            imported.rating = parse_star_rating(rating);
        }
        if let Some(tags) = table.cell(row, tags_index) {
            imported.tags = split_tags(tags);
        }
        if let Some(review) = table.cell(row, review_index) {
            imported.notes = review.to_string();
        }
        imported.source_url = table.cell(row, uri_index).map(str::to_string);
        imported.source_key = imported.source_url.clone();
        rows.push(imported);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid("Letterboxd CSV contains no usable rows".into()));
    }
    Ok(rows)
}

pub fn parse_goodreads(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let table = read_table(text)?;
    let title_index = table
        .index(&["title"])
        .ok_or_else(|| ImportError::Invalid("Goodreads CSV needs a Title column".into()))?;
    let author_index = table.index(&["author"]);
    let shelf_index = table.index(&["exclusiveshelf"]);
    let rating_index = table.index(&["myrating"]);
    let tags_index = table.index(&["bookshelves"]);
    let pages_index = table.index(&["numberofpages"]);
    let review_index = table.index(&["myreview"]);
    let isbn_index = table.index(&["isbn13", "isbn"]);

    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(title) = table.cell(row, Some(title_index)) else {
            continue;
        };
        let status = match table
            .cell(row, shelf_index)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("read") => Status::Completed,
            Some("currently-reading") | Some("currently reading") => Status::InProgress,
            _ => Status::Planned,
        };
        let mut imported = ImportRow::new(title, "book", "Goodreads", status);
        imported.rating = table
            .cell(row, rating_index)
            .and_then(parse_star_rating);
        if let Some(tags) = table.cell(row, tags_index) {
            imported.tags = split_tags(tags);
        }
        imported.progress_total = table.cell(row, pages_index).and_then(parse_u32);
        imported.source_key = table
            .cell(row, isbn_index)
            .map(|isbn| format!("isbn:{isbn}"));
        let review = table.cell(row, review_index).unwrap_or_default();
        let author = table.cell(row, author_index).unwrap_or_default();
        imported.notes = match (author.is_empty(), review.is_empty()) {
            (true, _) => review.to_string(),
            (false, true) => format!("by {author}"),
            (false, false) => format!("by {author}\n\n{review}"),
        };
        rows.push(imported);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid("Goodreads CSV contains no usable rows".into()));
    }
    Ok(rows)
}

pub fn parse_storygraph(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let table = read_table(text)?;
    let title_index = table
        .index(&["title"])
        .ok_or_else(|| ImportError::Invalid("StoryGraph CSV needs a Title column".into()))?;
    let status_index = table.index(&["readstatus", "status"]);
    let rating_index = table.index(&["starrating", "rating"]);
    let tags_index = table.index(&["tags", "moods"]);
    let review_index = table.index(&["review"]);
    let isbn_index = table.index(&["isbnuid", "isbn"]);

    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(title) = table.cell(row, Some(title_index)) else {
            continue;
        };
        let status = match table
            .cell(row, status_index)
            .map(|status| status.to_ascii_lowercase().replace([' ', '-'], "_"))
            .as_deref()
        {
            Some("read") => Status::Completed,
            Some("currently_reading") => Status::InProgress,
            Some("did_not_finish") | Some("dnf") => Status::Dropped,
            Some("paused") => Status::OnHold,
            Some("to_read") => Status::Planned,
            _ => Status::Planned,
        };
        let mut imported = ImportRow::new(title, "book", "StoryGraph", status);
        imported.rating = table
            .cell(row, rating_index)
            .and_then(parse_star_rating);
        if let Some(tags) = table.cell(row, tags_index) {
            imported.tags = split_tags(tags);
        }
        if let Some(review) = table.cell(row, review_index) {
            imported.notes = review.to_string();
        }
        imported.source_key = table.cell(row, isbn_index).map(|isbn| format!("isbn:{isbn}"));
        rows.push(imported);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid(
            "StoryGraph CSV contains no usable rows".into(),
        ));
    }
    Ok(rows)
}

pub fn parse_generic_json(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let value: Value = serde_json::from_str(text)?;
    let items = if let Some(array) = value.as_array() {
        array
    } else {
        ["items", "entries", "list", "data"]
            .iter()
            .find_map(|key| value.get(*key).and_then(Value::as_array))
            .ok_or_else(|| {
                ImportError::Invalid(
                    "JSON must be an array or an object with an items, entries, list or data array"
                        .into(),
                )
            })?
    };

    let mut rows = Vec::new();
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let title = json_string(object.get("title"))
            .or_else(|| json_string(object.get("name")))
            .unwrap_or_default();
        if title.trim().is_empty() {
            continue;
        }
        let kind = json_string(
            object
                .get("kind")
                .or_else(|| object.get("type"))
                .or_else(|| object.get("media"))
                .or_else(|| object.get("format")),
        )
        .map(|value| normalize_kind(&value))
        .unwrap_or_else(|| "other".into());
        let status = json_string(
            object
                .get("status")
                .or_else(|| object.get("shelf"))
                .or_else(|| object.get("state")),
        )
        .and_then(|value| status_from_text(&value))
        .unwrap_or(Status::Planned);
        let mut row = ImportRow::new(
            title,
            kind,
            json_string(object.get("category")).unwrap_or_else(|| "JSON".into()),
            status,
        );
        row.rating = json_string(
            object
                .get("rating")
                .or_else(|| object.get("score"))
                .or_else(|| object.get("stars")),
        )
        .and_then(|value| parse_rating_10(&value))
        .or_else(|| {
            json_number(
                object
                    .get("rating")
                    .or_else(|| object.get("score")),
            )
            .and_then(|value| parse_rating_10(&value.to_string()))
        });
        row.tags = json_tags(object.get("tags").or_else(|| object.get("genres")));
        row.notes = json_string(object.get("notes").or_else(|| object.get("review"))).unwrap_or_default();
        row.source_url = json_string(
            object
                .get("source")
                .or_else(|| object.get("url"))
                .or_else(|| object.get("link")),
        );
        row.cover_url = json_string(
            object
                .get("cover")
                .or_else(|| object.get("cover_url"))
                .or_else(|| object.get("image")),
        );
        let progress = json_string(object.get("progress"));
        if let Some(progress) = progress {
            (row.progress_current, row.progress_total) = parse_progress(&progress);
        }
        row.progress_current = row
            .progress_current
            .or_else(|| json_number(object.get("progress_current")).and_then(|v| v.parse().ok()));
        row.progress_total = row
            .progress_total
            .or_else(|| json_number(object.get("progress_total")).and_then(|v| v.parse().ok()));
        row.source_key = row
            .source_url
            .clone()
            .or_else(|| json_string(object.get("id")));
        rows.push(row);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid("JSON contains no usable entries".into()));
    }
    Ok(rows)
}

fn json_string(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(value) => {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Array(values) => {
            let joined = values
                .iter()
                .filter_map(|value| value.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            (!joined.is_empty()).then_some(joined)
        }
        _ => None,
    }
}

fn json_number(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Number(value) => Some(value.to_string()),
        Value::String(value) => Some(value.clone()),
        _ => None,
    }
}

fn json_tags(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(values)) => values
            .iter()
            .filter_map(|value| value.as_str())
            .flat_map(split_tags)
            .collect(),
        Some(Value::String(value)) => split_tags(value),
        _ => Vec::new(),
    }
}

fn imdb_kind(value: Option<&str>) -> &'static str {
    match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "tv series" | "tv mini series" | "tv mini-series" | "tv short" => "series",
        "video game" => "game",
        "podcast series" | "podcast episode" => "podcast",
        _ => "film",
    }
}

pub fn parse_imdb(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let table = read_table(text)?;
    let title_index = table
        .index(&["title"])
        .ok_or_else(|| ImportError::Invalid("IMDb CSV needs a Title column".into()))?;
    let rating_index = table.index(&["yourrating"]);
    let type_index = table.index(&["titletype"]);
    let url_index = table.index(&["url"]);
    let const_index = table.index(&["const"]);
    let genres_index = table.index(&["genres"]);

    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(title) = table.cell(row, Some(title_index)) else {
            continue;
        };
        let kind = imdb_kind(table.cell(row, type_index));
        // Ratings exports mean watched; watchlist exports have no rating column.
        let status = if rating_index.is_some() {
            Status::Completed
        } else {
            Status::Planned
        };
        let mut imported = ImportRow::new(title, kind, "IMDb", status);
        imported.rating = table
            .cell(row, rating_index)
            .and_then(parse_rating_10);
        if let Some(genres) = table.cell(row, genres_index) {
            imported.tags = split_tags(genres);
        }
        imported.source_url = table
            .cell(row, url_index)
            .map(str::to_string)
            .or_else(|| {
                table
                    .cell(row, const_index)
                    .map(|id| format!("https://www.imdb.com/title/{id}/"))
            });
        imported.source_key = table
            .cell(row, const_index)
            .map(|id| format!("imdb:{id}"))
            .or_else(|| imported.source_url.clone());
        rows.push(imported);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid(
            "IMDb CSV contains no usable rows".into(),
        ));
    }
    Ok(rows)
}

pub fn parse_trakt(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let table = read_table(text)?;
    let title_index = table
        .index(&["title", "movietitle", "showtitle", "name"])
        .ok_or_else(|| ImportError::Invalid("Trakt CSV needs a title column".into()))?;
    let type_index = table.index(&["type", "mediatype"]);
    let year_index = table.index(&["year", "movieyear", "showyear"]);
    let rating_index = table.index(&["rating", "yourrating"]);
    let watched_index = table.index(&["watchedat", "lastwatchedat", "watched"]);
    let status_index = table.index(&["status"]);
    let imdb_index = table.index(&["imdbid"]);
    let slug_index = table.index(&["slug"]);
    let notes_index = table.index(&["notes", "comment", "review"]);
    let tags_index = table.index(&["genres", "tags"]);

    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for row in &table.rows {
        let Some(title) = table.cell(row, Some(title_index)) else {
            continue;
        };
        let raw_type = table
            .cell(row, type_index)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let kind = if raw_type.contains("show") || raw_type.contains("episode") {
            "series"
        } else {
            "film"
        };
        // Episode histories repeat the show; keep one row per title/year.
        let year = table.cell(row, year_index).unwrap_or_default();
        let key = format!("{}|{year}", title.to_ascii_lowercase());
        if !seen.insert(key) {
            continue;
        }
        let watched = table.cell(row, watched_index).is_some();
        let status = if watched {
            Status::Completed
        } else if let Some(status) = table.cell(row, status_index) {
            status_from_text(status).unwrap_or(Status::Planned)
        } else {
            Status::Planned
        };
        let mut imported = ImportRow::new(title, kind, "Trakt", status);
        imported.rating = table
            .cell(row, rating_index)
            .and_then(parse_rating_10);
        if let Some(tags) = table.cell(row, tags_index) {
            imported.tags = split_tags(tags);
        }
        if let Some(notes) = table.cell(row, notes_index) {
            imported.notes = notes.to_string();
        }
        let imdb_id = table.cell(row, imdb_index);
        let slug = table.cell(row, slug_index);
        imported.source_url = imdb_id
            .map(|id| format!("https://www.imdb.com/title/{id}/"))
            .or_else(|| {
                slug.map(|slug| {
                    let section = if kind == "series" { "shows" } else { "movies" };
                    format!("https://trakt.tv/{section}/{slug}")
                })
            });
        imported.source_key = imdb_id
            .map(|id| format!("imdb:{id}"))
            .or_else(|| slug.map(|slug| format!("trakt:{slug}")))
            .or_else(|| imported.source_url.clone());
        rows.push(imported);
    }
    if rows.is_empty() {
        return Err(ImportError::Invalid(
            "Trakt CSV contains no usable rows".into(),
        ));
    }
    Ok(rows)
}
