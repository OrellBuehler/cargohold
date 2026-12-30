use std::io::Cursor;

use bytes::Bytes;
use cargohold_contracts::{Error, Result};
use image::{DynamicImage, GrayAlphaImage, RgbImage, codecs::tiff::TiffDecoder};
use tiff::decoder::{Decoder, DecodingResult};

use crate::{
    decode::{Decoded, check_pixels, corrupt, decode_still},
    options::{Format, Load},
};

const WIDTH: u16 = 256;
const HEIGHT: u16 = 257;
const BITS_PER_SAMPLE: u16 = 258;
const COMPRESSION: u16 = 259;
const INTERPRETATION: u16 = 262;
const ORIENTATION: u16 = 274;
const SAMPLES: u16 = 277;
const COLOUR_MAP: u16 = 320;

const LONG: u16 = 4;
const JPEG: u32 = 7;

const WHITE_IS_ZERO: u32 = 0;
const BLACK_IS_ZERO: u32 = 1;
const RGB: u32 = 2;
const PALETTE: u32 = 3;
const YCBCR: u32 = 6;

struct Fields<'a> {
    data: &'a [u8],
    directory: usize,
    little_endian: bool,
}

impl<'a> Fields<'a> {
    fn find(data: &'a [u8]) -> Option<Self> {
        let mut fields = Self {
            data,
            directory: 0,
            little_endian: data.starts_with(b"II"),
        };
        fields.directory = usize::try_from(fields.long(4)?).ok()?;
        Some(fields)
    }

    fn short(&self, at: usize) -> Option<u16> {
        let bytes = *self.data.get(at..at.checked_add(2)?)?.as_array()?;
        Some(match self.little_endian {
            true => u16::from_le_bytes(bytes),
            false => u16::from_be_bytes(bytes),
        })
    }

    fn long(&self, at: usize) -> Option<u32> {
        let bytes = *self.data.get(at..at.checked_add(4)?)?.as_array()?;
        Some(match self.little_endian {
            true => u32::from_le_bytes(bytes),
            false => u32::from_be_bytes(bytes),
        })
    }

    fn entry(&self, tag: u16) -> Option<usize> {
        let entries = usize::from(self.short(self.directory)?);
        (0..entries)
            .map(|index| self.directory + 2 + index * 12)
            .find(|at| self.short(*at) == Some(tag))
    }

    fn value(&self, tag: u16) -> Option<u32> {
        let entry = self.entry(tag)?;
        match self.short(entry + 2)? {
            LONG => self.long(entry + 8),
            _ => self.short(entry + 8).map(u32::from),
        }
    }

    fn read_as(&self, interpretation: u32) -> Option<Bytes> {
        let place = self.entry(INTERPRETATION)? + 8;
        let value = match self.little_endian {
            true => (interpretation as u16).to_le_bytes(),
            false => (interpretation as u16).to_be_bytes(),
        };
        let mut data = self.data.to_vec();
        data.get_mut(place..place + 2)?.copy_from_slice(&value);
        Some(data.into())
    }

    fn colours(&self, interpretation: u32) -> Option<Vec<[u8; 3]>> {
        let bits = self.value(BITS_PER_SAMPLE)?;
        let length = 1 << Some(bits).filter(|bits| matches!(bits, 1 | 2 | 4 | 8))?;
        if interpretation != PALETTE {
            let grey = |step: usize| (step * 255 / (length - 1)) as u8;
            let is_reversed = interpretation == WHITE_IS_ZERO;
            let steps = (0..length).map(|step| if is_reversed { length - 1 - step } else { step });
            return Some(steps.map(|step| [grey(step); 3]).collect());
        }
        let map = self.long(self.entry(COLOUR_MAP)? + 8)? as usize;
        let channel = |colour: usize, channel: usize| {
            let at = map.checked_add((channel * length + colour) * 2)?;
            Some((self.short(at)? >> 8) as u8)
        };
        let colour = |colour| {
            Some([
                channel(colour, 0)?,
                channel(colour, 1)?,
                channel(colour, 2)?,
            ])
        };
        (0..length).map(colour).collect()
    }
}

pub fn size_of(data: &[u8]) -> Option<(u32, u32)> {
    let fields = Fields::find(data)?;
    fields.value(WIDTH).zip(fields.value(HEIGHT))
}

pub fn orientation(data: &[u8]) -> Option<u8> {
    let turn = Fields::find(data)?.value(ORIENTATION)?;
    u8::try_from(turn)
        .ok()
        .filter(|turn| (1..=8).contains(turn))
}

pub fn decode(data: &Bytes, load: &Load) -> Result<Decoded> {
    let read = |data: &Bytes| {
        let decoder = TiffDecoder::new(Cursor::new(data)).map_err(corrupt)?;
        decode_still(Format::Tiff, decoder, load)
    };
    let mut decoded = match Fields::find(data).and_then(|fields| Kind::of(&fields)) {
        Some(Kind::Colours(colours, data)) => coloured(&colours, &data, load)?,
        Some(Kind::GreyWithAlpha) => grey_with_alpha(data, load)?,
        Some(Kind::YCbCr(data)) => {
            let mut decoded = read(&data)?;
            decoded.frames.iter_mut().for_each(to_rgb);
            decoded
        }
        None => read(data)?,
    };
    decoded.pages = Some(1);
    decoded.orientation = orientation(data).or(Some(1));
    Ok(decoded)
}

enum Kind {
    Colours(Vec<[u8; 3]>, Bytes),
    GreyWithAlpha,
    YCbCr(Bytes),
}

impl Kind {
    fn of(fields: &Fields<'_>) -> Option<Self> {
        let bits = fields.value(BITS_PER_SAMPLE)?;
        let samples = fields.value(SAMPLES).unwrap_or(1);
        match (fields.value(INTERPRETATION)?, samples) {
            (interpretation @ (WHITE_IS_ZERO | BLACK_IS_ZERO), 1) if matches!(bits, 2 | 4) => {
                let colours = fields.colours(interpretation)?;
                Some(Self::Colours(colours, fields.read_as(BLACK_IS_ZERO)?))
            }
            (BLACK_IS_ZERO, 2) if bits == 8 => Some(Self::GreyWithAlpha),
            (PALETTE, _) => {
                let colours = fields.colours(PALETTE)?;
                Some(Self::Colours(colours, fields.read_as(BLACK_IS_ZERO)?))
            }
            (YCBCR, 3) if fields.value(COMPRESSION) == Some(JPEG) => {
                Some(Self::YCbCr(fields.read_as(RGB)?))
            }
            _ => None,
        }
    }
}

fn unreadable(error: impl std::fmt::Display) -> Error {
    Error::internal(format!("Input buffer has corrupt header: {error}"))
}

fn samples(data: &Bytes, load: &Load) -> Result<(u32, u32, Vec<u8>)> {
    let mut decoder = Decoder::new(Cursor::new(data)).map_err(unreadable)?;
    let (width, height) = decoder.dimensions().map_err(unreadable)?;
    check_pixels(width, height, 1, load)?;
    match decoder.read_image().map_err(unreadable)? {
        DecodingResult::U8(samples) => Ok((width, height, samples)),
        _ => Err(unreadable("unexpected sample format")),
    }
}

fn coloured(colours: &[[u8; 3]], data: &Bytes, load: &Load) -> Result<Decoded> {
    let (width, height, rows) = samples(data, load)?;
    let bits = colours.len().trailing_zeros() as usize;
    let row_length = (width as usize * bits).div_ceil(8).max(1);
    let pixels = rows.chunks(row_length).flat_map(|row| {
        (0..width as usize).flat_map(move |x| {
            let at = x * bits;
            let shift = 8 - bits - at % 8;
            let byte = row.get(at / 8).copied().unwrap_or(0);
            colours[usize::from(byte >> shift) & (colours.len() - 1)]
        })
    });
    let image = RgbImage::from_raw(width, height, pixels.collect());
    let image = image.ok_or_else(|| unreadable("missing pixels"))?;
    Ok(Decoded::still(Format::Tiff, image.into()))
}

fn grey_with_alpha(data: &Bytes, load: &Load) -> Result<Decoded> {
    let (width, height, samples) = samples(data, load)?;
    let image = GrayAlphaImage::from_raw(width, height, samples);
    let image = image.ok_or_else(|| unreadable("missing pixels"))?;
    let image = DynamicImage::from(image).into_rgba8();
    Ok(Decoded::still(Format::Tiff, image.into()))
}

fn to_rgb(image: &mut DynamicImage) {
    let Some(image) = image.as_mut_rgb8() else {
        return;
    };
    for pixel in image.pixels_mut() {
        let [y, cb, cr] = pixel.0.map(i32::from);
        let (cb, cr) = (cb - 128, cr - 128);
        let add = |change: i32| (y + ((change + 32_768) >> 16)).clamp(0, 255) as u8;
        pixel.0 = [
            add(91_881 * cr),
            add(-22_554 * cb - 46_802 * cr),
            add(116_130 * cb),
        ];
    }
}
