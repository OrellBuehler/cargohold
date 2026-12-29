use std::sync::{Arc, OnceLock};

use bytes::Bytes;
use cargohold_contracts::{Error, Result};
use fast_image_resize::{ResizeAlg, ResizeOptions, Resizer, images::Image as Pixels, pixels};
use image::{DynamicImage, Rgba, metadata::Orientation};

use crate::{
    decode::{self, Decoded, swaps_sides},
    encode, geometry,
    options::{Fit, Format, Load, Output, Position, Resize, Trim},
    profile, smart_crop, trim,
};

const UPRIGHT: &[u8] = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
pub struct Metadata {
    pub format: Format,
    pub size: usize,
    pub width: u32,
    pub height: u32,
    pub page_height: Option<u32>,
    pub pages: Option<usize>,
    pub delay: Vec<u32>,
    pub loops: Option<u16>,
    pub orientation: Option<u8>,
    pub has_alpha: bool,
    pub has_profile: bool,
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Encoded {
    pub data: Bytes,
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
struct Input {
    data: Bytes,
    load: Load,
    decoded: OnceLock<Result<Decoded, String>>,
}

#[derive(Clone, Debug)]
pub struct Sharp {
    input: Arc<Input>,
    auto_orient: bool,
    orient_before: bool,
    trim: Option<Trim>,
    extract_before: Option<Region>,
    resize: Option<Resize>,
    extract_after: Option<Region>,
    keeps_metadata: bool,
    output: Output,
}

impl Sharp {
    pub fn new(data: Bytes, load: Load) -> Self {
        Self {
            auto_orient: load.auto_orient,
            input: Arc::new(Input {
                data,
                load,
                decoded: OnceLock::new(),
            }),
            orient_before: false,
            trim: None,
            extract_before: None,
            resize: None,
            extract_after: None,
            keeps_metadata: false,
            output: Output::default(),
        }
    }

    pub fn rotate(mut self) -> Self {
        self.auto_orient = true;
        self
    }

    pub fn resize(mut self, resize: Resize) -> Self {
        self.resize = Some(resize);
        self
    }

    pub fn extract(mut self, region: Region) -> Self {
        match self.resize.is_some() || self.extract_before.is_some() {
            true => self.extract_after = Some(region),
            false => self.extract_before = Some(region),
        }
        self.orient_before |= self.auto_orient;
        self
    }

    pub fn trim(mut self, trim: Trim) -> Self {
        self.trim = Some(trim);
        self
    }

    pub fn to_format(mut self, output: Output) -> Self {
        self.output = output;
        self
    }

    pub fn with_metadata(mut self) -> Self {
        self.keeps_metadata = true;
        self
    }

    fn decoded(&self) -> Result<&Decoded> {
        let input = &self.input;
        let decoded = input.decoded.get_or_init(|| {
            decode::decode(&input.data, &input.load).map_err(|error| error.message.clone())
        });
        decoded
            .as_ref()
            .map_err(|message| Error::internal(message.clone()))
    }

    pub fn size_of(data: &Bytes) -> Option<(u32, u32)> {
        decode::size_of(data)
    }

    pub fn upright_size_of(data: &Bytes) -> Option<(u32, u32)> {
        decode::upright_size_of(data)
    }

    fn orientation(&self, input: &Decoded) -> Orientation {
        let orientation = input.orientation.filter(|_| self.auto_orient);
        orientation
            .and_then(Orientation::from_exif)
            .unwrap_or(Orientation::NoTransforms)
    }

    pub fn resized_size(&self) -> Result<(u32, u32)> {
        let input = self.decoded()?;
        let orientation = self.orientation(input);
        let default_resize = Resize::default();
        let resize = self.resize.as_ref().unwrap_or(&default_resize);
        let size = (input.width(), input.page_height());
        let size = scale(input, size, input.frames.len(), resize, orientation, true);
        let size = match swaps_sides(orientation) {
            true => (size.1, size.0),
            false => size,
        };
        Ok((
            size.0.min(resize.width.unwrap_or(size.0)),
            size.1.min(resize.height.unwrap_or(size.1)),
        ))
    }

    pub fn metadata(&self) -> Result<Metadata> {
        let image = self.decoded()?;
        let is_multi_page = image.frames.len() > 1;
        Ok(Metadata {
            format: image.format,
            size: self.input.data.len(),
            width: image.width(),
            height: image.page_height() * image.frames.len() as u32,
            page_height: is_multi_page.then(|| image.page_height()),
            pages: image.pages,
            delay: image.delay.clone(),
            loops: image.loops,
            orientation: image.orientation,
            has_alpha: image.has_alpha(),
            has_profile: image.icc.is_some(),
            exif: image.exif.clone(),
            icc: image.icc.clone(),
            xmp: image.xmp.clone(),
        })
    }

    pub fn encode(&self) -> Result<Encoded> {
        let input = self.decoded()?;
        let pages = input.frames.len();
        let is_multi_page = pages > 1;
        let mut orientation = self.orientation(input);
        let is_turned = swaps_sides(orientation);
        if is_multi_page && is_turned {
            return Err(only_single_page("Rotate"));
        }
        if is_multi_page && self.trim.is_some() {
            return Err(only_single_page("Trim"));
        }

        let is_smart =
            |resize: &Resize| matches!(resize.position, Position::Entropy | Position::Attention);
        let mut before = Vec::new();
        let oriented_before = self.orient_before && orientation != Orientation::NoTransforms;
        let mut frames = &input.frames;
        if oriented_before || self.trim.is_some() || self.extract_before.is_some() {
            before.clone_from(&input.frames);
            for frame in &mut before {
                if oriented_before {
                    frame.apply_orientation(orientation);
                }
                if let Some(options) = &self.trim {
                    *frame = trim::trim(frame, options)?;
                }
                if let Some(region) = self.extract_before {
                    *frame = extract(frame, region)?;
                }
            }
            frames = &before;
        }
        if oriented_before {
            orientation = Orientation::NoTransforms;
        }

        let default_resize = Resize::default();
        let resize = self.resize.as_ref().unwrap_or(&default_resize);
        let size = (frames[0].width(), frames[0].height());
        let shrinks_on_load =
            !oriented_before && self.trim.is_none() && self.extract_before.is_none();
        let scaled = scale(input, size, pages, resize, orientation, shrinks_on_load);
        let mut output = Vec::with_capacity(pages);
        for frame in frames {
            let mut frame = resample(frame, scaled, resize)?;
            if let Some(icc) = &input.icc {
                profile::to_srgb(&mut frame, icc);
            }
            frame.apply_orientation(orientation);
            let wanted = (
                resize.width.unwrap_or(frame.width()),
                resize.height.unwrap_or(frame.height()),
            );
            if wanted != (frame.width(), frame.height()) {
                frame = match resize.fit {
                    Fit::Contain => embed(frame, wanted, resize)?,
                    Fit::Cover if is_multi_page && is_smart(resize) => {
                        return Err(only_single_page("Resize strategy"));
                    }
                    Fit::Cover => cover(&frame, wanted, resize)?,
                    Fit::Fill | Fit::Inside | Fit::Outside => frame,
                };
            }
            if let Some(region) = self.extract_after {
                frame = extract(&frame, region)?;
            }
            output.push(frame);
        }

        let mut delay = match self.output.delay.as_slice() {
            [] => input.delay.clone(),
            [delay] => vec![*delay; pages],
            delay => delay.to_vec(),
        };
        let format = self.output.format.unwrap_or(input.format);
        if is_multi_page && !format.can_be_animated() {
            output = vec![stack(&output)?];
        }
        let size = (output[0].width(), output[0].height() * output.len() as u32);
        join_same_frames(&mut output, &mut delay);
        let image = encode::Image {
            delay,
            loops: self.output.loops.or(input.loops).unwrap_or(0),
            metadata: self.keeps_metadata.then(|| encode::Metadata {
                exif: Some(match &input.exif {
                    Some(exif) => {
                        let mut exif = exif.clone();
                        if self.auto_orient {
                            let _ = Orientation::remove_from_exif_chunk(&mut exif);
                        }
                        exif
                    }
                    None => UPRIGHT.to_vec(),
                }),
                icc: profile::srgb(),
                xmp: input.xmp.clone(),
            }),
            frames: output,
        };
        Ok(Encoded {
            width: size.0,
            height: size.1,
            data: encode::encode(&image, format, &self.output)?.into(),
            format,
        })
    }
}

fn only_single_page(operation: &str) -> Error {
    Error::internal(format!(
        "{operation} is not supported for multi-page images"
    ))
}

fn scale(
    input: &Decoded,
    size: (u32, u32),
    pages: usize,
    resize: &Resize,
    orientation: Orientation,
    shrinks_on_load: bool,
) -> (u32, u32) {
    let mut target = (resize.width.unwrap_or(0), resize.height.unwrap_or(0));
    if swaps_sides(orientation) {
        target = (target.1, target.0);
    }
    let mut size = (f64::from(size.0), f64::from(size.1));
    let shrink = geometry::resolve_shrink(size, target, resize);
    if shrinks_on_load && target != (0, 0) {
        let shrink = shrink.0.min(shrink.1);
        match input.format {
            Format::Jpeg => {
                let shrink = geometry::jpeg_shrink(shrink, resize.fast_shrink_on_load);
                let shrink = f64::from(shrink);
                size = ((size.0 / shrink).floor(), (size.1 / shrink).floor());
            }
            Format::Webp if resize.fast_shrink_on_load && shrink > 1.0 => {
                let scale = 1.0 / shrink;
                let round = |side: f64| (side * scale).round_ties_even().max(1.0);
                size = (round(size.0), round(size.1));
            }
            _ => {}
        }
    }
    let shrink = geometry::resolve_shrink(size, target, resize);
    let width = (size.0 * (1.0 / shrink.0) + 0.5).floor();
    let height = match pages {
        1 => (size.1 * (1.0 / shrink.1) + 0.5).floor(),
        _ => (size.1 / shrink.1).round_ties_even(),
    };
    (width.max(1.0) as u32, height.max(1.0) as u32)
}

fn resample(frame: &DynamicImage, size: (u32, u32), resize: &Resize) -> Result<DynamicImage> {
    if size == (frame.width(), frame.height()) {
        return Ok(frame.clone());
    }
    let failed = |error: &dyn std::fmt::Display| Error::internal(format!("resize: {error}"));
    let has_alpha = frame.color().has_alpha();
    let kind = match has_alpha {
        true => pixels::PixelType::U8x4,
        false => pixels::PixelType::U8x3,
    };
    let source = fast_image_resize::images::ImageRef::new(
        frame.width(),
        frame.height(),
        frame.as_bytes(),
        kind,
    )
    .map_err(|error| failed(&error))?;
    if u64::from(size.0) * u64::from(size.1) > Load::default().max_pixels {
        return Err(Error::internal("Processed image is too large"));
    }
    let mut resized = Pixels::new(size.0, size.1, kind);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::from(resize.kernel));
    Resizer::new()
        .resize(&source, &mut resized, &options)
        .map_err(|error| failed(&error))?;
    let pixels = resized.into_vec();
    let resized = match has_alpha {
        true => image::RgbaImage::from_raw(size.0, size.1, pixels).map(DynamicImage::ImageRgba8),
        false => image::RgbImage::from_raw(size.0, size.1, pixels).map(DynamicImage::ImageRgb8),
    };
    resized.ok_or_else(|| Error::internal("resize: wrong size"))
}

fn cover(frame: &DynamicImage, wanted: (u32, u32), resize: &Resize) -> Result<DynamicImage> {
    let size = (frame.width(), frame.height());
    let wanted = (wanted.0.min(size.0), wanted.1.min(size.1));
    let (left, top) = match resize.position {
        Position::Entropy => smart_crop::by_entropy(frame, wanted),
        Position::Attention => smart_crop::by_attention(frame, wanted)?,
        position => geometry::crop_offset(size, wanted, position),
    };
    Ok(frame.crop_imm(left, top, wanted.0, wanted.1))
}

fn embed(frame: DynamicImage, wanted: (u32, u32), resize: &Resize) -> Result<DynamicImage> {
    let size = (frame.width(), frame.height());
    let (left, top) = geometry::embed_offset(size, wanted, resize.position);
    let (width, height) = (wanted.0.max(size.0), wanted.1.max(size.1));
    if u64::from(width) * u64::from(height) > Load::default().max_pixels {
        return Err(Error::internal("Processed image is too large"));
    }
    let has_alpha = resize.background[3] < u8::MAX || frame.color().has_alpha();
    let mut canvas = image::RgbaImage::from_pixel(width, height, Rgba(resize.background));
    image::imageops::replace(&mut canvas, &frame.into_rgba8(), left, top);
    let canvas = DynamicImage::ImageRgba8(canvas);
    Ok(match has_alpha {
        true => canvas,
        false => DynamicImage::ImageRgb8(canvas.into_rgb8()),
    })
}

fn join_same_frames(frames: &mut Vec<DynamicImage>, delay: &mut Vec<u32>) {
    for index in (1..frames.len()).rev() {
        if frames[index] == frames[index - 1] && delay.len() == frames.len() {
            frames.remove(index);
            delay[index - 1] += delay.remove(index);
        }
    }
}

fn stack(frames: &[DynamicImage]) -> Result<DynamicImage> {
    let (width, height) = (frames[0].width(), frames[0].height());
    let pixels = frames
        .iter()
        .flat_map(DynamicImage::as_bytes)
        .copied()
        .collect();
    let height = height * frames.len() as u32;
    let stacked = match frames[0].color().has_alpha() {
        true => image::RgbaImage::from_raw(width, height, pixels).map(DynamicImage::ImageRgba8),
        false => image::RgbImage::from_raw(width, height, pixels).map(DynamicImage::ImageRgb8),
    };
    stacked.ok_or_else(|| Error::internal("Processed image is too large"))
}

fn extract(frame: &DynamicImage, region: Region) -> Result<DynamicImage> {
    let fits = |start: u32, length: u32, side: u32| {
        length > 0 && start.checked_add(length).is_some_and(|end| end <= side)
    };
    if !fits(region.left, region.width, frame.width())
        || !fits(region.top, region.height, frame.height())
    {
        return Err(Error::internal("extract_area: bad extract area"));
    }
    Ok(frame.crop_imm(region.left, region.top, region.width, region.height))
}
