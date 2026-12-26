use std::{collections::HashMap, io::Cursor, num::NonZero, thread::available_parallelism};

use cargohold_contracts::{Error, Result};
use color_quant::NeuQuant;
use gamut_avif::{AvifEncoder, Effort};
use gamut_core::{Dimensions, EncodeImage, ImageRef, Rgb8, Rgba8};
use image::{
    DynamicImage, Frame, RgbImage, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};
use jpeg_encoder::{QuantizationTableType, SamplingFactor};
use tiff::{
    encoder::{Compression, DeflateLevel, Predictor, TiffEncoder, colortype},
    tags::Tag,
};

use crate::{
    options::{Format, Output},
    webp,
};

const UNASSOCIATED_ALPHA: u16 = 2;
const XMP_IN_JPEG: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_IN_PNG: &str = "XML:com.adobe.xmp";

pub struct Image {
    pub frames: Vec<DynamicImage>,
    pub delay: Vec<u32>,
    pub loops: u16,
    pub metadata: Option<Metadata>,
}

pub struct Metadata {
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

pub fn encode(image: &Image, format: Format, output: &Output) -> Result<Vec<u8>> {
    let first = &image.frames[0];
    let limit = match format {
        Format::Jpeg | Format::Gif => 65535,
        Format::Tiff if output.drops_alpha => 65535,
        Format::Webp => 16383,
        Format::Avif => 16384,
        Format::Png | Format::Tiff => i32::MAX as u32,
    };
    if first.width() > limit || first.height() > limit {
        return Err(Error::internal(format!(
            "Processed image is too large for the {} format",
            match format {
                Format::Avif => "HEIF".to_owned(),
                Format::Tiff if output.drops_alpha => "JPEG".to_owned(),
                Format::Webp => "WebP".to_owned(),
                format => format.name().to_uppercase(),
            }
        )));
    }
    match format {
        Format::Avif => encode_avif(image, output),
        Format::Gif => encode_gif(image, output),
        Format::Jpeg => encode_jpeg(image, output),
        Format::Png => encode_png(image, output),
        Format::Tiff if output.drops_alpha => encode_tiff(&on_black(first).into()),
        Format::Tiff => encode_tiff(first),
        Format::Webp => webp::encode(image, output),
    }
}

fn failed(format: Format, error: impl std::fmt::Display) -> Error {
    Error::internal(format!("{}save: {error}", format.name()))
}

fn on_black(image: &DynamicImage) -> RgbImage {
    match image {
        DynamicImage::ImageRgba8(image) => {
            let pixels = image.pixels().flat_map(|pixel| {
                let alpha = u32::from(pixel[3]);
                [0, 1, 2].map(|channel| ((u32::from(pixel[channel]) * alpha + 127) / 255) as u8)
            });
            RgbImage::from_raw(image.width(), image.height(), pixels.collect()).unwrap_or_default()
        }
        image => image.to_rgb8(),
    }
}

fn encode_jpeg(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let failed = |error| failed(Format::Jpeg, error);
    let mut data = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut data, output.quality.unwrap_or(80));
    encoder.set_sampling_factor(match output.full_chroma {
        Some(true) => SamplingFactor::F_1_1,
        _ => SamplingFactor::F_2_2,
    });
    encoder.set_progressive(output.progressive);
    encoder.set_optimized_huffman_tables(output.optimise_coding);
    let table = || match output.quantisation_table {
        1 => QuantizationTableType::Flat,
        2 => QuantizationTableType::CustomMsSsim,
        3 => QuantizationTableType::ImageMagick,
        4 => QuantizationTableType::CustomPsnrHvs,
        5 => QuantizationTableType::KleinSilversteinCarney,
        6 => QuantizationTableType::DentalXRays,
        7 => QuantizationTableType::VisualDetectionModel,
        8 => QuantizationTableType::ImprovedDetectionModel,
        _ => QuantizationTableType::Default,
    };
    encoder.set_quantization_tables(table(), table());
    if let Some(metadata) = &image.metadata {
        if let Some(exif) = &metadata.exif {
            encoder.add_exif_metadata(exif).map_err(failed)?;
        }
        if let Some(xmp) = &metadata.xmp {
            let xmp = [XMP_IN_JPEG, xmp].concat();
            encoder.add_app_segment(1, xmp).map_err(failed)?;
        }
        if let Some(icc) = &metadata.icc {
            encoder.add_icc_profile(icc).map_err(failed)?;
        }
    }
    let pixels = on_black(&image.frames[0]);
    let (width, height) = (pixels.width() as u16, pixels.height() as u16);
    encoder
        .encode(&pixels, width, height, jpeg_encoder::ColorType::Rgb)
        .map_err(failed)?;
    Ok(data)
}

fn encode_png(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let failed = |error| failed(Format::Png, error);
    let frame = &image.frames[0];
    let mut info = png::Info::with_size(frame.width(), frame.height());
    info.bit_depth = png::BitDepth::Eight;
    if let Some(metadata) = &image.metadata {
        info.exif_metadata = metadata.exif.clone().map(Into::into);
        info.icc_profile = metadata.icc.clone().map(Into::into);
    }
    let indexed = output.palette.then(|| Indexed::new(frame, output.colours));
    let pixels = match &indexed {
        Some(indexed) => {
            info.color_type = png::ColorType::Indexed;
            info.palette = Some(indexed.colours.as_slice().into());
            info.trns = Some(indexed.alpha.as_slice().into());
            indexed.pixels.as_slice()
        }
        None => {
            info.color_type = match frame.color().has_alpha() {
                true => png::ColorType::Rgba,
                false => png::ColorType::Rgb,
            };
            frame.as_bytes()
        }
    };
    let mut data = Vec::new();
    let mut encoder = png::Encoder::with_info(&mut data, info).map_err(failed)?;
    encoder.set_deflate_compression(match output.compression_level {
        0 => png::DeflateCompression::NoCompression,
        level => png::DeflateCompression::Level(level),
    });
    encoder.set_filter(match output.adaptive_filtering {
        true => png::Filter::Adaptive,
        false => png::Filter::NoFilter,
    });
    let xmp = image
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.xmp.clone());
    if let Some(xmp) = xmp.and_then(|xmp| String::from_utf8(xmp).ok()) {
        let keyword = XMP_IN_PNG.to_owned();
        encoder.add_itxt_chunk(keyword, xmp).map_err(failed)?;
    }
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(pixels).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(data)
}

struct Indexed {
    colours: Vec<u8>,
    alpha: Vec<u8>,
    pixels: Vec<u8>,
}

impl Indexed {
    fn new(image: &DynamicImage, limit: u16) -> Self {
        let image = image.to_rgba8();
        Self::exact(&image, limit).unwrap_or_else(|| {
            let quantiser = NeuQuant::new(10, usize::from(limit), &image);
            let map = quantiser.color_map_rgba();
            Self {
                colours: map
                    .chunks(4)
                    .flat_map(|colour| colour[..3].to_vec())
                    .collect(),
                alpha: map.chunks(4).map(|colour| colour[3]).collect(),
                pixels: image
                    .pixels()
                    .map(|pixel| quantiser.index_of(&pixel.0) as u8)
                    .collect(),
            }
        })
    }

    fn exact(image: &RgbaImage, limit: u16) -> Option<Self> {
        let mut known = HashMap::new();
        let mut indexed = Self {
            colours: Vec::new(),
            alpha: Vec::new(),
            pixels: Vec::with_capacity((image.width() * image.height()) as usize),
        };
        for pixel in image.pixels() {
            let next = known.len();
            let index = *known.entry(pixel.0).or_insert_with(|| {
                indexed.colours.extend(&pixel.0[..3]);
                indexed.alpha.push(pixel[3]);
                next
            });
            if index >= usize::from(limit) {
                return None;
            }
            indexed.pixels.push(index as u8);
        }
        Some(indexed)
    }
}

fn encode_gif(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let failed = |error| failed(Format::Gif, error);
    let mut data = Vec::new();
    let speed = 11 - i32::from(output.effort.unwrap_or(7));
    let mut encoder = GifEncoder::new_with_speed(&mut data, speed.clamp(1, 10));
    if image.frames.len() > 1 {
        match image.loops {
            0 => encoder.set_repeat(Repeat::Infinite).map_err(failed)?,
            1 => {}
            loops => encoder
                .set_repeat(Repeat::Finite(loops - 1))
                .map_err(failed)?,
        }
    }
    for (index, frame) in image.frames.iter().enumerate() {
        let delay = image.delay.get(index).copied().unwrap_or(0);
        let delay = image::Delay::from_numer_denom_ms(delay, 1);
        let frame = Frame::from_parts(frame.to_rgba8(), 0, 0, delay);
        encoder.encode_frame(frame).map_err(failed)?;
    }
    drop(encoder);
    Ok(data)
}

fn encode_tiff(frame: &DynamicImage) -> Result<Vec<u8>> {
    let failed = |error| failed(Format::Tiff, error);
    let mut data = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut data)
        .map_err(failed)?
        .with_compression(Compression::Deflate(DeflateLevel::Balanced))
        .with_predictor(Predictor::Horizontal);
    let (width, height) = (frame.width(), frame.height());
    if frame.color().has_alpha() {
        let image = encoder.new_image::<colortype::RGBA8>(width, height);
        let mut image = image.map_err(failed)?;
        let tag = image
            .encoder()
            .write_tag(Tag::ExtraSamples, UNASSOCIATED_ALPHA);
        tag.map_err(failed)?;
        image.write_data(frame.as_bytes()).map_err(failed)?;
    } else {
        let written = encoder.write_image::<colortype::RGB8>(width, height, frame.as_bytes());
        written.map_err(failed)?;
    }
    Ok(data.into_inner())
}

fn encode_avif(image: &Image, output: &Output) -> Result<Vec<u8>> {
    let failed = |error| failed(Format::Avif, error);
    let mut encoder = match output.lossless {
        true => AvifEncoder::lossless(),
        false => AvifEncoder::lossy(output.quality.unwrap_or(50)),
    };
    encoder = encoder
        .with_effort(match output.effort.unwrap_or(4) {
            0..=4 => Effort::Fastest,
            5..=6 => Effort::Fast,
            7..=8 => Effort::Balanced,
            _ => Effort::Thorough,
        })
        .with_chroma(match output.full_chroma {
            Some(false) => gamut_avif::ChromaSubsampling::Cs420,
            _ => gamut_avif::ChromaSubsampling::Cs444,
        })
        .with_auto_tiling(true)
        .with_threads(available_parallelism().unwrap_or(NonZero::<usize>::MIN));
    if let Some(metadata) = &image.metadata {
        if let Some(exif) = &metadata.exif {
            encoder = encoder.with_exif(exif);
        }
        if let Some(xmp) = &metadata.xmp {
            encoder = encoder.with_xmp(xmp);
        }
    }
    let frame = &image.frames[0];
    let size = Dimensions::new(frame.width(), frame.height()).map_err(failed)?;
    match frame.color().has_alpha() {
        true => {
            encoder.encode_to_vec(ImageRef::<Rgba8>::new(frame.as_bytes(), size).map_err(failed)?)
        }
        false => {
            encoder.encode_to_vec(ImageRef::<Rgb8>::new(frame.as_bytes(), size).map_err(failed)?)
        }
    }
    .map_err(failed)
}
