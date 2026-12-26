use bytes::Bytes;
use cargohold_contracts::{Error, Result};
use heifer::Options;
use heifer_av1_enc::encoder::{
    ChromaFormat, EncodedImage, EncoderConfig, Planes, SpeedPreset, encode_image,
};
use heifer_isobmff::{
    boxes::{Av1Config, ColorInfo},
    writer::{Av1ImageSpec, HeifWriter},
};
use image::{DynamicImage, RgbaImage};

use crate::{
    decode::{Decoded, check_pixels},
    encode::Image,
    options::{Format, Load, Output},
};

const BT709: u8 = 1;
const SRGB: u8 = 13;
const BT601: u8 = 6;
const IDENTITY: u8 = 0;
const UNKNOWN: u8 = 2;

pub fn size_of(data: &Bytes) -> Option<(u32, u32)> {
    let info = heifer::read_info(data).ok()?;
    Some((info.width, info.height))
}

pub fn decode(data: &Bytes, load: &Load) -> Result<Decoded> {
    let failed = |error: heifer::Error| {
        Error::internal(format!(
            "Input buffer has corrupt header: heifload: {error}"
        ))
    };
    let info = heifer::read_info(data).map_err(failed)?;
    check_pixels(info.width, info.height, 1, load)?;
    let metadata = heifer::read_metadata(data).unwrap_or_default();
    let options = Options::new().with_max_pixels(load.max_pixels);
    let image = heifer::decode_rgba8(data, &options).map_err(failed)?;
    let pixels = RgbaImage::from_raw(image.width, image.height, image.data)
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| Error::internal("Input buffer has corrupt header"))?;
    let pixels = match image.has_alpha {
        true => pixels,
        false => DynamicImage::ImageRgb8(pixels.into_rgb8()),
    };
    Ok(Decoded {
        icc: metadata.icc_profile,
        exif: metadata.exif,
        xmp: metadata.xmp,
        ..Decoded::still(Format::Avif, pixels)
    })
}

pub fn encode(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let failed = |error| Error::internal(format!("heifsave: {error}"));
    let frame = &image.frames[0];
    let (width, height) = (frame.width(), frame.height());
    let pixels = frame.to_rgba8();
    let icc = image
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.icc.as_deref());
    let chroma_format = match output.full_chroma {
        Some(false) if !output.lossless => ChromaFormat::Yuv420,
        _ => ChromaFormat::Yuv444,
    };
    let matrix = if output.lossless { IDENTITY } else { BT601 };
    let (primaries, transfer) = match icc {
        Some(_) => (UNKNOWN, UNKNOWN),
        None => (BT709, SRGB),
    };
    let config = EncoderConfig::default()
        .with_base_q_idx(if output.lossless { 0 } else { step(output) })
        .with_full_range(true)
        .with_speed(match output.effort.unwrap_or(4) {
            0..=2 => SpeedPreset::Fast,
            3..=6 => SpeedPreset::Medium,
            7..=8 => SpeedPreset::Thorough,
            _ => SpeedPreset::Slow,
        });

    let [first, second, third] = match output.lossless {
        true => [1, 2, 0].map(|channel| plane(&pixels, |pixel| pixel[channel].into())),
        false => planes(&pixels, chroma_format),
    };
    let colours = Planes {
        y: &first,
        chroma: Some((&second, &third)),
        bit_depth: 8,
    };
    let coloured = config
        .with_chroma_format(chroma_format)
        .with_colour((primaries, transfer, matrix));
    let coded = encode_image(width, height, colours, &coloured).map_err(failed)?;
    let mut writer = HeifWriter::new();
    let mut spec = Av1ImageSpec::new(width, height, description(&coded), &coded.data);
    spec.color = icc.is_none().then_some(ColorInfo::Nclx {
        primaries: primaries.into(),
        transfer: transfer.into(),
        matrix: matrix.into(),
        full_range: true,
    });
    let id = writer.add_av1_image(&spec);
    if frame.color().has_alpha() {
        let alpha = Planes {
            y: &plane(&pixels, |pixel| pixel[3].into()),
            chroma: None,
            bit_depth: 8,
        };
        let grey = config.with_chroma_format(ChromaFormat::Monochrome);
        let coded = encode_image(width, height, alpha, &grey).map_err(failed)?;
        let spec = Av1ImageSpec::new(width, height, description(&coded), &coded.data);
        writer.add_av1_alpha(id, &spec);
    }
    if let Some(icc) = icc {
        writer.add_icc_profile(id, icc);
    }
    if let Some(metadata) = &image.metadata {
        if let Some(exif) = &metadata.exif {
            writer.add_exif(id, exif);
        }
        if let Some(xmp) = &metadata.xmp {
            writer.add_xmp(id, xmp);
        }
    }
    writer.set_primary(id);
    Ok(writer.finish())
}

fn step(output: &Output) -> u8 {
    let loss = 100 - output.quality.unwrap_or(50).min(100);
    (u16::from(loss) * 5 / 2).max(1) as u8
}

fn description(coded: &EncodedImage) -> Av1Config {
    Av1Config::new(
        coded.profile,
        coded.level_idx,
        coded.bit_depth,
        coded.monochrome,
        coded.subsampling_x,
        coded.subsampling_y,
        coded.sequence_header.clone(),
    )
}

fn plane(pixels: &RgbaImage, sample: impl Fn(&[u8; 4]) -> u16) -> Vec<u16> {
    pixels.as_raw().as_chunks().0.iter().map(sample).collect()
}

fn planes(pixels: &RgbaImage, chroma: ChromaFormat) -> [Vec<u16>; 3] {
    let luma = plane(pixels, |pixel| weigh(pixel, [19595, 38470, 7471], 0));
    let blue = |pixel: &[u8; 4]| weigh(pixel, [-11059, -21709, 32768], 128);
    let red = |pixel: &[u8; 4]| weigh(pixel, [32768, -27439, -5329], 128);
    if chroma == ChromaFormat::Yuv444 {
        return [luma, plane(pixels, blue), plane(pixels, red)];
    }
    let half = halve(pixels);
    [luma, plane(&half, blue), plane(&half, red)]
}

fn weigh(pixel: &[u8; 4], weights: [i32; 3], base: i32) -> u16 {
    let sum: i32 = (0..3)
        .map(|channel| i32::from(pixel[channel]) * weights[channel])
        .sum();
    ((sum + (base << 16) + (1 << 15)) >> 16).clamp(0, 255) as u16
}

fn halve(pixels: &RgbaImage) -> RgbaImage {
    let (width, height) = pixels.dimensions();
    RgbaImage::from_fn(width.div_ceil(2), height.div_ceil(2), |x, y| {
        let (left, top) = (x * 2, y * 2);
        let (right, bottom) = ((left + 1).min(width - 1), (top + 1).min(height - 1));
        let around = [(left, top), (right, top), (left, bottom), (right, bottom)];
        let around = around.map(|(x, y)| pixels.get_pixel(x, y));
        let mean = |channel: usize| {
            let sum: u16 = around.iter().map(|pixel| u16::from(pixel[channel])).sum();
            ((sum + 2) / 4) as u8
        };
        image::Rgba([0, 1, 2, 3].map(mean))
    })
}
