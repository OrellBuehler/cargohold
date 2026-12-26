use cargohold_contracts::{Error, Result};
use gamut_core::{Dimensions, EncodeImage, ImageRef, Rgb8, Rgba8};
use gamut_webp::{ChromaDownsampling, Effort, Exact, NearLossless, WebpEncoder};
use image::{DynamicImage, GenericImageView, Rgb, RgbImage, codecs::webp::WebPEncoder};

use crate::{
    encode::Image,
    options::{Output, WebpPreset},
};

const HAS_ANIMATION: u8 = 1 << 1;
const HAS_XMP: u8 = 1 << 2;
const HAS_EXIF: u8 = 1 << 3;
const HAS_ALPHA: u8 = 1 << 4;
const HAS_PROFILE: u8 = 1 << 5;
const REPLACE_AND_KEEP: u8 = 1 << 1;
const COMPRESSED_ALPHA: u8 = 1;
const CHUNK_HEADER: usize = 8;
const LOSSLESS_HEADER: usize = 5;
// gamut-webp 1.0.0 panics when a repeated pattern lies further back than the format allows.
const MAX_LOSSLESS_PIXELS: u32 = (1 << 20) - 120;

pub fn encode(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let is_opaque = image.frames.iter().all(is_opaque);
    let frames = image.frames.iter().map(|frame| match is_opaque {
        true => encode_frame(&frame.to_rgb8().into(), output),
        false => encode_frame(frame, output),
    });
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
    let is_lossless = output.lossless || output.near_lossless;
    let has_alpha = frame.color().has_alpha();
    let is_large = width * height > MAX_LOSSLESS_PIXELS;
    if is_large && is_lossless {
        return encode_large_lossless(frame).map(|file| image_chunks(&file));
    }
    let encoder = encoder(output);
    let size = Dimensions::new(width, height).map_err(failed)?;
    if is_large && has_alpha {
        let pixels = frame.to_rgb8();
        let pixels = ImageRef::<Rgb8>::new(&pixels, size).map_err(failed)?;
        let colours = encoder.encode_to_vec(pixels).map_err(failed)?;
        let mut chunks = encode_large_alpha(frame)?;
        chunks.extend(image_chunks(&colours));
        return Ok(chunks);
    }
    let file =
        match has_alpha {
            true => encoder
                .encode_to_vec(ImageRef::<Rgba8>::new(frame.as_bytes(), size).map_err(failed)?),
            false => encoder
                .encode_to_vec(ImageRef::<Rgb8>::new(frame.as_bytes(), size).map_err(failed)?),
        };
    file.map(|file| image_chunks(&file)).map_err(failed)
}

fn encode_large_lossless(frame: &DynamicImage) -> Result<Vec<u8>> {
    let mut file = Vec::new();
    let encoder = WebPEncoder::new_lossless(&mut file);
    let encoded = frame.write_with_encoder(encoder);
    encoded.map_err(|error| Error::internal(format!("webpsave: {error}")))?;
    Ok(file)
}

fn encode_large_alpha(frame: &DynamicImage) -> Result<Vec<u8>> {
    let alpha = RgbImage::from_fn(frame.width(), frame.height(), |x, y| {
        Rgb([0, frame.get_pixel(x, y)[3], 0])
    });
    let file = encode_large_lossless(&alpha.into())?;
    let stream = image_chunks(&file);
    let length = u32::from_le_bytes([stream[4], stream[5], stream[6], stream[7]]) as usize;
    let mut data = vec![COMPRESSED_ALPHA];
    data.extend(&stream[CHUNK_HEADER + LOSSLESS_HEADER..CHUNK_HEADER + length]);
    let mut chunk = Vec::new();
    write_chunk(&mut chunk, b"ALPH", &data);
    Ok(chunk)
}

fn encoder(output: &Output) -> WebpEncoder {
    let quality = output.quality.unwrap_or(80);
    let mut encoder = match output.lossless || output.near_lossless {
        true => WebpEncoder::lossless(),
        false => WebpEncoder::lossy(quality),
    };
    if output.near_lossless {
        encoder = encoder.with_near_lossless(NearLossless::from_libwebp_strength(quality));
    }
    if output.smart_subsample {
        encoder = encoder.with_chroma_downsampling(ChromaDownsampling::Sharp);
    }
    let effort = output.effort.and_then(Effort::from_level);
    encoder = encoder
        .with_effort(effort.unwrap_or_default())
        .with_alpha_quality(output.alpha_quality.unwrap_or(100))
        .with_exact(match output.exact {
            true => Exact::Preserve,
            false => Exact::Clean,
        });
    match output.preset {
        WebpPreset::Default => encoder,
        WebpPreset::Picture => with_filter(encoder, 80, 35, 4),
        WebpPreset::Photo => with_filter(encoder, 80, 30, 3),
        WebpPreset::Drawing => with_filter(encoder, 25, 10, 6),
        WebpPreset::Icon => with_filter(encoder, 0, 0, 0),
        WebpPreset::Text => with_filter(encoder, 0, 0, 0).with_segments(2),
    }
}

fn with_filter(encoder: WebpEncoder, noise: u8, strength: u8, sharpness: u8) -> WebpEncoder {
    encoder
        .with_sns_strength(noise)
        .with_filter_strength(strength)
        .with_filter_sharpness(sharpness)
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
