mod boxes;
mod gif;
mod heif;
mod jpeg;
mod matroska;
mod movie;
mod patches;
mod png;
mod tiff;
mod webp;

use std::path::Path;

use cargohold_contracts::{Error, File, Req, Result};
use http::StatusCode;

use crate::{
    checks::invalid_file,
    content::{Content, blocking, temp_path},
    detect::detect,
    instructions::temp_directory,
    names::essence,
    probe::{is_heif, orientation},
    provider::{Downloads, TempFile},
    received::provider_reference,
    signed::uuid,
};

const WITHOUT_METADATA: &[&str] = &["image/bmp", "image/svg+xml", "image/x-icon"];

pub async fn remove_metadata(req: &Req, file: File, downloads: &Downloads) -> Result<File> {
    if provider_reference(&file).is_some() {
        return Err(Error::api(
            "Files of this collection must be uploaded through the server.",
            StatusCode::BAD_REQUEST,
        ));
    }
    let directory = temp_directory(req);
    let (file, copy) = blocking(move || remove_now(file, &directory)).await?;
    if let Some(copy) = copy {
        downloads.keep(copy);
    }
    Ok(file)
}

fn remove_now(file: File, directory: &Path) -> Result<(File, Option<TempFile>)> {
    let content = Content::of(&file)?;
    let mime_type = match detect(&content)? {
        Some(detected) if !is_heif(&content)? => detected.mime_type.into(),
        Some(_) => "image/heif".into(),
        None => essence(&file.mimetype),
    };
    let kind = mime_type.split('/').next().unwrap_or_default();
    if !["image", "video"].contains(&kind) || WITHOUT_METADATA.contains(&&*mime_type) {
        return Ok((file, None));
    }
    let refused = || invalid_file(format!("The metadata of this {kind} cannot be removed."));
    let patches = match &*mime_type {
        "image/heif" => boxes::clean(&content, true)?,
        "video/3gpp" | "video/3gpp2" | "video/mp4" | "video/quicktime" | "video/x-m4v" => {
            boxes::clean(&content, false)?
        }
        "video/matroska" | "video/webm" => matroska::clean(&content)?,
        mime_type => {
            let clean = match mime_type {
                "image/apng" | "image/png" => png::clean,
                "image/gif" => gif::clean,
                "image/jpeg" => jpeg::clean,
                "image/tiff" => tiff::clean,
                "image/webp" => webp::clean,
                _ => return Err(refused()),
            };
            let data = content.read(0, usize::try_from(content.size())?)?;
            let data = clean(&data).ok_or_else(refused)?;
            return Ok((with_data(file, data), None));
        }
    };
    let patches = patches.ok_or_else(refused)?;
    let Some(path) = temp_path(&file).filter(|_| file.data.is_empty()) else {
        let mut data = file.data.to_vec();
        patches.apply(&mut data);
        return Ok((with_data(file, data), None));
    };
    std::fs::create_dir_all(directory)?;
    let copy = directory.join(format!("payload-without-metadata-{}", uuid()?));
    let temp_file = TempFile::new(copy.clone());
    patches.copy(path, &copy)?;
    let file = File {
        temp_file_path: Some(copy),
        ..file
    };
    Ok((file, Some(temp_file)))
}

fn with_data(file: File, data: Vec<u8>) -> File {
    File {
        size: data.len() as u64,
        data: data.into(),
        temp_file_path: None,
        ..file
    }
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
