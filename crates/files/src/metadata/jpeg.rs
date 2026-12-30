use super::{big_endian, only_orientation};

fn next_marker(data: &[u8], start: usize) -> Option<usize> {
    let mut pairs = data.get(start..)?.windows(2);
    let found =
        pairs.position(|pair| pair[0] == 0xff && !matches!(pair[1], 0 | 1 | 0xd0..=0xd8 | 0xff));
    found.map(|found| start + found)
}

pub fn clean(data: &[u8]) -> Option<Vec<u8>> {
    let mut head = b"\xff\xd8".to_vec();
    let mut kept = Vec::with_capacity(data.len());
    let mut exif = None;
    let mut has_picture = false;
    let mut position = 2;
    while let Some(start) = next_marker(data, position) {
        let marker = data[start + 1];
        let Some(length) = big_endian(data, start + 2, 2).filter(|_| marker != 0xd9) else {
            break;
        };
        let mut end = start + 2 + length;
        let Some(body) = data.get(start + 4..end) else {
            break;
        };
        if marker == 0xda {
            end = next_marker(data, end).unwrap_or(data.len());
            has_picture = true;
        }
        position = end;
        match marker {
            0xe0 if body.starts_with(b"JFIF\0") && body.len() >= 14 && head.len() == 2 => {
                head.extend_from_slice(b"\xff\xe0\0\x10");
                head.extend_from_slice(&body[..12]);
                head.extend_from_slice(&[0, 0]);
            }
            0xe1 if body.starts_with(b"Exif\0\0") && exif.is_none() => {
                exif = Some(only_orientation(body));
            }
            0xc0..=0xcf | 0xda..=0xdf => kept.extend_from_slice(&data[start..end]),
            0xe2 if body.starts_with(b"ICC_PROFILE\0") => {
                kept.extend_from_slice(&data[start..end]);
            }
            0xee if body.starts_with(b"Adobe") => kept.extend_from_slice(&data[start..end]),
            _ => {}
        }
    }
    if let Some(exif) = exif.flatten() {
        head.extend_from_slice(b"\xff\xe1\0\x22Exif\0\0");
        head.extend_from_slice(&exif);
    }
    has_picture.then(|| [&head[..], &kept, b"\xff\xd9"].concat())
}
