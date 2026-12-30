use super::{big_endian, only_orientation};

const KEPT: &[&[u8]] = &[
    b"acTL", b"bKGD", b"cHRM", b"cICP", b"cLLI", b"fcTL", b"fdAT", b"gAMA", b"hIST", b"iCCP",
    b"mDCV", b"pHYs", b"sBIT", b"sPLT", b"sRGB", b"tRNS",
];

fn checksum(bytes: &[u8]) -> u32 {
    let step = |sum: u32, _| match sum & 1 {
        0 => sum >> 1,
        _ => sum >> 1 ^ 0xedb8_8320,
    };
    let add = |sum, byte: &u8| (0..8).fold(sum ^ u32::from(*byte), step);
    !bytes.iter().fold(!0, add)
}

pub fn clean(data: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(data.len());
    output.extend_from_slice(data.get(..8)?);
    let mut has_exif = false;
    let mut has_picture = false;
    let mut position = 8;
    while let Some(kind) = data.get(position + 4..position + 8) {
        let end = position + 12 + big_endian(data, position, 4)?;
        let chunk = &data[position..end.min(data.len())];
        position = end;
        if kind == b"eXIf" && !has_exif {
            has_exif = true;
            let exif = chunk.get(8..chunk.len() - 4).and_then(only_orientation);
            if let Some(exif) = exif {
                let content = [&b"eXIf"[..], &exif].concat();
                output.extend_from_slice(b"\0\0\0\x1a");
                output.extend_from_slice(&content);
                output.extend_from_slice(&checksum(&content).to_be_bytes());
            }
        } else if kind[0].is_ascii_uppercase() || KEPT.contains(&kind) {
            output.extend_from_slice(chunk);
        }
        has_picture |= kind == b"IDAT";
        if kind == b"IEND" {
            break;
        }
    }
    has_picture.then_some(output)
}
