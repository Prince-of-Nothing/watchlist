use std::fs;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use watchlist_core::imports::{
    ImportOptions, ImportSource, anilist, apply_import, build_preview, csv_import, kitsu, mal,
    old_vault, preview_import,
};
use watchlist_core::model::{EntryDraft, Status};
use watchlist_core::vault::Vault;

fn temp_vault() -> (TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path().to_path_buf(), "device-import".into()).unwrap();
    (dir, vault)
}

#[test]
fn generic_csv_handles_quotes_crlf_and_mapping() {
    let csv = "Title,Type,Status,Rating,Tags,Progress,Cover,Source,Notes\r\n\
               The Matrix,film,watched,9,\"cyberpunk, rewatch\",1/1,https://img.example/matrix.jpg,https://example.com/matrix,\"A \"\"great\"\" film, really\"\r\n\
               Dune,book,planned,,sci-fi,,,,\r\n";
    let rows = csv_import::parse_generic(csv).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].title, "The Matrix");
    assert_eq!(rows[0].kind, "film");
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].rating, Some(9));
    assert_eq!(rows[0].tags, vec!["cyberpunk", "rewatch"]);
    assert_eq!(rows[0].progress_current, Some(1));
    assert_eq!(rows[0].progress_total, Some(1));
    assert_eq!(rows[0].notes, "A \"great\" film, really");
    assert_eq!(rows[1].status, Status::Planned);
}

#[test]
fn letterboxd_watchlist_and_watched_are_distinct() {
    let watchlist = "Date,Name,Year,Letterboxd URI\n2026-01-01,Dune,2021,https://boxd.it/1\n";
    let planned = csv_import::parse_letterboxd(watchlist, Some("watchlist.csv")).unwrap();
    assert_eq!(planned[0].status, Status::Planned);
    assert_eq!(planned[0].kind, "film");

    let watched = "Date,Name,Year,Letterboxd URI,Rating\n2026-01-01,Dune,2021,https://boxd.it/1,4.5\n";
    let completed = csv_import::parse_letterboxd(watched, Some("watched.csv")).unwrap();
    assert_eq!(completed[0].status, Status::Completed);
    assert_eq!(completed[0].rating, Some(9));
}

#[test]
fn goodreads_maps_shelf_rating_and_pages() {
    let csv = "Title,Author,My Rating,Exclusive Shelf,Bookshelves,Number of Pages,My Review,ISBN13\n\
               Dune,Frank Herbert,5,read,\"sci-fi, classic\",412,\"Loved it\",9780441013593\n\
               Project Hail Mary,Andy Weir,0,currently-reading,sci-fi,496,,9780593135204\n";
    let rows = csv_import::parse_goodreads(csv).unwrap();
    assert_eq!(rows[0].kind, "book");
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].rating, Some(10));
    assert_eq!(rows[0].progress_total, Some(412));
    assert_eq!(rows[0].tags, vec!["sci-fi", "classic"]);
    assert!(rows[0].notes.contains("Frank Herbert"));
    assert!(rows[0].notes.contains("Loved it"));
    assert_eq!(rows[1].status, Status::InProgress);
    assert_eq!(rows[1].rating, None);
}

#[test]
fn storygraph_maps_dropped_and_stars() {
    let csv = "Title,Authors,Read Status,Star Rating,Tags,Review,ISBN/UID\n\
               The Hobbit,J.R.R. Tolkien,did-not-finish,5,\"fantasy, classic\",Not for me,9780261102217\n";
    let rows = csv_import::parse_storygraph(csv).unwrap();
    assert_eq!(rows[0].status, Status::Dropped);
    assert_eq!(rows[0].rating, Some(10));
    assert_eq!(rows[0].tags, vec!["fantasy", "classic"]);
}

#[test]
fn imdb_ratings_and_watchlist_map() {
    let ratings = "Const,Your Rating,Title,Year,URL,Title Type,Genres\n\
        tt0133093,10,The Matrix,1999,https://www.imdb.com/title/tt0133093/,Movie,\"Action, Sci-Fi\"\n\
        tt0944947,9,Game of Thrones,2011,https://www.imdb.com/title/tt0944947/,TV Series,\"Action, Drama\"\n";
    let rows = csv_import::parse_imdb(ratings).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].rating, Some(10));
    assert_eq!(rows[0].kind, "film");
    assert_eq!(rows[0].tags, vec!["Action", "Sci-Fi"]);
    assert_eq!(rows[1].kind, "series");
    assert_eq!(rows[1].source_key.as_deref(), Some("imdb:tt0944947"));

    let watchlist = "Const,Title,Year,URL,Title Type\n\
        tt1160419,Dune,2021,https://www.imdb.com/title/tt1160419/,Movie\n";
    let rows = csv_import::parse_imdb(watchlist).unwrap();
    assert_eq!(rows[0].status, Status::Planned);
    assert_eq!(rows[0].rating, None);
}

#[test]
fn trakt_watched_and_list_rows_dedupe() {
    let watched = "watched_at,type,title,year,rating,imdb_id,slug,genres,notes\n\
        2026-01-01T00:00:00Z,movie,The Matrix,1999,9,tt0133093,the-matrix,\"Action, Sci-Fi\",rewatch\n\
        2026-01-02T00:00:00Z,movie,The Matrix,1999,9,tt0133093,the-matrix,\"Action, Sci-Fi\",rewatch\n\
        2026-01-03T00:00:00Z,episode,Breaking Bad,2008,10,tt0903747,breaking-bad,Drama,\n";
    let rows = csv_import::parse_trakt(watched).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].rating, Some(9));
    assert_eq!(rows[0].kind, "film");
    assert_eq!(
        rows[0].source_url.as_deref(),
        Some("https://www.imdb.com/title/tt0133093/")
    );
    assert_eq!(rows[1].title, "Breaking Bad");
    assert_eq!(rows[1].kind, "series");

    let list = "title,year,type,listed_at,slug\nDune,2021,movie,2026-01-01T00:00:00Z,dune\n";
    let rows = csv_import::parse_trakt(list).unwrap();
    assert_eq!(rows[0].status, Status::Planned);
    assert_eq!(
        rows[0].source_url.as_deref(),
        Some("https://trakt.tv/movies/dune")
    );
}

#[test]
fn generic_json_maps_entries() {
    let json = r#"{
      "items": [{
        "title": "Hollow Knight",
        "kind": "game",
        "status": "completed",
        "rating": 9,
        "tags": ["metroidvania"],
        "progress": "112%",
        "cover_url": "https://img.example/hk.jpg",
        "source": "https://example.com/hk",
        "notes": "Silksong when?"
      }]
    }"#;
    let rows = csv_import::parse_generic_json(json).unwrap();
    assert_eq!(rows[0].title, "Hollow Knight");
    assert_eq!(rows[0].kind, "game");
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].rating, Some(9));
    assert_eq!(rows[0].progress_current, Some(112));
    assert_eq!(rows[0].tags, vec!["metroidvania"]);
}

#[test]
fn anilist_payload_maps_anime() {
    let json = r#"{
      "data": {
        "anime": { "lists": [{ "entries": [{
          "status": "COMPLETED", "score": 9, "progress": 26,
          "media": { "id": 1, "siteUrl": "https://anilist.co/anime/1", "format": "TV", "episodes": 26, "genres": ["Action"], "title": { "english": "Cowboy Bebop" }, "coverImage": { "extraLarge": "https://img.example/xl.jpg" } }
        }] }] },
        "manga": { "lists": [] }
      }
    }"#;
    let rows = anilist::parse_payload(json);
    assert_eq!(rows[0].title, "Cowboy Bebop");
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].progress_total, Some(26));
    assert_eq!(rows[0].source_url.as_deref(), Some("https://anilist.co/anime/1"));
}

#[test]
fn kitsu_payload_maps_anime() {
    let json = r#"{
      "data": [{ "attributes": { "status": "current", "ratingTwenty": 18, "progress": 5 },
        "relationships": { "media": { "data": { "id": "10", "type": "anime" } } } }],
      "included": [{ "id": "10", "type": "anime", "attributes": {
        "canonicalTitle": "Cowboy Bebop", "subtype": "TV", "slug": "cowboy-bebop", "episodeCount": 26,
        "posterImage": { "large": "https://img.example/large.jpg" } } }]
    }"#;
    let rows = kitsu::parse_page(json);
    assert_eq!(rows[0].rating, Some(9));
    assert_eq!(rows[0].progress_current, Some(5));
}

#[test]
fn mal_xml_maps_extended_fields() {
    let xml = r#"<?xml version="1.0"?><myanimelist><anime>
      <series_animedb_id>1</series_animedb_id><series_title>Cowboy Bebop</series_title>
      <series_type>TV</series_type><series_episodes>26</series_episodes>
      <my_watched_episodes>26</my_watched_episodes><my_score>9</my_score><my_status>2</my_status>
    </anime></myanimelist>"#;
    let rows = mal::parse(xml).unwrap();
    assert_eq!(rows[0].kind, "anime");
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].rating, Some(9));
}

#[test]
fn old_vault_directory_finds_local_cover() {
    let (dir, _vault) = temp_vault();
    let old_root = dir.path().join("old-vault");
    fs::create_dir_all(old_root.join("entries")).unwrap();
    fs::create_dir_all(old_root.join("covers")).unwrap();
    fs::write(old_root.join("covers/0007.jpg"), b"not really an image").unwrap();
    fs::write(
        old_root.join("entries/0007-the-matrix.md"),
        r#"---
id: 7
title: The Matrix
kind: Film
category: Science fiction
status: consumed
rating: 9
cover: covers/0007.jpg
---

# The Matrix

Watched again.
"#,
    )
    .unwrap();

    let rows = old_vault::parse_dir(&old_root).unwrap();
    assert_eq!(rows[0].title, "The Matrix");
    assert_eq!(rows[0].status, Status::Completed);
    assert!(rows[0].local_cover.as_deref().unwrap().ends_with("0007.jpg"));
}

#[tokio::test]
async fn preview_marks_duplicates_and_apply_writes_entries() {
    let (_dir, vault) = temp_vault();
    vault
        .create(
            EntryDraft {
                title: "Dune".into(),
                kind: "book".into(),
                ..EntryDraft::default()
            },
            "device-import",
        )
        .unwrap();

    let csv = "Title,Type,Status\nDune,book,read\nDune Messiah,book,planned\n";
    let existing = vault.scan().unwrap().entries;
    let preview = preview_import(ImportSource::GenericCsv, csv, &existing, None)
        .await
        .unwrap();
    assert_eq!(preview.new_count, 1);
    assert_eq!(preview.duplicate_count, 1);
    assert!(preview.rows[0].duplicate);
    assert!(!preview.rows[1].duplicate);

    let report = apply_import(
        &vault,
        preview.rows.iter().map(|row| row.row.clone()).collect(),
        &ImportOptions {
            include_duplicates: false,
            device_id: "device-import".into(),
        },
    )
    .unwrap();
    assert_eq!(report.created, 1);
    assert_eq!(report.skipped, 1);
    assert!(vault
        .scan()
        .unwrap()
        .entries
        .iter()
        .any(|entry| entry.title == "Dune Messiah"));
    assert!(!vault.meta_dir().join("import-journal.json").exists());
}

#[test]
fn imports_four_hundred_rows_within_budget() {
    const COUNT: usize = 400;
    let (_dir, vault) = temp_vault();
    let mut csv = String::from("Title,Type,Status,Tags\n");
    for index in 0..COUNT {
        csv.push_str(&format!("Import {index:04},film,planned,stress\n"));
    }

    let start = Instant::now();
    let preview = build_preview(
        ImportSource::GenericCsv,
        csv_import::parse_generic(&csv).unwrap(),
        &vault.scan().unwrap().entries,
    );
    assert_eq!(preview.new_count, COUNT);
    let report = apply_import(
        &vault,
        preview.rows.into_iter().map(|row| row.row).collect(),
        &ImportOptions {
            include_duplicates: false,
            device_id: "device-import".into(),
        },
    )
    .unwrap();
    let elapsed = start.elapsed();

    assert_eq!(report.created, COUNT);
    assert_eq!(vault.scan().unwrap().entries.len(), COUNT);
    let index = std::fs::read_to_string(vault.root().join("index.md")).unwrap();
    assert!(
        index.contains("Import 0399"),
        "index was not rebuilt after the import"
    );
    println!("imported {COUNT} rows in {elapsed:?}");
    assert!(
        elapsed < Duration::from_secs(30),
        "400-row import took {elapsed:?}"
    );
}

#[test]
fn apply_can_include_duplicates_when_asked() {
    let (_dir, vault) = temp_vault();
    vault
        .create(
            EntryDraft {
                title: "Dune".into(),
                kind: "book".into(),
                ..EntryDraft::default()
            },
            "device-import",
        )
        .unwrap();
    let preview = build_preview(
        ImportSource::GenericCsv,
        csv_import::parse_generic("Title,Type\nDune,book\n").unwrap(),
        &vault.scan().unwrap().entries,
    );
    let report = apply_import(
        &vault,
        preview.rows.into_iter().map(|row| row.row).collect(),
        &ImportOptions {
            include_duplicates: true,
            device_id: "device-import".into(),
        },
    )
    .unwrap();
    assert_eq!(report.created, 1);
}
