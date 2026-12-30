use super::{little_endian, only_orientation};

const HAS_EXIF: u8 = 1 << 3;
const HAS_XMP: u8 = 1 << 2;
const KEPT: &[&[u8]] = &[
    b"ALPH", b"ANIM", b"ANMF", b"ICCP", b"VP8 ", b"VP8L", b"VP8X",
];

pub fn clean(data: &[u8]) -> Option<Vec<u8>> {
    let end = (8 + little_endian(data, 4, 4)?).min(data.len());
    let mut output = Vec::with_capacity(end);
    output.extend_from_slice(data.get(..12)?);
    let mut exif = None;
    let mut position = 12;
    while position + 8 <= end {
        let length = little_endian(data, position + 4, 4)?;
        let next = (position + 8 + length + length % 2).min(end);
        let chunk = &data[position..next];
        position = next;
        match &chunk[..4] {
            b"EXIF" if exif.is_none() => exif = Some(only_orientation(&chunk[8..])),
            kind if KEPT.contains(&kind) => output.extend_from_slice(chunk),
            _ => {}
        }
        output.resize(output.len().next_multiple_of(2), 0);
    }
    if output.get(12..16)? == b"VP8X" {
        let flags = output.get_mut(20)?;
        *flags &= !(HAS_EXIF | HAS_XMP);
        if let Some(exif) = exif.flatten() {
            *flags |= HAS_EXIF;
            output.extend_from_slice(b"EXIF\x1a\0\0\0");
            output.extend_from_slice(&exif);
        }
    }
    let size = u32::try_from(output.len() - 8).ok()?;
    output[4..8].copy_from_slice(&size.to_le_bytes());
    Some(output)
}
