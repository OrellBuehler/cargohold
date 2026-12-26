use cargohold_contracts::{Error, Result};
use image::DynamicImage;

use crate::options::Trim;

#[derive(Clone, Copy)]
struct Bounds {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Bounds {
    fn join(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

pub fn trim(image: &DynamicImage, options: &Trim) -> Result<DynamicImage> {
    if image.width() < 3 && image.height() < 3 {
        return Err(Error::internal("Image to trim must be at least 3x3 pixels"));
    }
    let channels = usize::from(image.color().channel_count());
    let background = options.background.unwrap_or_else(|| {
        let mut first = [255; 4];
        first[..channels].copy_from_slice(&image.as_bytes()[..channels]);
        first
    });
    let flat = Plane::flatten(image, background);
    let mut found = flat.bounds(&background[..3], options);
    if channels == 4 {
        let alpha = Plane {
            values: image
                .as_bytes()
                .iter()
                .skip(3)
                .step_by(4)
                .copied()
                .collect(),
            width: image.width() as usize,
            channels: 1,
        };
        found = match (found, alpha.bounds(&background[3..], options)) {
            (Some(colour), Some(alpha)) => Some(colour.join(alpha)),
            (colour, alpha) => colour.or(alpha),
        };
    }
    let Some(found) = found else {
        return Ok(image.clone());
    };
    let left = found.left.saturating_sub(options.margin);
    let top = found.top.saturating_sub(options.margin);
    let right = found
        .right
        .saturating_add(options.margin)
        .min(image.width());
    let bottom = found
        .bottom
        .saturating_add(options.margin)
        .min(image.height());
    Ok(image.crop_imm(left, top, right - left, bottom - top))
}

struct Plane {
    values: Vec<u8>,
    width: usize,
    channels: usize,
}

impl Plane {
    fn flatten(image: &DynamicImage, background: [u8; 4]) -> Self {
        let values = match image {
            DynamicImage::ImageRgba8(image) => image
                .pixels()
                .flat_map(|pixel| {
                    let alpha = u32::from(pixel[3]);
                    [0, 1, 2].map(|channel| {
                        let over = u32::from(pixel[channel]) * alpha;
                        let under = u32::from(background[channel]) * (255 - alpha);
                        ((over + under) / 255) as u8
                    })
                })
                .collect(),
            image => image.as_bytes().to_vec(),
        };
        Self {
            values,
            width: image.width() as usize,
            channels: 3,
        }
    }

    fn bounds(&self, background: &[u8], options: &Trim) -> Option<Bounds> {
        let row_length = self.width * self.channels;
        let height = self.values.len() / row_length;
        let differs = |x: usize, y: usize| {
            (0..self.channels).any(|channel| {
                let value = match options.line_art {
                    true => self.values[y * row_length + x * self.channels + channel],
                    false => self.median(x, y, channel, height),
                };
                f64::from(value.abs_diff(background[channel])) > options.threshold
            })
        };
        let top = (0..height).find(|y| (0..self.width).any(|x| differs(x, *y)))?;
        let bottom = (top..height).rfind(|y| (0..self.width).any(|x| differs(x, *y)))?;
        let left = (0..self.width).find(|x| (top..=bottom).any(|y| differs(*x, y)))?;
        let right = (left..self.width).rfind(|x| (top..=bottom).any(|y| differs(*x, y)))?;
        Some(Bounds {
            left: left as u32,
            top: top as u32,
            right: right as u32 + 1,
            bottom: bottom as u32 + 1,
        })
    }

    fn median(&self, x: usize, y: usize, channel: usize, height: usize) -> u8 {
        let mut around = [0; 9];
        for (index, value) in around.iter_mut().enumerate() {
            let column = (x + index % 3).saturating_sub(1).min(self.width - 1);
            let row = (y + index / 3).saturating_sub(1).min(height - 1);
            *value = self.values[(row * self.width + column) * self.channels + channel];
        }
        around.sort_unstable();
        around[4]
    }
}
