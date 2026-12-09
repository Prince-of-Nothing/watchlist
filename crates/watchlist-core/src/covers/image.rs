//! Cover image normalisation and thumbnail generation.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ExtendedColorType, ImageReader, Limits, Rgb, RgbImage};
use sha2::{Digest, Sha256};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

pub const MAX_SOURCE_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 40_000_000;
pub const MAIN_EDGE: u32 = 1600;
pub const THUMB_EDGE: u32 = 480;

#[derive(Debug, Error)]
pub enum ImageError {
    #[error("image is larger than 20 MB")]
    TooLarge,
    #[error("image has too many pixels")]
    TooManyPixels,
    #[error("image format is not supported: {0}")]
    Unsupported(String),
    #[error("could not decode image: {0}")]
    Decode(String),
    #[error("could not encode image: {0}")]
    Encode(String),
}

#[derive(Clone, Debug)]
pub struct NormalizedImage {
    pub main: Vec<u8>,
    pub thumb: Vec<u8>,
    pub hash: String,
    pub width: u32,
    pub height: u32,
}

pub fn normalize_image(bytes: &[u8]) -> Result<NormalizedImage, ImageError> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(ImageError::TooLarge);
    }

    let orientation = exif_orientation(bytes);
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| ImageError::Decode(error.to_string()))?;
    if reader.format().is_none() {
        return Err(ImageError::Unsupported("unknown format".into()));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|error| ImageError::Decode(error.to_string()))?;
    if u64::from(image.width()) * u64::from(image.height()) > MAX_PIXELS {
        return Err(ImageError::TooManyPixels);
    }

    let image = apply_orientation(image, orientation);
    let image = flatten_on_white(image);
    let main_image = fit_within(image, MAIN_EDGE);
    let width = main_image.width();
    let height = main_image.height();
    let main = encode_jpeg(&main_image, 88)?;
    let thumb_image = fit_within(main_image, THUMB_EDGE);
    let thumb = encode_jpeg(&thumb_image, 82)?;
    let hash = sha256_hex(&main);

    Ok(NormalizedImage {
        main,
        thumb,
        hash,
        width,
        height,
    })
}

pub fn thumbnail_from_main(main: &[u8]) -> Result<Vec<u8>, ImageError> {
    let image = image::load_from_memory(main).map_err(|error| ImageError::Decode(error.to_string()))?;
    let image = flatten_on_white(image);
    let thumb = fit_within(image, THUMB_EDGE);
    encode_jpeg(&thumb, 82)
}

pub fn score_title(query: &str, candidate: &str) -> f64 {
    let query = normalize_title(query);
    let candidate = normalize_title(candidate);
    if query.is_empty() || candidate.is_empty() {
        return 0.0;
    }
    if query == candidate {
        return 1.0;
    }
    let similarity = strsim::jaro_winkler(&query, &candidate);
    let query_tokens = query.split_whitespace().count().max(1);
    let candidate_tokens = candidate.split_whitespace().count().max(1);
    let token_ratio = query_tokens.min(candidate_tokens) as f64
        / query_tokens.max(candidate_tokens) as f64;
    similarity * (0.35 + 0.65 * token_ratio)
}

fn normalize_title(value: &str) -> String {
    let mut output = String::new();
    let mut space = false;
    for character in value.nfkd() {
        if unicode_normalization::char::is_combining_mark(character) {
            continue;
        }
        if character.is_alphanumeric() {
            for lower in character.to_lowercase() {
                output.push(lower);
            }
            space = false;
        } else if !space && !output.is_empty() {
            output.push(' ');
            space = true;
        }
    }
    output.trim().to_string()
}

fn exif_orientation(bytes: &[u8]) -> u16 {
    let mut reader = std::io::BufReader::new(Cursor::new(bytes));
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return 1;
    };
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .unwrap_or(1) as u16
}

fn apply_orientation(image: DynamicImage, orientation: u16) -> DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

fn flatten_on_white(image: DynamicImage) -> DynamicImage {
    if !image.color().has_alpha() {
        return image;
    }
    let rgba = image.to_rgba8();
    let mut rgb = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let alpha = u16::from(pixel[3]);
        let blend = |channel: u8| -> u8 {
            ((u16::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8
        };
        rgb.put_pixel(x, y, Rgb([blend(pixel[0]), blend(pixel[1]), blend(pixel[2])]));
    }
    DynamicImage::ImageRgb8(rgb)
}

fn fit_within(image: DynamicImage, edge: u32) -> DynamicImage {
    if image.width() <= edge && image.height() <= edge {
        return image;
    }
    image.resize(edge, edge, image::imageops::FilterType::Lanczos3)
}

fn encode_jpeg(image: &DynamicImage, quality: u8) -> Result<Vec<u8>, ImageError> {
    let rgb = image.to_rgb8();
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|error| ImageError::Encode(error.to_string()))?;
    Ok(bytes)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}
