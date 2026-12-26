use std::io::Cursor;

use bytes::Bytes;
use cargohold_contracts::{Error, Result};
use gamut_avif::{AvifContainer, AvifDecoder};
use gamut_core::{DecodeImage, ImageBuf, Rgba8};
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageError, ImageReader, Limits, RgbaImage,
    codecs::{
        gif::GifDecoder, jpeg::JpegDecoder, png::PngDecoder, tiff::TiffDecoder, webp::WebPDecoder,
    },
    metadata::{LoopCount, Orientation},
};

use crate::{
    options::{Format, Load},
    palette_tiff,
};

const MAX_MEMORY: u64 = 2 << 30;

#[derive(Clone, Debug)]
pub struct Decoded {
    pub format: Format,
    pub frames: Vec<DynamicImage>,
    pub delay: Vec<u32>,
    pub loops: Option<u16>,
    pub pages: Option<usize>,
    pub orientation: Option<u8>,
    pub icc: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

impl Decoded {
    pub fn still(format: Format, frame: DynamicImage) -> Self {
        Self {
            format,
            frames: vec![frame],
            delay: Vec::new(),
            loops: None,
            pages: None,
            orientation: None,
            icc: None,
            exif: None,
            xmp: None,
        }
    }

    pub fn width(&self) -> u32 {
        self.frames.first().map_or(0, DynamicImage::width)
    }

    pub fn page_height(&self) -> u32 {
        self.frames.first().map_or(0, DynamicImage::height)
    }

    pub fn has_alpha(&self) -> bool {
        let first = self.frames.first();
        first.is_some_and(|frame| frame.color().has_alpha())
    }
}

pub fn format_of(data: &[u8]) -> Option<Format> {
    match image::guess_format(data) {
        Ok(image::ImageFormat::Gif) => Some(Format::Gif),
        Ok(image::ImageFormat::Jpeg) => Some(Format::Jpeg),
        Ok(image::ImageFormat::Png) => Some(Format::Png),
        Ok(image::ImageFormat::Tiff) => Some(Format::Tiff),
        Ok(image::ImageFormat::WebP) => Some(Format::Webp),
        _ => is_avif(data).then_some(Format::Avif),
    }
}

fn is_avif(data: &[u8]) -> bool {
    let Some((head, _)) = data.split_at_checked(12) else {
        return false;
    };
    let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let brands = data.get(8..length).unwrap_or_default().chunks(4);
    &head[4..8] == b"ftyp"
        && brands
            .into_iter()
            .any(|brand| matches!(brand, b"avif" | b"avis"))
}

pub fn size_of(data: &Bytes) -> Option<(u32, u32)> {
    if format_of(data)? == Format::Avif {
        let container = AvifContainer::parse(data).ok()?;
        let size = container.image().primary_item().dimensions()?;
        return Some((size.width(), size.height()));
    }
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format();
    reader.ok()?.into_dimensions().ok()
}

pub fn decode(data: &Bytes, load: &Load) -> Result<Decoded> {
    match format_of(data) {
        Some(Format::Avif) => decode_avif(data, load),
        Some(Format::Gif) => {
            let decoder = GifDecoder::new(Cursor::new(data)).map_err(corrupt)?;
            let still = GifDecoder::new(Cursor::new(data)).map_err(corrupt)?;
            decode_frames(Format::Gif, still, decoder, gif_loops(data), load)
        }
        Some(Format::Jpeg) => {
            let decoder = JpegDecoder::new(Cursor::new(data)).map_err(corrupt)?;
            decode_still(Format::Jpeg, decoder, load)
        }
        Some(Format::Png) => {
            let limits = memory_limits();
            let decoder = PngDecoder::with_limits(Cursor::new(data), limits).map_err(corrupt)?;
            decode_still(Format::Png, decoder, load)
        }
        Some(Format::Tiff) => {
            let mut decoded = match palette_tiff::Palette::find(data) {
                Some(palette) => {
                    palette.decode(data, |width, height| check_pixels(width, height, 1, load))?
                }
                None => {
                    let decoder = TiffDecoder::new(Cursor::new(data)).map_err(corrupt)?;
                    decode_still(Format::Tiff, decoder, load)?
                }
            };
            decoded.pages = Some(1);
            decoded.orientation = decoded.orientation.or(Some(1));
            Ok(decoded)
        }
        Some(Format::Webp) => {
            let mut decoder = WebPDecoder::new(Cursor::new(data)).map_err(corrupt)?;
            if !decoder.has_animation() {
                return decode_still(Format::Webp, decoder, load);
            }
            let _ = decoder.set_background_color(image::Rgba([0, 0, 0, 0]));
            let loops = match decoder.loop_count() {
                LoopCount::Infinite => 0,
                LoopCount::Finite(times) => times.get().try_into().unwrap_or(u16::MAX),
            };
            let still = WebPDecoder::new(Cursor::new(data)).map_err(corrupt)?;
            decode_frames(Format::Webp, still, decoder, loops, load)
        }
        None => Err(Error::internal(
            "Input buffer contains unsupported image format",
        )),
    }
}

fn gif_loops(data: &[u8]) -> u16 {
    const EXTENSION: &[u8] = b"NETSCAPE2.0\x03\x01";
    let mut windows = data.windows(EXTENSION.len() + 2);
    let repeats = windows.find_map(|window| {
        let repeats = window.strip_prefix(EXTENSION)?;
        Some(u16::from_le_bytes(repeats.try_into().ok()?))
    });
    match repeats {
        Some(0) => 0,
        Some(repeats) => repeats.saturating_add(1),
        None => 1,
    }
}

fn memory_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_MEMORY);
    limits
}

fn check_pixels(width: u32, height: u32, pages: usize, load: &Load) -> Result<()> {
    let pixels = u64::from(width) * u64::from(height) * pages as u64;
    if pixels > load.max_pixels {
        return Err(Error::internal("Input image exceeds pixel limit"));
    }
    Ok(())
}

struct Metadata {
    orientation: Option<u8>,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
}

fn read_metadata(decoder: &mut impl ImageDecoder) -> Metadata {
    let exif = decoder.exif_metadata().ok().flatten();
    let orientation = exif.as_deref().and_then(Orientation::from_exif_chunk);
    Metadata {
        orientation: orientation.map(Orientation::to_exif),
        icc: decoder.icc_profile().ok().flatten(),
        exif,
        xmp: decoder.xmp_metadata().ok().flatten(),
    }
}

fn decode_still(format: Format, mut decoder: impl ImageDecoder, load: &Load) -> Result<Decoded> {
    let (width, height) = decoder.dimensions();
    check_pixels(width, height, 1, load)?;
    decoder.set_limits(memory_limits()).map_err(corrupt)?;
    let metadata = read_metadata(&mut decoder);
    let image = DynamicImage::from_decoder(decoder).map_err(corrupt)?;
    Ok(Decoded {
        orientation: metadata.orientation,
        icc: metadata.icc,
        exif: metadata.exif,
        xmp: metadata.xmp,
        ..Decoded::still(format, to_bytes(image))
    })
}

fn decode_frames<'a>(
    format: Format,
    mut still: impl ImageDecoder,
    animation: impl AnimationDecoder<'a>,
    loops: u16,
    load: &Load,
) -> Result<Decoded> {
    let (width, height) = still.dimensions();
    check_pixels(width, height, 1, load)?;
    let metadata = read_metadata(&mut still);
    let wanted = match (load.animated, load.pages) {
        (_, Some(pages)) => pages,
        (true, None) => usize::MAX,
        (false, None) => 1,
    };
    let mut frames = Vec::new();
    let mut delay = Vec::new();
    let mut pages = 0;
    for frame in animation.into_frames() {
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) if frames.is_empty() => return Err(corrupt(error)),
            Err(_) => break,
        };
        pages += 1;
        if pages <= load.first_page || frames.len() >= wanted {
            continue;
        }
        check_pixels(width, height, frames.len() + 1, load)?;
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        delay.push(numerator / denominator.max(1));
        frames.push(frame.into_buffer());
    }
    if frames.is_empty() {
        return Err(Error::internal("Input buffer has corrupt header"));
    }
    let is_opaque = frames.iter().all(is_opaque);
    let frames = frames.into_iter().map(DynamicImage::ImageRgba8);
    let frames = frames.map(|frame| match is_opaque {
        true => DynamicImage::ImageRgb8(frame.into_rgb8()),
        false => frame,
    });
    Ok(Decoded {
        format,
        frames: frames.collect(),
        delay,
        loops: Some(loops),
        pages: Some(pages),
        orientation: metadata.orientation,
        icc: metadata.icc,
        exif: metadata.exif,
        xmp: metadata.xmp,
    })
}

fn decode_avif(data: &Bytes, load: &Load) -> Result<Decoded> {
    let failed = |error: gamut_core::Error| {
        Error::internal(format!(
            "Input buffer has corrupt header: heifload: {error}"
        ))
    };
    let limits = gamut_core::DecodeLimits::default().with_max_pixels(load.max_pixels);
    let decoder = AvifDecoder::new()
        .with_limits(limits)
        .with_narrow_to_8bit(true);
    let container = AvifContainer::parse(data).map_err(failed)?;
    let primary = container.image().primary_item();
    if let Some(size) = primary.dimensions() {
        check_pixels(size.width(), size.height(), 1, load)?;
    }
    let has_alpha = container.image().alpha_auxiliary_of(primary.id()).is_some();
    let metadata = decoder.metadata(data).unwrap_or_default();
    let image: ImageBuf<Rgba8> = decoder.decode_image(data).map_err(failed)?;
    let size = image.dimensions();
    let image = RgbaImage::from_raw(size.width(), size.height(), image.into_samples())
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| Error::internal("Input buffer has corrupt header"))?;
    let image = match has_alpha {
        true => image,
        false => DynamicImage::ImageRgb8(image.into_rgb8()),
    };
    Ok(Decoded {
        icc: metadata.icc,
        exif: metadata.exif,
        xmp: metadata.xmp,
        ..Decoded::still(Format::Avif, image)
    })
}

fn is_opaque(image: &RgbaImage) -> bool {
    image.pixels().all(|pixel| pixel[3] == u8::MAX)
}

fn to_bytes(image: DynamicImage) -> DynamicImage {
    match image {
        DynamicImage::ImageRgb8(_) | DynamicImage::ImageRgba8(_) => image,
        image if image.color().has_alpha() => DynamicImage::ImageRgba8(image.into_rgba8()),
        image => DynamicImage::ImageRgb8(image.into_rgb8()),
    }
}

fn corrupt(error: ImageError) -> Error {
    match error {
        ImageError::Limits(_) => Error::internal("Input image exceeds pixel limit"),
        error => Error::internal(format!("Input buffer has corrupt header: {error}")),
    }
}
