use std::io::Cursor;

use bytes::Bytes;
use cargohold_images::{Encoded, Format, Load, Output, Sharp};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

fn picture(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let (across, down) = (x * 255 / width, y * 255 / height);
        let alpha = (x + y) * 510 / (width + height);
        Rgba([
            across as u8,
            down as u8,
            (255 - across) as u8,
            alpha.saturating_sub(64).min(255) as u8,
        ])
    })
}

fn convert(picture: &DynamicImage, output: Output) -> Encoded {
    let mut data = Cursor::new(Vec::new());
    picture.write_to(&mut data, ImageFormat::Png).unwrap();
    let sharp = Sharp::new(data.into_inner().into(), Load::default());
    sharp.to_format(output).encode().unwrap()
}

fn read(data: Bytes) -> DynamicImage {
    let output = Output {
        format: Some(Format::Png),
        ..Output::default()
    };
    let sharp = Sharp::new(data, Load::default());
    let png = sharp.to_format(output).encode().unwrap();
    image::load_from_memory(&png.data).unwrap()
}

fn largest_difference(one: &RgbaImage, other: &RgbaImage) -> u8 {
    assert_eq!(one.dimensions(), other.dimensions());
    let differences = one.pixels().zip(other.pixels()).flat_map(|(one, other)| {
        let visible = |part| u16::from(one[part].abs_diff(other[part])) * u16::from(one[3]) / 255;
        let hidden = u16::from(one[3].abs_diff(other[3]));
        [visible(0), visible(1), visible(2), hidden]
    });
    differences.max().unwrap() as u8
}

fn outputs(format: Format) -> [Output; 2] {
    [false, true].map(|lossless| Output {
        format: Some(format),
        quality: Some(90),
        lossless,
        ..Output::default()
    })
}

#[test]
fn webp_and_avif_keep_colours_and_transparency() {
    for format in [Format::Webp, Format::Avif] {
        for (width, height) in [(301, 203), (1, 1), (17, 640)] {
            let picture = picture(width, height);
            let opaque = DynamicImage::ImageRgb8(DynamicImage::from(picture.clone()).to_rgb8());
            for output in outputs(format) {
                let limit = if output.lossless { 0 } else { 12 };
                let read_back = read(convert(&picture.clone().into(), output.clone()).data);
                let difference = largest_difference(&picture, &read_back.to_rgba8());
                assert!(difference <= limit, "{format:?} {width} {difference}");
                let read_back = read(convert(&opaque, output).data);
                assert!(!read_back.color().has_alpha());
                let difference = largest_difference(&opaque.to_rgba8(), &read_back.to_rgba8());
                assert!(difference <= limit, "{format:?} {width} {difference}");
            }
        }
    }
}

#[test]
fn large_images_with_transparency_become_webp() {
    let picture = picture(1300, 900);
    for output in outputs(Format::Webp) {
        let read_back = read(convert(&picture.clone().into(), output).data).to_rgba8();
        assert!(largest_difference(&picture, &read_back) <= 12);
    }
}

#[test]
fn hidden_colours_stay_only_when_asked() {
    let picture = RgbaImage::from_pixel(64, 64, Rgba([200, 40, 90, 0]));
    for lossless in [false, true] {
        for exact in [false, true] {
            let output = Output {
                format: Some(Format::Webp),
                lossless,
                exact,
                ..Output::default()
            };
            let read_back = read(convert(&picture.clone().into(), output).data).to_rgba8();
            let stays = read_back.pixels().all(|pixel| pixel[0] > 190);
            assert_eq!(stays, exact, "lossless: {lossless}");
        }
    }
}

#[test]
fn a_low_alpha_quality_leaves_few_steps_of_transparency() {
    let output = Output {
        format: Some(Format::Webp),
        alpha_quality: Some(10),
        ..Output::default()
    };
    let read_back = read(convert(&picture(300, 200).into(), output).data).to_rgba8();
    let mut steps: Vec<u8> = read_back.pixels().map(|pixel| pixel[3]).collect();
    steps.sort_unstable();
    steps.dedup();
    assert_eq!(steps, [0, 85, 170, 255]);
}

#[test]
fn avif_halves_the_colours_when_asked() {
    let picture = DynamicImage::from(DynamicImage::from(picture(301, 203)).to_rgb8());
    let output = Output {
        format: Some(Format::Avif),
        quality: Some(90),
        full_chroma: Some(false),
        ..Output::default()
    };
    let read_back = read(convert(&picture, output).data);
    let difference = largest_difference(&picture.to_rgba8(), &read_back.to_rgba8());
    assert!(difference <= 12, "{difference}");
}

fn grey_tiff(bits: &[u16], interpretation: u16, picture: &[u8]) -> Bytes {
    let fields = [
        (256, 4),
        (257, 2),
        (258, bits[0]),
        (259, 1),
        (262, interpretation),
        (273, 8),
        (277, bits.len() as u16),
        (279, picture.len() as u16),
    ];
    let mut data = b"MM\0*".to_vec();
    data.extend((8 + picture.len() as u32).to_be_bytes());
    data.extend(picture);
    data.extend((fields.len() as u16).to_be_bytes());
    for (tag, value) in fields {
        let count = if tag == 258 { bits.len() as u32 } else { 1 };
        data.extend(u16::to_be_bytes(tag));
        data.extend(b"\0\x03");
        data.extend(count.to_be_bytes());
        data.extend(value.to_be_bytes());
        data.extend(if count == 2 { value } else { 0 }.to_be_bytes());
    }
    data.extend([0; 4]);
    data.into()
}

#[test]
fn grey_tiff_files_are_read() {
    let steps = [0, 17, 34, 51, 255, 238, 221, 204];
    let nibbles = [0x01, 0x23, 0xfe, 0xdc];
    let turned = nibbles.map(|pair: u8| !pair);
    for (name, data) in [
        ("black is zero", grey_tiff(&[4], 1, &nibbles)),
        ("white is zero", grey_tiff(&[4], 0, &turned)),
    ] {
        let grey = steps.map(|step| [step; 3]).concat();
        assert_eq!(read(data).to_rgb8().into_raw(), grey, "{name}");
    }
    let samples = steps.map(|step| [step, 255 - step]).concat();
    let picture = read(grey_tiff(&[8, 8], 1, &samples)).to_rgba8().into_raw();
    let expected = steps.map(|step| [step, step, step, 255 - step]).concat();
    assert_eq!(picture, expected);
}
