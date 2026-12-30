mod gif;
mod heif;
mod jpeg;
mod png;
mod tiff;
mod webp;

use cargohold_contracts::{Error, File, Result};
use http::StatusCode;

use crate::{
    checks::invalid_file,
    content::{Content, blocking},
    detect::detect,
    names::essence,
    probe::{is_heif, orientation},
    received::provider_reference,
};

const WITHOUT_METADATA: &[&str] = &["image/bmp", "image/svg+xml", "image/x-icon"];

pub async fn remove_metadata(file: File) -> Result<File> {
    if provider_reference(&file).is_some() {
        return Err(Error::api(
            "Files of this collection must be uploaded through the server.",
            StatusCode::BAD_REQUEST,
        ));
    }
    blocking(move || remove_now(file)).await
}

fn remove_now(file: File) -> Result<File> {
    let content = Content::of(&file)?;
    let mime_type = match detect(&content)? {
        Some(detected) if !is_heif(&content)? => detected.mime_type.into(),
        Some(_) => "image/heif".into(),
        None => essence(&file.mimetype),
    };
    if !mime_type.starts_with("image/") || WITHOUT_METADATA.contains(&&*mime_type) {
        return Ok(file);
    }
    let data = content.read(0, usize::try_from(content.size())?)?;
    let cleaned = match &*mime_type {
        "image/apng" | "image/png" => png::clean(&data),
        "image/gif" => gif::clean(&data),
        "image/jpeg" => jpeg::clean(&data),
        "image/tiff" => tiff::clean(&data),
        "image/webp" => webp::clean(&data),
        "image/heif" => heif::clean(&data),
        _ => None,
    };
    let cleaned = cleaned
        .ok_or_else(|| invalid_file("The metadata of this image cannot be removed.".into()))?;
    Ok(File {
        size: cleaned.len() as u64,
        data: cleaned.into(),
        temp_file_path: None,
        ..file
    })
}

fn big_endian(data: &[u8], start: usize, length: usize) -> Option<usize> {
    let bytes = data.get(start..start.checked_add(length)?)?;
    Some(
        bytes
            .iter()
            .fold(0, |value, byte| value << 8 | usize::from(*byte)),
    )
}

fn little_endian(data: &[u8], start: usize, length: usize) -> Option<usize> {
    let bytes = data.get(start..start.checked_add(length)?)?;
    let bytes = bytes.iter().rev();
    Some(bytes.fold(0, |value, byte| value << 8 | usize::from(*byte)))
}

fn exif_with(turn: u8) -> [u8; 26] {
    let mut exif = *b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\0\0\0\0\0\0\0\0";
    exif[18] = turn;
    exif
}

fn only_orientation(exif: &[u8]) -> Option<[u8; 26]> {
    let exif = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let turn = u8::try_from(orientation(exif).ok()??).ok()?;
    (2..=8).contains(&turn).then(|| exif_with(turn))
}
