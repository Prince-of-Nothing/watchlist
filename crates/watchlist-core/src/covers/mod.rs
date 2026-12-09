//! Cover search providers and the normalised cover store.

pub mod image;
pub mod providers;

use futures::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::model::thumb_path_for;
use crate::vault::{Vault, VaultError};
use self::image::{
    ImageError, MAX_SOURCE_BYTES, NormalizedImage, normalize_image, score_title,
    thumbnail_from_main,
};
pub use providers::{CoverSearch, CoverSearchResult, Provider};

pub const AUTO_COVER_MIN_SCORE: f64 = 0.72;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CoverCandidate {
    pub provider: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub image_url: String,
    pub thumb_url: String,
    pub source_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCover {
    pub hash: String,
    pub path: String,
    pub thumb_path: String,
    pub source_url: Option<String>,
    pub bytes: usize,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Error)]
pub enum CoverError {
    #[error("cover download failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("cover image: {0}")]
    Image(#[from] ImageError),
    #[error("vault: {0}")]
    Vault(#[from] VaultError),
    #[error("cover URL must be http or https")]
    InvalidUrl,
    #[error("cover download is larger than 20 MB")]
    TooLarge,
    #[error("cover download did not return an image")]
    NotImage,
    #[error("entry not found")]
    NotFound,
}

pub struct CoverStore<'a> {
    vault: &'a Vault,
    client: Client,
}

impl<'a> CoverStore<'a> {
    pub fn new(vault: &'a Vault, client: Client) -> Self {
        Self { vault, client }
    }

    pub async fn download(&self, url: &str) -> Result<Vec<u8>, CoverError> {
        download_cover(&self.client, url).await
    }

    pub async fn set_from_url(
        &self,
        entry_id: Uuid,
        url: &str,
    ) -> Result<StoredCover, CoverError> {
        let bytes = self.download(url).await?;
        self.set_from_bytes(entry_id, &bytes, Some(url.to_string()))
    }

    pub fn set_from_bytes(
        &self,
        entry_id: Uuid,
        bytes: &[u8],
        source_url: Option<String>,
    ) -> Result<StoredCover, CoverError> {
        let normalized = normalize_image(bytes)?;
        let path = self
            .vault
            .write_cover(&normalized.hash, &normalized.main, Some(&normalized.thumb))?;
        let mut entry = self
            .vault
            .load(entry_id)
            .map_err(|error| match error {
                VaultError::NotFound(_) => CoverError::NotFound,
                other => CoverError::Vault(other),
            })?;
        entry.cover = Some(path.clone());
        entry.cover_source = source_url.clone();
        entry.edited_by(self.vault.device_id());
        self.vault.save(&mut entry)?;

        Ok(stored(&normalized, source_url))
    }

    pub fn remove(&self, entry_id: Uuid) -> Result<(), CoverError> {
        let mut entry = self
            .vault
            .load(entry_id)
            .map_err(|error| match error {
                VaultError::NotFound(_) => CoverError::NotFound,
                other => CoverError::Vault(other),
            })?;
        entry.cover = None;
        entry.cover_source = None;
        entry.edited_by(self.vault.device_id());
        self.vault.save(&mut entry)?;
        Ok(())
    }

    pub fn read(&self, hash: &str, thumb: bool) -> Result<Vec<u8>, CoverError> {
        if !thumb {
            return Ok(self.vault.read_cover(hash, false)?);
        }
        match self.vault.read_cover(hash, true) {
            Ok(bytes) => Ok(bytes),
            Err(_) => {
                let main = self.vault.read_cover(hash, false)?;
                let thumb = thumbnail_from_main(&main)?;
                self.vault.write_cover(hash, &main, Some(&thumb))?;
                Ok(thumb)
            }
        }
    }

    pub fn ensure_thumb(&self, hash: &str) -> Result<(), CoverError> {
        if self.vault.cover_abs_path(hash, true)?.exists() {
            return Ok(());
        }
        let main = self.vault.read_cover(hash, false)?;
        let thumb = thumbnail_from_main(&main)?;
        self.vault.write_cover(hash, &main, Some(&thumb))?;
        Ok(())
    }
}

pub async fn download_cover(client: &Client, url: &str) -> Result<Vec<u8>, CoverError> {
    let parsed = reqwest::Url::parse(url).map_err(|_| CoverError::InvalidUrl)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoverError::InvalidUrl);
    }

    let response = client.get(parsed).send().await?;
    let response = response.error_for_status()?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_SOURCE_BYTES as u64)
    {
        return Err(CoverError::TooLarge);
    }
    if let Some(content_type) = response.headers().get(reqwest::header::CONTENT_TYPE)
        && let Ok(content_type) = content_type.to_str()
        && !content_type.starts_with("image/")
        && !content_type.starts_with("application/octet-stream")
    {
        return Err(CoverError::NotImage);
    }

    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if bytes.len() + chunk.len() > MAX_SOURCE_BYTES {
            return Err(CoverError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn stored(normalized: &NormalizedImage, source_url: Option<String>) -> StoredCover {
    let path = format!("covers/{}/{}.jpg", &normalized.hash[..2], normalized.hash);
    StoredCover {
        hash: normalized.hash.clone(),
        thumb_path: thumb_path_for(&path),
        path,
        source_url,
        bytes: normalized.main.len(),
        width: normalized.width,
        height: normalized.height,
    }
}

pub fn pick_auto_cover(query: &str, candidates: &[CoverCandidate]) -> Option<CoverCandidate> {
    let mut best: Option<(f64, &CoverCandidate)> = None;
    for candidate in candidates {
        let score = score_title(query, &candidate.title);
        if score < AUTO_COVER_MIN_SCORE {
            continue;
        }
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, candidate));
        }
    }
    best.map(|(_, candidate)| candidate.clone())
}

pub fn cover_hash_from_path(path: &str) -> Option<String> {
    let filename = path.rsplit('/').next()?.strip_suffix(".jpg")?;
    let filename = filename.strip_suffix(".t").unwrap_or(filename);
    (filename.len() == 64 && filename.chars().all(|character| character.is_ascii_hexdigit()))
        .then(|| filename.to_string())
}
