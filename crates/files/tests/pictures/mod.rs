use bytes::Bytes;
use image::{
    DynamicImage, GenericImageView, ImageEncoder, Rgb, RgbImage,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
    metadata::Orientation,
};

const COLOURS: [(&str, [u8; 3]); 4] = [
    ("red", [220, 20, 20]),
    ("green", [20, 180, 20]),
    ("blue", [20, 20, 220]),
    ("yellow", [220, 220, 20]),
];

pub fn turned(extension: &str, turn: u8) -> Bytes {
    let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend([turn, 0, 0, 0, 0, 0, 0, 0]);
    turned_with(extension, turn, exif)
}

pub fn turned_with(extension: &str, turn: u8, exif: Vec<u8>) -> Bytes {
    let picture = RgbImage::from_fn(60, 80, |x, y| {
        let place = u32::from(x >= 30) + 2 * u32::from(y >= 40);
        Rgb(COLOURS[place as usize].1)
    });
    let mut picture = DynamicImage::from(picture);
    let back = match turn {
        6 => 8,
        8 => 6,
        turn => turn,
    };
    picture.apply_orientation(Orientation::from_exif(back).unwrap());
    let mut data = Vec::new();
    match extension {
        "jpg" => write(JpegEncoder::new_with_quality(&mut data, 95), &picture, exif),
        "png" => write(PngEncoder::new(&mut data), &picture, exif),
        _ => write(WebPEncoder::new_lossless(&mut data), &picture, exif),
    }
    data.into()
}

fn write(mut encoder: impl ImageEncoder, picture: &DynamicImage, exif: Vec<u8>) {
    encoder.set_exif_metadata(exif).unwrap();
    picture.write_with_encoder(encoder).unwrap();
}

pub fn corners(data: &[u8]) -> [&'static str; 4] {
    let image = image::load_from_memory(data).unwrap();
    let (width, height) = image.dimensions();
    let (right, bottom) = (width - 1 - width / 4, height - 1 - height / 4);
    [
        (width / 4, height / 4),
        (right, height / 4),
        (width / 4, bottom),
        (right, bottom),
    ]
    .map(|(x, y)| {
        let pixel = image.get_pixel(x, y).0;
        let distance = |colour: [u8; 3]| -> u32 {
            let parts = colour.iter().zip(pixel);
            parts.map(|(a, b)| u32::from(a.abs_diff(b))).sum()
        };
        let closest = COLOURS.iter().min_by_key(|(_, colour)| distance(*colour));
        closest.unwrap().0
    })
}
