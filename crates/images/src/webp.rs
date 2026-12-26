use cargohold_contracts::{Error, Result};
use heifer_webp_enc::{Config, SpeedPreset, alpha, vp8};
use image::DynamicImage;

use crate::{encode::Image, options::Output};

const HAS_ANIMATION: u8 = 1 << 1;
const HAS_XMP: u8 = 1 << 2;
const HAS_EXIF: u8 = 1 << 3;
const HAS_ALPHA: u8 = 1 << 4;
const HAS_PROFILE: u8 = 1 << 5;
const REPLACE_AND_KEEP: u8 = 1 << 1;

pub fn encode(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let is_opaque = image.frames.iter().all(is_opaque);
    let frames = image.frames.iter().map(|frame| encode_frame(frame, output));
    let frames = frames.collect::<Result<Vec<_>>>()?;
    let metadata = image.metadata.as_ref();
    let icc = metadata.and_then(|metadata| metadata.icc.as_deref());
    let exif = metadata.and_then(|metadata| metadata.exif.as_deref());
    let xmp = metadata.and_then(|metadata| metadata.xmp.as_deref());
    let is_animated = frames.len() > 1;
    let is_lossy = frames[0].starts_with(b"VP8 ") || frames[0].starts_with(b"ALPH");
    let flags = [
        (is_animated, HAS_ANIMATION),
        (icc.is_some(), HAS_PROFILE),
        (!is_opaque && (is_lossy || is_animated), HAS_ALPHA),
        (exif.is_some(), HAS_EXIF),
        (xmp.is_some(), HAS_XMP),
    ];
    let flags = flags.into_iter().filter(|(is_set, _)| *is_set);
    let mut flags = flags.fold(0, |flags, (_, flag)| flags | flag);
    let (width, height) = (image.frames[0].width(), image.frames[0].height());

    let mut body = b"WEBP".to_vec();
    if flags != 0 {
        flags |= if is_opaque { 0 } else { HAS_ALPHA };
        let mut header = vec![flags, 0, 0, 0];
        header.extend(three_bytes(width - 1));
        header.extend(three_bytes(height - 1));
        write_chunk(&mut body, b"VP8X", &header);
    }
    if let Some(icc) = icc {
        write_chunk(&mut body, b"ICCP", icc);
    }
    if is_animated {
        let mut animation = vec![0; 4];
        animation.extend(image.loops.to_le_bytes());
        write_chunk(&mut body, b"ANIM", &animation);
        for (index, frame) in frames.iter().enumerate() {
            let delay = image.delay.get(index).copied().unwrap_or(0);
            let mut data = vec![0; 6];
            data.extend(three_bytes(width - 1));
            data.extend(three_bytes(height - 1));
            data.extend(three_bytes(delay));
            data.push(REPLACE_AND_KEEP);
            data.extend(frame);
            write_chunk(&mut body, b"ANMF", &data);
        }
    } else {
        body.extend(&frames[0]);
    }
    if let Some(exif) = exif {
        write_chunk(&mut body, b"EXIF", exif);
    }
    if let Some(xmp) = xmp {
        write_chunk(&mut body, b"XMP ", xmp);
    }
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    Ok(file)
}

fn is_opaque(frame: &DynamicImage) -> bool {
    match frame {
        DynamicImage::ImageRgba8(frame) => frame.pixels().all(|pixel| pixel[3] == 255),
        frame => !frame.color().has_alpha(),
    }
}

fn encode_frame(frame: &DynamicImage, output: &Output) -> Result<Vec<u8>> {
    let failed = |error| Error::internal(format!("webpsave: {error}"));
    let (width, height) = (frame.width(), frame.height());
    let quality = output.quality.unwrap_or(80);
    let speed = match output.effort.unwrap_or(4) {
        0..=1 => SpeedPreset::Fast,
        2..=4 => SpeedPreset::Medium,
        5 => SpeedPreset::Thorough,
        _ => SpeedPreset::Slow,
    };
    let is_lossless = output.lossless || output.near_lossless;
    let mut pixels = frame.to_rgba8();
    if frame.color().has_alpha() {
        for pixel in pixels.pixels_mut() {
            if !is_lossless {
                pixel[3] = coarse(pixel[3], output.alpha_quality.unwrap_or(100));
            } else if pixel[3] == 0 && !output.exact {
                pixel.0 = [0; 4];
            }
        }
        if output.exact && !is_lossless {
            let transparency: Vec<u8> = pixels.pixels().map(|pixel| pixel[3]).collect();
            let transparency = alpha::encode(width, height, &transparency, speed, 0);
            pixels.pixels_mut().for_each(|pixel| pixel[3] = 255);
            let config = vp8::Config::default()
                .with_quality(quality.into())
                .with_speed(speed)
                .with_sharp_yuv(output.smart_subsample);
            let colours = vp8::encode(width, height, &pixels, &config);
            let mut chunks = Vec::new();
            write_chunk(&mut chunks, b"ALPH", &transparency.map_err(failed)?);
            write_chunk(&mut chunks, b"VP8 ", &colours.map_err(failed)?);
            return Ok(chunks);
        }
    }
    let config = Config::default()
        .with_lossless(is_lossless)
        .with_near_lossless(if output.near_lossless { quality } else { 100 })
        .with_quality(quality.into())
        .with_speed(speed)
        .with_sharp_yuv(output.smart_subsample);
    let file = heifer_webp_enc::encode(width, height, &pixels, &config);
    file.map(|file| image_chunks(&file)).map_err(failed)
}

fn coarse(alpha: u8, quality: u8) -> u8 {
    let steps = match u32::from(quality) {
        quality @ 0..=70 => 1 + quality / 5,
        quality => 15 + (quality - 70) * 8,
    };
    let step = (u32::from(alpha) * steps + 127) / 255;
    ((step * 255 + steps / 2) / steps) as u8
}

fn three_bytes(number: u32) -> [u8; 3] {
    let [first, second, third, _] = number.min(0xFF_FFFF).to_le_bytes();
    [first, second, third]
}

fn write_chunk(file: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    file.extend(name);
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    if data.len() % 2 == 1 {
        file.push(0);
    }
}

fn image_chunks(still: &[u8]) -> Vec<u8> {
    let mut rest = still.get(12..).unwrap_or_default();
    let mut chunks = Vec::new();
    while let Some((head, _)) = rest.split_at_checked(8) {
        let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let end = (8 + length + length % 2).min(rest.len());
        if matches!(&head[..4], b"ALPH" | b"VP8 " | b"VP8L") {
            chunks.extend(&rest[..end]);
        }
        rest = &rest[end..];
    }
    chunks
}
