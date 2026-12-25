use cargohold_contracts::Result;
use image::{DynamicImage, GenericImageView};

const GRID: u32 = 32;
const SKIN: [f64; 3] = [0.78, 0.57, 0.44];

pub fn by_entropy(image: &DynamicImage, wanted: (u32, u32)) -> (u32, u32) {
    let (mut left, mut top) = (0, 0);
    let (mut width, mut height) = (image.width(), image.height());
    let step = (width - wanted.0)
        .div_ceil(8)
        .max((height - wanted.1).div_ceil(8));
    while width > wanted.0 || height > wanted.1 {
        let slice = step.min(width - wanted.0);
        if slice > 0 {
            let first = entropy(image, left, top, slice, height);
            let last = entropy(image, left + width - slice, top, slice, height);
            width -= slice;
            left += if first < last { slice } else { 0 };
        }
        let slice = step.min(height - wanted.1);
        if slice > 0 {
            let first = entropy(image, left, top, width, slice);
            let last = entropy(image, left, top + height - slice, width, slice);
            height -= slice;
            top += if first < last { slice } else { 0 };
        }
    }
    (left, top)
}

fn entropy(image: &DynamicImage, left: u32, top: u32, width: u32, height: u32) -> f64 {
    let mut counts = [[0_u32; 256]; 4];
    for (_, _, pixel) in image.view(left, top, width, height).pixels() {
        for (counts, value) in counts.iter_mut().zip(pixel.0) {
            counts[usize::from(value)] += 1;
        }
    }
    let channels = usize::from(image.color().channel_count());
    let total = f64::from(width) * f64::from(height) * channels as f64;
    let shares = counts[..channels]
        .iter()
        .flatten()
        .filter(|count| **count > 0);
    shares
        .map(|count| {
            let share = f64::from(*count) / total;
            -share * share.log2()
        })
        .sum()
}

pub fn by_attention(image: &DynamicImage, wanted: (u32, u32)) -> Result<(u32, u32)> {
    let small = image.resize_exact(GRID, GRID, image::imageops::FilterType::Triangle);
    let across = f64::from(GRID) / f64::from(image.width());
    let down = f64::from(GRID) / f64::from(image.height());
    let colours: Vec<[f64; 3]> = small
        .to_rgb8()
        .pixels()
        .map(|pixel| to_xyz(pixel.0))
        .collect();
    let grid = GRID as usize;
    let light = |x: usize, y: usize| colours[y * grid + x][1];
    let scores = (0..grid * grid).map(|index| {
        let (x, y) = (index % grid, index / grid);
        let around = light(x.saturating_sub(1), y)
            + light((x + 1).min(grid - 1), y)
            + light(x, y.saturating_sub(1))
            + light(x, (y + 1).min(grid - 1));
        let edge = (4.0 * light(x, y) - around).abs() * 5.0;
        let colour = colours[index];
        if colour[1] <= 5.0 {
            return edge;
        }
        let length = length(colour);
        let distance = [0, 1, 2].map(|channel| colour[channel] / length - SKIN[channel]);
        edge + 100.0 - 100.0 * self::length(distance) + redness(colour)
    });
    let scores: Vec<f64> = scores.collect();
    let sigma = (f64::from(wanted.0) * across).hypot(f64::from(wanted.1) * down) / 10.0;
    let scores = blur(&scores, sigma.max(1.0));
    let mut best = 0;
    for (index, score) in scores.iter().enumerate() {
        if *score > scores[best] {
            best = index;
        }
    }
    let centre = |at: usize, scale: f64, wanted: u32, side: u32| {
        let at = (at as f64 / scale) as i64 - i64::from(wanted / 2);
        at.clamp(0, i64::from(side - wanted)) as u32
    };
    Ok((
        centre(best % grid, across, wanted.0, image.width()),
        centre(best / grid, down, wanted.1, image.height()),
    ))
}

fn length(vector: [f64; 3]) -> f64 {
    vector.iter().map(|part| part * part).sum::<f64>().sqrt()
}

fn to_xyz(colour: [u8; 3]) -> [f64; 3] {
    let [red, green, blue] = colour.map(|channel| {
        let channel = f64::from(channel) / 255.0;
        100.0
            * match channel <= 0.04045 {
                true => channel / 12.92,
                false => ((channel + 0.055) / 1.055).powf(2.4),
            }
    });
    [
        0.4124 * red + 0.3576 * green + 0.1805 * blue,
        0.2126 * red + 0.7152 * green + 0.0722 * blue,
        0.0193 * red + 0.1192 * green + 0.9505 * blue,
    ]
}

fn redness(colour: [f64; 3]) -> f64 {
    let root = |share: f64| match share > 0.008856 {
        true => share.cbrt(),
        false => 7.787 * share + 16.0 / 116.0,
    };
    500.0 * (root(colour[0] / 95.047) - root(colour[1] / 100.0))
}

fn blur(scores: &[f64], sigma: f64) -> Vec<f64> {
    let grid = GRID as usize;
    let radius = (sigma * 3.0).ceil() as i64;
    let weights: Vec<f64> = (-radius..=radius)
        .map(|at| (-((at * at) as f64) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = weights.iter().sum();
    let pass = |scores: &[f64], at: &dyn Fn(usize, i64) -> usize| {
        let blurred = (0..grid * grid).map(|index| {
            let weighted = weights.iter().zip(-radius..=radius);
            weighted
                .map(|(weight, offset)| weight * scores[at(index, offset)])
                .sum::<f64>()
                / total
        });
        blurred.collect::<Vec<f64>>()
    };
    let shift = |at: usize, offset: i64| (at as i64 + offset).clamp(0, grid as i64 - 1) as usize;
    let rows = pass(scores, &|index, offset| {
        index / grid * grid + shift(index % grid, offset)
    });
    pass(&rows, &|index, offset| {
        shift(index / grid, offset) * grid + index % grid
    })
}
