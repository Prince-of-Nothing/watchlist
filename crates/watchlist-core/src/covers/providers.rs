//! Keyless cover search providers.

use std::time::Duration;

use futures::future::join_all;
use reqwest::Client;
use serde_json::Value;

use super::CoverCandidate;

pub const USER_AGENT: &str = "Watchlist/0.1 (personal media library; watchlist@localhost)";
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    AniList,
    MangaDex,
    OpenLibrary,
    GoogleBooks,
    TvMaze,
    ITunes,
    MusicBrainz,
    Wikipedia,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Provider::AniList => "AniList",
            Provider::MangaDex => "MangaDex",
            Provider::OpenLibrary => "Open Library",
            Provider::GoogleBooks => "Google Books",
            Provider::TvMaze => "TVMaze",
            Provider::ITunes => "iTunes",
            Provider::MusicBrainz => "MusicBrainz",
            Provider::Wikipedia => "Wikipedia",
        }
    }

    pub fn for_kind(kind: &str) -> Vec<Provider> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "anime" => vec![Provider::AniList, Provider::ITunes, Provider::Wikipedia],
            "manga" => vec![Provider::MangaDex, Provider::AniList],
            "book" | "books" | "novel" | "comic" => {
                vec![Provider::OpenLibrary, Provider::GoogleBooks]
            }
            "series" | "tv" | "show" | "shows" => vec![Provider::TvMaze, Provider::ITunes],
            "film" | "movie" | "movies" => vec![Provider::ITunes, Provider::Wikipedia],
            "music" | "album" | "albums" => vec![Provider::MusicBrainz, Provider::ITunes],
            "podcast" => vec![Provider::ITunes, Provider::Wikipedia],
            "game" | "games" => vec![Provider::Wikipedia, Provider::ITunes],
            _ => vec![
                Provider::Wikipedia,
                Provider::ITunes,
                Provider::OpenLibrary,
                Provider::TvMaze,
            ],
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverSearchResult {
    pub candidates: Vec<CoverCandidate>,
    pub issues: Vec<String>,
}

#[derive(Clone)]
pub struct CoverSearch {
    client: Client,
}

impl CoverSearch {
    pub fn new() -> Self {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_default();
        Self { client }
    }

    pub fn with_client(client: Client) -> Self {
        Self { client }
    }

    pub async fn search(&self, query: &str, kind: &str) -> CoverSearchResult {
        let query = query.trim();
        if query.is_empty() {
            return CoverSearchResult {
                candidates: Vec::new(),
                issues: Vec::new(),
            };
        }

        let providers = Provider::for_kind(kind);
        let searches = providers.iter().map(|provider| {
            let provider = *provider;
            let client = self.client.clone();
            async move {
                let result = tokio::time::timeout(
                    PROVIDER_TIMEOUT,
                    search_provider(&client, provider, query, kind),
                )
                .await;
                (provider, result)
            }
        });

        let mut candidates = Vec::new();
        let mut issues = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (provider, result) in join_all(searches).await {
            match result {
                Ok(Ok(mut found)) => {
                    for candidate in found.drain(..) {
                        if seen.insert(candidate.image_url.clone()) {
                            candidates.push(candidate);
                        }
                    }
                }
                Ok(Err(error)) => issues.push(format!("{}: {error}", provider.name())),
                Err(_) => issues.push(format!("{}: timed out", provider.name())),
            }
        }

        CoverSearchResult { candidates, issues }
    }
}

impl Default for CoverSearch {
    fn default() -> Self {
        Self::new()
    }
}

async fn search_provider(
    client: &Client,
    provider: Provider,
    query: &str,
    kind: &str,
) -> Result<Vec<CoverCandidate>, String> {
    match provider {
        Provider::AniList => search_anilist(client, query, kind).await,
        Provider::MangaDex => search_mangadex(client, query).await,
        Provider::OpenLibrary => search_open_library(client, query).await,
        Provider::GoogleBooks => search_google_books(client, query).await,
        Provider::TvMaze => search_tvmaze(client, query).await,
        Provider::ITunes => search_itunes(client, query, kind).await,
        Provider::MusicBrainz => search_musicbrainz(client, query).await,
        Provider::Wikipedia => search_wikipedia(client, query).await,
    }
}

async fn search_anilist(
    client: &Client,
    query: &str,
    kind: &str,
) -> Result<Vec<CoverCandidate>, String> {
    let media_type = if kind.to_ascii_lowercase().contains("manga") {
        "MANGA"
    } else {
        "ANIME"
    };
    let body = serde_json::json!({
        "query": r#"
            query ($q: String, $type: MediaType) {
              Page(perPage: 12) {
                media(search: $q, type: $type) {
                  id
                  title { english romaji native }
                  coverImage { extraLarge large }
                  siteUrl
                  format
                }
              }
            }
        "#,
        "variables": { "q": query, "type": media_type },
    });
    let text = client
        .post("https://graphql.anilist.co")
        .json(&body)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_anilist(&text))
}

async fn search_mangadex(client: &Client, query: &str) -> Result<Vec<CoverCandidate>, String> {
    let text = client
        .get("https://api.mangadex.org/manga")
        .query(&[
            ("title", query),
            ("limit", "12"),
            ("includes[]", "cover_art"),
            ("contentRating[]", "safe"),
            ("contentRating[]", "suggestive"),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_mangadex(&text))
}

async fn search_open_library(client: &Client, query: &str) -> Result<Vec<CoverCandidate>, String> {
    let text = client
        .get("https://openlibrary.org/search.json")
        .query(&[
            ("title", query),
            ("limit", "12"),
            (
                "fields",
                "key,title,author_name,cover_i,first_publish_year",
            ),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_open_library(&text))
}

async fn search_google_books(client: &Client, query: &str) -> Result<Vec<CoverCandidate>, String> {
    let text = client
        .get("https://www.googleapis.com/books/v1/volumes")
        .query(&[
            ("q", query),
            ("maxResults", "12"),
            ("printType", "books"),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_google_books(&text))
}

async fn search_tvmaze(client: &Client, query: &str) -> Result<Vec<CoverCandidate>, String> {
    let text = client
        .get("https://api.tvmaze.com/search/shows")
        .query(&[("q", query)])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_tvmaze(&text))
}

async fn search_itunes(
    client: &Client,
    query: &str,
    kind: &str,
) -> Result<Vec<CoverCandidate>, String> {
    let (media, entity) = match kind.to_ascii_lowercase().as_str() {
        "series" | "tv" | "show" | "shows" | "anime" => ("tvShow", "tvShow"),
        "music" | "album" | "albums" => ("music", "album"),
        "podcast" => ("podcast", "podcast"),
        _ => ("movie", "movie"),
    };
    let text = client
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", query),
            ("limit", "12"),
            ("media", media),
            ("entity", entity),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_itunes(&text))
}

async fn search_musicbrainz(client: &Client, query: &str) -> Result<Vec<CoverCandidate>, String> {
    let escaped = query.replace('"', " ");
    let text = client
        .get("https://musicbrainz.org/ws/2/release-group/")
        .query(&[
            ("query", format!("releasegroup:\"{escaped}\"")),
            ("fmt", "json".to_string()),
            ("limit", "12".to_string()),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_musicbrainz(&text))
}

async fn search_wikipedia(client: &Client, query: &str) -> Result<Vec<CoverCandidate>, String> {
    let text = client
        .get("https://en.wikipedia.org/w/api.php")
        .query(&[
            ("action", "query"),
            ("generator", "search"),
            ("gsrsearch", query),
            ("gsrlimit", "10"),
            ("prop", "pageimages"),
            ("piprop", "thumbnail|original"),
            ("pithumbsize", "800"),
            ("format", "json"),
            ("origin", "*"),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    Ok(parse_wikipedia(&text))
}

pub fn parse_anilist(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.pointer("/data/Page/media")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let title = ["english", "romaji", "native"]
                        .iter()
                        .find_map(|key| item.pointer(&format!("/title/{key}")).and_then(Value::as_str))
                        .filter(|title| !title.trim().is_empty())?;
                    let image = item
                        .pointer("/coverImage/extraLarge")
                        .and_then(Value::as_str)
                        .or_else(|| item.pointer("/coverImage/large").and_then(Value::as_str))?;
                    Some(CoverCandidate {
                        provider: "AniList".into(),
                        title: title.into(),
                        subtitle: item
                            .get("format")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        image_url: image.into(),
                        thumb_url: image.into(),
                        source_url: item
                            .get("siteUrl")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_mangadex(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.get("data")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = item.get("id")?.as_str()?;
                    let title = item
                        .pointer("/attributes/title")
                        .and_then(Value::as_object)
                        .and_then(|titles| {
                            ["en", "ja-ro", "ja"].iter().find_map(|key| {
                                titles.get(*key).and_then(Value::as_str)
                            })
                        })
                        .filter(|title| !title.trim().is_empty())?;
                    let filename = item
                        .get("relationships")?
                        .as_array()?
                        .iter()
                        .find(|relationship| relationship.get("type").and_then(Value::as_str) == Some("cover_art"))?
                        .pointer("/attributes/fileName")?
                        .as_str()?;
                    let base = format!("https://uploads.mangadex.org/covers/{id}/{filename}");
                    Some(CoverCandidate {
                        provider: "MangaDex".into(),
                        title: title.into(),
                        subtitle: Some("Manga".into()),
                        image_url: base.clone(),
                        thumb_url: format!("{base}.512.jpg"),
                        source_url: Some(format!("https://mangadex.org/title/{id}")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_open_library(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.get("docs")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let title = item.get("title")?.as_str()?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let cover_id = item.get("cover_i")?.as_i64()?;
                    let key = item.get("key").and_then(Value::as_str).unwrap_or_default();
                    let author = item
                        .get("author_name")
                        .and_then(Value::as_array)
                        .and_then(|authors| authors.first())
                        .and_then(Value::as_str);
                    let year = item
                        .get("first_publish_year")
                        .and_then(Value::as_i64)
                        .map(|year| year.to_string());
                    Some(CoverCandidate {
                        provider: "Open Library".into(),
                        title: title.into(),
                        subtitle: author.map(|author| match &year {
                            Some(year) => format!("{author} · {year}"),
                            None => author.to_string(),
                        }),
                        image_url: format!("https://covers.openlibrary.org/b/id/{cover_id}-L.jpg"),
                        thumb_url: format!("https://covers.openlibrary.org/b/id/{cover_id}-M.jpg"),
                        source_url: (!key.is_empty())
                            .then(|| format!("https://openlibrary.org{key}")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_google_books(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let info = item.get("volumeInfo")?;
                    let title = info.get("title")?.as_str()?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let image = info
                        .pointer("/imageLinks/large")
                        .and_then(Value::as_str)
                        .or_else(|| info.pointer("/imageLinks/medium").and_then(Value::as_str))
                        .or_else(|| info.pointer("/imageLinks/thumbnail").and_then(Value::as_str))?;
                    let image = image
                        .replace("http://", "https://")
                        .replace("&zoom=1", "&zoom=0");
                    let authors = info
                        .get("authors")
                        .and_then(Value::as_array)
                        .map(|authors| {
                            authors
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
                    let year = info.get("publishedDate").and_then(Value::as_str);
                    let subtitle = match (authors.is_empty(), year) {
                        (false, Some(year)) => Some(format!(
                            "{} · {}",
                            authors,
                            &year[..year.len().min(4)]
                        )),
                        (false, None) => Some(authors),
                        (true, Some(year)) => Some(year[..year.len().min(4)].to_string()),
                        (true, None) => None,
                    };
                    Some(CoverCandidate {
                        provider: "Google Books".into(),
                        title: title.into(),
                        subtitle,
                        image_url: image.clone(),
                        thumb_url: image,
                        source_url: info.get("infoLink").and_then(Value::as_str).map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_tvmaze(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let show = item.get("show")?;
                    let title = show.get("name")?.as_str()?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let image = show
                        .pointer("/image/original")
                        .and_then(Value::as_str)
                        .or_else(|| show.pointer("/image/medium").and_then(Value::as_str))?;
                    let thumb = show
                        .pointer("/image/medium")
                        .and_then(Value::as_str)
                        .unwrap_or(image);
                    Some(CoverCandidate {
                        provider: "TVMaze".into(),
                        title: title.into(),
                        subtitle: show
                            .get("premiered")
                            .and_then(Value::as_str)
                            .map(|date| date[..date.len().min(4)].to_string()),
                        image_url: image.into(),
                        thumb_url: thumb.into(),
                        source_url: show.get("url").and_then(Value::as_str).map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_itunes(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.get("results")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let title = item
                        .get("trackName")
                        .and_then(Value::as_str)
                        .or_else(|| item.get("collectionName").and_then(Value::as_str))?
                        .trim();
                    if title.is_empty() {
                        return None;
                    }
                    let artwork = item.get("artworkUrl100")?.as_str()?;
                    let image = artwork.replace("100x100bb", "1200x1200bb");
                    let thumb = artwork.replace("100x100bb", "300x300bb");
                    let year = item
                        .get("releaseDate")
                        .and_then(Value::as_str)
                        .map(|date| date[..date.len().min(4)].to_string());
                    let genre = item.get("primaryGenreName").and_then(Value::as_str);
                    let subtitle = match (genre, year) {
                        (Some(genre), Some(year)) => Some(format!("{genre} · {year}")),
                        (Some(genre), None) => Some(genre.to_string()),
                        (None, Some(year)) => Some(year),
                        (None, None) => None,
                    };
                    Some(CoverCandidate {
                        provider: "iTunes".into(),
                        title: title.into(),
                        subtitle,
                        image_url: image,
                        thumb_url: thumb,
                        source_url: item
                            .get("trackViewUrl")
                            .and_then(Value::as_str)
                            .or_else(|| item.get("collectionViewUrl").and_then(Value::as_str))
                            .map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_musicbrainz(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    json.get("release-groups")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = item.get("id")?.as_str()?;
                    let title = item.get("title")?.as_str()?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let artist = item
                        .get("artist-credit")
                        .and_then(Value::as_array)
                        .and_then(|artists| artists.first())
                        .and_then(|artist| artist.get("name"))
                        .and_then(Value::as_str);
                    let year = item
                        .get("first-release-date")
                        .and_then(Value::as_str)
                        .map(|date| date[..date.len().min(4)].to_string());
                    let subtitle = match (artist, year) {
                        (Some(artist), Some(year)) => Some(format!("{artist} · {year}")),
                        (Some(artist), None) => Some(artist.to_string()),
                        (None, Some(year)) => Some(year),
                        (None, None) => None,
                    };
                    Some(CoverCandidate {
                        provider: "MusicBrainz".into(),
                        title: title.into(),
                        subtitle,
                        image_url: format!("https://coverartarchive.org/release-group/{id}/front-1200"),
                        thumb_url: format!("https://coverartarchive.org/release-group/{id}/front-250"),
                        source_url: Some(format!("https://musicbrainz.org/release-group/{id}")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_wikipedia(text: &str) -> Vec<CoverCandidate> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(pages) = json.pointer("/query/pages").and_then(Value::as_object) else {
        return Vec::new();
    };
    pages
        .values()
        .filter_map(|page| {
            let title = page.get("title")?.as_str()?.trim();
            if title.is_empty() {
                return None;
            }
            let image = page
                .pointer("/original/source")
                .and_then(Value::as_str)
                .or_else(|| page.pointer("/thumbnail/source").and_then(Value::as_str))?;
            if image.to_ascii_lowercase().ends_with(".svg") {
                return None;
            }
            let thumb = page
                .pointer("/thumbnail/source")
                .and_then(Value::as_str)
                .unwrap_or(image);
            Some(CoverCandidate {
                provider: "Wikipedia".into(),
                title: title.into(),
                subtitle: Some("Wikipedia".into()),
                image_url: image.into(),
                thumb_url: thumb.into(),
                source_url: page
                    .get("pageid")
                    .and_then(Value::as_i64)
                    .map(|id| format!("https://en.wikipedia.org/?curid={id}")),
            })
        })
        .collect()
}
