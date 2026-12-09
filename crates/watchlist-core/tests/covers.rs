use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage};
use tempfile::TempDir;
use watchlist_core::covers::image::{normalize_image, score_title};
use watchlist_core::covers::providers::{
    parse_anilist, parse_google_books, parse_itunes, parse_mangadex, parse_musicbrainz,
    parse_open_library, parse_tvmaze, parse_wikipedia,
};
use watchlist_core::covers::{CoverCandidate, CoverStore, pick_auto_cover};
use watchlist_core::model::{EntryDraft, Status};
use watchlist_core::vault::Vault;

fn png(width: u32, height: u32, color: Rgba<u8>) -> Vec<u8> {
    let image = RgbaImage::from_pixel(width, height, color);
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

fn temp_vault() -> (TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path().to_path_buf(), "device-covers".into()).unwrap();
    (dir, vault)
}

fn entry(vault: &Vault, title: &str) -> watchlist_core::model::Entry {
    vault
        .create(
            EntryDraft {
                title: title.into(),
                kind: "film".into(),
                status: Status::Planned,
                ..EntryDraft::default()
            },
            "device-covers",
        )
        .unwrap()
}

#[test]
fn normalizes_to_jpeg_and_thumbnail() {
    let source = png(1800, 2400, Rgba([200, 40, 30, 128]));
    let normalized = normalize_image(&source).unwrap();

    assert_eq!(normalized.hash.len(), 64);
    assert!(normalized.main.starts_with(&[0xff, 0xd8]));
    assert!(normalized.thumb.starts_with(&[0xff, 0xd8]));
    assert!(normalized.main.len() > normalized.thumb.len());

    let main = image::load_from_memory(&normalized.main).unwrap();
    let thumb = image::load_from_memory(&normalized.thumb).unwrap();
    assert!(main.width().max(main.height()) <= 1600);
    assert!(thumb.width().max(thumb.height()) <= 480);
}

#[test]
fn rejects_non_image_bytes() {
    assert!(normalize_image(b"not an image").is_err());
}

#[test]
fn title_scoring_is_conservative() {
    assert!(score_title("The Matrix", "The Matrix") >= 0.72);
    assert!(score_title("amelie", "Amélie") >= 0.72);
    assert!(score_title("Dune", "Dune Messiah") < 0.72);
    assert!(score_title("Dune", "Dune: Part Two") < 0.72);
}

#[test]
fn auto_pick_rejects_weak_results() {
    let weak = CoverCandidate {
        provider: "Test".into(),
        title: "Dune Messiah".into(),
        subtitle: None,
        image_url: "https://example.com/weak.jpg".into(),
        thumb_url: "https://example.com/weak-t.jpg".into(),
        source_url: None,
    };
    assert!(pick_auto_cover("Dune", &[weak]).is_none());

    let strong = CoverCandidate {
        provider: "Test".into(),
        title: "Dune".into(),
        subtitle: None,
        image_url: "https://example.com/strong.jpg".into(),
        thumb_url: "https://example.com/strong-t.jpg".into(),
        source_url: None,
    };
    assert_eq!(
        pick_auto_cover("Dune", &[strong]).unwrap().image_url,
        "https://example.com/strong.jpg"
    );
}

#[test]
fn parses_anilist_results() {
    let json = r#"{
      "data": { "Page": { "media": [{
        "id": 1,
        "title": { "english": "Cowboy Bebop", "romaji": "Cowboy Bebop" },
        "coverImage": { "extraLarge": "https://img.example/anilist-xl.jpg", "large": "https://img.example/anilist-l.jpg" },
        "siteUrl": "https://anilist.co/anime/1",
        "format": "TV"
      }] } }
    }"#;
    let candidates = parse_anilist(json);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].title, "Cowboy Bebop");
    assert_eq!(candidates[0].provider, "AniList");
    assert_eq!(candidates[0].image_url, "https://img.example/anilist-xl.jpg");
}

#[test]
fn parses_mangadex_results() {
    let json = r#"{
      "data": [{
        "id": "manga-1",
        "attributes": { "title": { "en": "Berserk" } },
        "relationships": [
          { "type": "author", "attributes": { "name": "Kentaro Miura" } },
          { "type": "cover_art", "attributes": { "fileName": "cover.jpg" } }
        ]
      }]
    }"#;
    let candidates = parse_mangadex(json);
    assert_eq!(candidates[0].title, "Berserk");
    assert_eq!(
        candidates[0].image_url,
        "https://uploads.mangadex.org/covers/manga-1/cover.jpg"
    );
    assert!(candidates[0].thumb_url.ends_with(".512.jpg"));
}

#[test]
fn parses_open_library_results() {
    let json = r#"{
      "docs": [{
        "key": "/works/OL1W",
        "title": "Dune",
        "author_name": ["Frank Herbert"],
        "cover_i": 12345,
        "first_publish_year": 1965
      }]
    }"#;
    let candidates = parse_open_library(json);
    assert_eq!(candidates[0].title, "Dune");
    assert_eq!(
        candidates[0].image_url,
        "https://covers.openlibrary.org/b/id/12345-L.jpg"
    );
    assert_eq!(candidates[0].source_url.as_deref(), Some("https://openlibrary.org/works/OL1W"));
}

#[test]
fn parses_google_books_results() {
    let json = r#"{
      "items": [{
        "volumeInfo": {
          "title": "Project Hail Mary",
          "authors": ["Andy Weir"],
          "publishedDate": "2021",
          "imageLinks": { "thumbnail": "http://books.google.com/books/content?id=x&zoom=1" },
          "infoLink": "https://books.google.com/books?id=x"
        }
      }]
    }"#;
    let candidates = parse_google_books(json);
    assert_eq!(candidates[0].title, "Project Hail Mary");
    assert!(candidates[0].image_url.starts_with("https://"));
    assert!(!candidates[0].image_url.contains("zoom=1"));
}

#[test]
fn parses_tvmaze_results() {
    let json = r#"[{
      "score": 1.0,
      "show": {
        "name": "Severance",
        "url": "https://www.tvmaze.com/shows/1/severance",
        "premiered": "2022-02-18",
        "image": {
          "medium": "https://img.example/medium.jpg",
          "original": "https://img.example/original.jpg"
        }
      }
    }]"#;
    let candidates = parse_tvmaze(json);
    assert_eq!(candidates[0].title, "Severance");
    assert_eq!(candidates[0].image_url, "https://img.example/original.jpg");
}

#[test]
fn parses_itunes_results() {
    let json = r#"{
      "results": [{
        "trackName": "Dune",
        "artworkUrl100": "https://is1.mzstatic.com/image/thumb/x/100x100bb.jpg",
        "trackViewUrl": "https://itunes.apple.com/movie/1",
        "primaryGenreName": "Sci-Fi",
        "releaseDate": "2021-10-22T00:00:00Z"
      }]
    }"#;
    let candidates = parse_itunes(json);
    assert_eq!(candidates[0].title, "Dune");
    assert!(candidates[0].image_url.contains("1200x1200bb"));
}

#[test]
fn parses_musicbrainz_results() {
    let json = r#"{
      "release-groups": [{
        "id": "rg-1",
        "title": "In Rainbows",
        "first-release-date": "2007-10-10",
        "artist-credit": [{ "name": "Radiohead" }]
      }]
    }"#;
    let candidates = parse_musicbrainz(json);
    assert_eq!(candidates[0].title, "In Rainbows");
    assert!(candidates[0].image_url.contains("coverartarchive.org"));
}

#[test]
fn parses_wikipedia_results() {
    let json = r#"{
      "query": {
        "pages": {
          "123": {
            "pageid": 123,
            "title": "Hollow Knight",
            "thumbnail": { "source": "https://img.example/thumb.jpg" },
            "original": { "source": "https://img.example/original.jpg" }
          }
        }
      }
    }"#;
    let candidates = parse_wikipedia(json);
    assert_eq!(candidates[0].title, "Hollow Knight");
    assert_eq!(candidates[0].image_url, "https://img.example/original.jpg");
}

#[test]
fn stores_cover_and_replaces_old_file() {
    let (_dir, vault) = temp_vault();
    let entry = entry(&vault, "The Matrix");
    let store = CoverStore::new(&vault, reqwest::Client::new());

    let first = store
        .set_from_bytes(entry.id, &png(900, 1200, Rgba([200, 40, 30, 255])), None)
        .unwrap();
    assert!(vault.root().join(&first.path).exists());
    assert!(vault.root().join(&first.thumb_path).exists());
    let loaded = vault.load(entry.id).unwrap();
    assert_eq!(loaded.cover.as_deref(), Some(first.path.as_str()));

    let second = store
        .set_from_bytes(entry.id, &png(900, 1200, Rgba([20, 80, 190, 255])), None)
        .unwrap();
    assert_ne!(first.hash, second.hash);
    assert!(!vault.root().join(&first.path).exists());
    assert!(vault.root().join(&second.path).exists());
    let loaded = vault.load(entry.id).unwrap();
    assert_eq!(loaded.cover.as_deref(), Some(second.path.as_str()));

    store.remove(entry.id).unwrap();
    assert!(vault.load(entry.id).unwrap().cover.is_none());
    assert!(!vault.root().join(&second.path).exists());
}
