//! Netflix viewing-history CSV import.
//! Netflix's "Viewing activity" export is a simple CSV with a `Title` column (and often a `Date` column). Titles for series look like "Stranger Things: Season 1: The Vanishing of Will Byers"; movies are plain titles. Viewing activity is watched by definition.

use crate::model::Status;
use crate::imports::{ImportError, ImportRow};
use csv::ReaderBuilder;

fn parse_csv(text: &str) -> Result<(Vec<String>, Vec<Vec<String>>), ImportError> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let headers: Vec<String> = reader.headers()?
        .iter()
        .map(|header| header.trim_start_matches('\u{feff}').to_string())
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record?;
        rows.push(record.iter().map(str::to_string).collect());
    }
    Ok((headers, rows))
}

fn column_index(headers: &[String], aliases: &[&str]) -> Option<usize> {
    headers
        .iter()
        .position(|header| {
            let normalized = header
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>();
            aliases.contains(&normalized.as_str())
        })
}

pub fn parse_netflix(text: &str) -> Result<Vec<ImportRow>, ImportError> {
    let (headers, rows) = parse_csv(text)?;
    let title_index = column_index(&headers, &["title", "name"])
        .ok_or_else(|| ImportError::Invalid("Netflix CSV needs a Title column".into()))?;
    let date_index = column_index(&headers, &["date", "watcheddate", "vieweddate"]);

    let mut parsed = Vec::new();
    for row in &rows {
        let title_str = match row.get(title_index) {
            Some(value) if !value.trim().is_empty() => value.trim().to_string(),
            _ => continue,
        };

        let kind = if title_str.contains(": Season ") {
            "series"
        } else {
            "film"
        };

        let status = Status::Completed;

        let mut imported = ImportRow::new(
            title_str.clone(),
            kind,
            "Netflix",
            status,
        );
        imported.source_key = Some(format!("netflix:{}", title_str.to_ascii_lowercase()));
        if let Some(date_index) = date_index {
            if let Some(date) = row.get(date_index) {
                let date = date.trim();
                if !date.is_empty() && !imported.notes.is_empty() {
                    imported.notes.push('\n');
                }
                imported.notes.push_str(&format!("Watched: {date}"));
            }
        }
        parsed.push(imported);
    }

    if parsed.is_empty() {
        return Err(ImportError::Invalid("Netflix CSV contains no usable rows".into()));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netflix_film_and_series_detected() {
        let csv = "Title,Date\n\"The Matrix (1999)\",10/1/2023\n\"Stranger Things: Season 1: The Vanishing of Will Byers\",10/2/2023\n";
        let rows = parse_netflix(csv).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, "film");
        assert_eq!(rows[1].kind, "series");
        assert_eq!(rows[0].status, Status::Completed);
        assert_eq!(rows[1].status, Status::Completed);
    }

    #[test]
    fn netflix_requires_title_column() {
        assert!(parse_netflix("Date\n10/1/2023\n").is_err());
    }

    #[test]
    fn netflix_date_goes_to_notes() {
        let csv = "Title,Date\n\"The Matrix\",10/1/2023\n";
        let rows = parse_netflix(csv).unwrap();
        assert!(rows[0].notes.contains("Watched: 10/1/2023"));
    }
}