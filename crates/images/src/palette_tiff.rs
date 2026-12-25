use std::io::Cursor;

use cargohold_contracts::{Error, Result};
use image::RgbImage;
use tiff::decoder::{Decoder, DecodingResult};

use crate::{decode::Decoded, options::Format};

const BITS_PER_SAMPLE: u16 = 258;
const INTERPRETATION: u16 = 262;
const COLOUR_MAP: u16 = 320;
const PALETTE: u16 = 3;
const BLACK_IS_ZERO: u16 = 1;

pub struct Palette {
    colours: Vec<[u8; 3]>,
    interpretation: std::ops::Range<usize>,
    little_endian: bool,
}

impl Palette {
    pub fn find(data: &[u8]) -> Option<Self> {
        let little_endian = data.get(..4)? == b"II*\0";
        let short = |at: usize| {
            let bytes = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
            Some(match little_endian {
                true => u16::from_le_bytes(bytes),
                false => u16::from_be_bytes(bytes),
            })
        };
        let long = |at: usize| {
            let bytes = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
            let value = match little_endian {
                true => u32::from_le_bytes(bytes),
                false => u32::from_be_bytes(bytes),
            };
            usize::try_from(value).ok()
        };
        let directory = long(4)?;
        let entries = usize::from(short(directory)?);
        let entry = |tag: u16| {
            (0..entries)
                .map(|index| directory + 2 + index * 12)
                .find(|at| short(*at) == Some(tag))
        };
        let interpretation = entry(INTERPRETATION)? + 8;
        if short(interpretation)? != PALETTE {
            return None;
        }
        let bits = short(entry(BITS_PER_SAMPLE)? + 8)?;
        let length = 1 << Some(bits).filter(|bits| matches!(bits, 1 | 2 | 4 | 8))?;
        let map = long(entry(COLOUR_MAP)? + 8)?;
        let channel = |colour: usize, channel: usize| {
            let at = map.checked_add((channel * length + colour) * 2)?;
            Some((short(at)? >> 8) as u8)
        };
        let colours = (0..length)
            .map(|colour| {
                Some([
                    channel(colour, 0)?,
                    channel(colour, 1)?,
                    channel(colour, 2)?,
                ])
            })
            .collect::<Option<_>>()?;
        Some(Self {
            colours,
            interpretation: interpretation..interpretation + 2,
            little_endian,
        })
    }

    fn as_grey(&self, data: &[u8]) -> Vec<u8> {
        let mut grey = data.to_vec();
        let value = match self.little_endian {
            true => BLACK_IS_ZERO.to_le_bytes(),
            false => BLACK_IS_ZERO.to_be_bytes(),
        };
        grey[self.interpretation.clone()].copy_from_slice(&value);
        grey
    }

    pub fn decode(
        &self,
        data: &[u8],
        check_size: impl FnOnce(u32, u32) -> Result<()>,
    ) -> Result<Decoded> {
        let corrupt = |error: &dyn std::fmt::Display| {
            Error::internal(format!("Input buffer has corrupt header: {error}"))
        };
        let grey = self.as_grey(data);
        let mut decoder = Decoder::new(Cursor::new(&grey)).map_err(|error| corrupt(&error))?;
        let (width, height) = decoder.dimensions().map_err(|error| corrupt(&error))?;
        check_size(width, height)?;
        let rows = match decoder.read_image().map_err(|error| corrupt(&error))? {
            DecodingResult::U8(rows) => rows,
            _ => return Err(corrupt(&"unexpected sample format")),
        };
        let bits = self.colours.len().trailing_zeros() as usize;
        let row_length = (width as usize * bits).div_ceil(8).max(1);
        let pixels = rows.chunks(row_length).flat_map(|row| {
            (0..width as usize).flat_map(move |x| {
                let at = x * bits;
                let shift = 8 - bits - at % 8;
                let byte = row.get(at / 8).copied().unwrap_or(0);
                self.colours[usize::from(byte >> shift) & (self.colours.len() - 1)]
            })
        });
        let image = RgbImage::from_raw(width, height, pixels.collect())
            .ok_or_else(|| corrupt(&"missing pixels"))?;
        Ok(Decoded::still(Format::Tiff, image.into()))
    }
}
