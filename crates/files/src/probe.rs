use std::io;

use bytes::Bytes;

use crate::content::Content;

const BOX_LIMIT: usize = 100_000;
const ORIENTATION: u64 = 274;
const AVIF: &[&[u8]] = &[b"avif", b"avis", b"avio"];
const HEIC: &[&[u8]] = &[
    b"mif1", b"msf1", b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"hevm", b"hevs",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    pub width: i64,
    pub height: i64,
}

impl Dimensions {
    pub fn turned(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
        }
    }
}

type Found = io::Result<Option<Dimensions>>;

fn both(width: i64, height: i64) -> Option<Dimensions> {
    Some(Dimensions { width, height })
}

pub fn dimensions(content: &Content) -> Found {
    let start = content.read(0, 40)?;
    let found = match &start[..] {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => png(content, &start)?,
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => gif(&start),
        [0xff, 0xd8, 0xff, ..] => jpeg(content)?,
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => webp(&start),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => heif(content)?,
        _ => older_format(content, &start)?,
    };
    Ok(found.filter(|found| found.width != 0 && found.height != 0))
}

fn big_endian(bytes: &[u8], offset: usize) -> Option<i64> {
    let bytes = bytes.get(offset..offset + 4)?;
    Some(i64::from(u32::from_be_bytes(bytes.try_into().ok()?)))
}

fn little_endian(bytes: &[u8], offset: usize, length: usize) -> Option<i64> {
    let bytes = bytes.get(offset..offset + length)?;
    let add = |value, byte: &u8| value << 8 | i64::from(*byte);
    Some(bytes.iter().rev().fold(0, add))
}

fn png(content: &Content, start: &[u8]) -> Found {
    let offset = if start.get(12..16) == Some(b"CgBI") {
        32
    } else {
        16
    };
    let size = big_endian(start, offset).zip(big_endian(start, offset + 4));
    let Some(size) = size.and_then(|(width, height)| both(width, height)) else {
        return Ok(None);
    };
    let mut position = 8;
    for _ in 0..BOX_LIMIT {
        let header = content.read(position, 8)?;
        let Some(length) = big_endian(&header, 0) else {
            break;
        };
        match header.get(4..8) {
            None | Some(b"IDAT" | b"IEND") => break,
            Some(b"eXIf")
                if is_turned(&content.read(position + 8, length.min(65_536) as usize)?)? =>
            {
                return Ok(Some(size.turned()));
            }
            Some(_) => position += 12 + length as u64,
        }
    }
    Ok(Some(size))
}

fn gif(start: &[u8]) -> Option<Dimensions> {
    both(little_endian(start, 6, 2)?, little_endian(start, 8, 2)?)
}

fn jpeg(content: &Content) -> Found {
    let mut offset = 2;
    let mut turns = None;
    loop {
        let segment = content.read(offset, 9)?;
        let short = |at: usize| {
            let bytes = segment.get(at..at + 2)?;
            Some(u16::from_be_bytes([bytes[0], bytes[1]]))
        };
        let Some((marker, length)) = short(0).zip(short(2)) else {
            return Ok(None);
        };
        if (0xffc0..=0xffc3).contains(&marker) {
            let size = short(7).zip(short(5));
            let size = size.and_then(|(width, height)| both(width.into(), height.into()));
            return Ok(match turns {
                Some(true) => size.map(Dimensions::turned),
                _ => size,
            });
        }
        if marker == 0xffe1 && turns.is_none() && length > 8 {
            let data = content.read(offset + 4, usize::from(length) - 2)?;
            if let Some(exif) = data.strip_prefix(b"Exif\0\0") {
                turns = Some(is_turned(exif)?);
            }
        }
        offset += 2 + u64::from(length);
    }
}

fn webp(start: &[u8]) -> Option<Dimensions> {
    let size = 0x3fff;
    match start.get(12..16)? {
        b"VP8 " => both(
            little_endian(start, 26, 2)? & size,
            little_endian(start, 28, 2)? & size,
        ),
        b"VP8L" => {
            let bits = little_endian(start, 21, 4)?;
            both((bits & size) + 1, (bits >> 14 & size) + 1)
        }
        b"VP8X" => both(
            little_endian(start, 24, 3)? + 1,
            little_endian(start, 27, 3)? + 1,
        ),
        _ => None,
    }
}

struct Boxes<'a> {
    content: &'a Content,
    left: usize,
}

impl Boxes<'_> {
    fn walk(
        &mut self,
        mut position: u64,
        end: u64,
        found: &mut impl FnMut(&mut Self, &[u8], u64, u64) -> io::Result<()>,
    ) -> io::Result<()> {
        while position < end && self.left > 0 {
            self.left -= 1;
            let header = self.content.read(position, 8)?;
            let Some(size) = big_endian(&header, 0).filter(|_| header.len() == 8) else {
                break;
            };
            let next = position + size as u64;
            if size < 8 || next > end {
                break;
            }
            found(self, &header[4..], position + 8, next)?;
            position = next;
        }
        Ok(())
    }
}

pub fn is_heif(content: &Content) -> io::Result<bool> {
    let head = content.read(0, 4096)?;
    let Some(size) = big_endian(&head, 0).filter(|_| head.get(4..8) == Some(b"ftyp")) else {
        return Ok(false);
    };
    if size < 16 || size as u64 > content.size() {
        return Ok(false);
    }
    let brands = &head[..head.len().min(size as usize)];
    let mut brands = brands.as_chunks::<4>().0.iter().enumerate();
    Ok(brands.any(|(index, brand)| {
        ![0, 1, 3].contains(&index) && (AVIF.contains(&&brand[..]) || HEIC.contains(&&brand[..]))
    }))
}

fn heif(content: &Content) -> Found {
    if !is_heif(content)? {
        return Ok(None);
    }
    let mut largest: Option<Dimensions> = None;
    let mut boxes = Boxes {
        content,
        left: BOX_LIMIT,
    };
    boxes.walk(0, content.size(), &mut |boxes, kind, start, end| {
        if kind != b"meta" {
            return Ok(());
        }
        boxes.walk(start + 4, end, &mut |boxes, kind, start, end| {
            if kind != b"iprp" {
                return Ok(());
            }
            boxes.walk(start, end, &mut |boxes, kind, start, end| {
                if kind != b"ipco" {
                    return Ok(());
                }
                boxes.walk(start, end, &mut |boxes, kind, start, end| {
                    if kind != b"ispe" {
                        return Ok(());
                    }
                    let size = boxes.content.read(start, 12.min(end - start) as usize)?;
                    let size = big_endian(&size, 4).zip(big_endian(&size, 8));
                    if let Some((width, height)) = size
                        && largest.is_none_or(|old| width * height > old.width * old.height)
                    {
                        largest = both(width, height);
                    }
                    Ok(())
                })
            })
        })
    })?;
    Ok(largest)
}

fn older_format(content: &Content, start: &[u8]) -> Found {
    if start.starts_with(b"BM") {
        let signed = |offset| {
            let value = little_endian(start, offset, 4)?;
            Some(i64::from(value as u32 as i32))
        };
        return Ok(signed(18)
            .zip(signed(22))
            .and_then(|(width, height)| both(width, height.abs())));
    }
    if is_tiff(start) {
        return tiff(content, start);
    }
    if start.starts_with(&[0, 0, 1, 0]) || start.starts_with(&[0, 0, 2, 0]) {
        return icon(content);
    }
    if start.starts_with(b"\xff\x0a") {
        return Ok(jxl(&start[2..]));
    }
    if start.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n") {
        return jxl_container(content);
    }
    let text = content.read(0, 65_536)?;
    Ok(svg(&text))
}

fn is_tiff(start: &[u8]) -> bool {
    start.len() >= 8 && (start.starts_with(b"II\x2a") || start.starts_with(b"MM\0\x2a"))
}

fn tiff_tags(content: &Content, start: &[u8]) -> io::Result<Vec<(u64, i64)>> {
    let is_little_endian = start[0] == b'I';
    let number = |bytes: &[u8]| {
        let add = |value, byte: &u8| value << 8 | u64::from(*byte);
        if is_little_endian {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        }
    };
    let offset = number(&start[4..8]);
    let count = content.read(offset, 2)?;
    if count.len() < 2 {
        return Ok(Vec::new());
    }
    let count = number(&count).min(1000) as usize;
    let entries = content.read(offset + 2, count * 12)?;
    let entries = entries.as_chunks::<12>().0.iter().map(|entry| {
        let length = if number(&entry[2..4]) == 3 { 2 } else { 4 };
        (number(&entry[..2]), number(&entry[8..8 + length]) as i64)
    });
    Ok(entries.collect())
}

fn tiff(content: &Content, start: &[u8]) -> Found {
    let tags = tiff_tags(content, start)?;
    let value = |wanted| {
        let mut tags = tags.iter().rev();
        tags.find_map(|(tag, value)| (*tag == wanted).then_some(*value))
    };
    Ok(value(256)
        .zip(value(257))
        .and_then(|(width, height)| both(width, height)))
}

pub fn orientation(exif: &[u8]) -> io::Result<Option<i64>> {
    let content = Content::Bytes(Bytes::copy_from_slice(exif));
    let start = content.read(0, 8)?;
    if !is_tiff(&start) {
        return Ok(None);
    }
    let tags = tiff_tags(&content, &start)?;
    let turn = tags.iter().find(|(tag, _)| *tag == ORIENTATION);
    Ok(turn.map(|(_, turn)| *turn))
}

fn is_turned(exif: &[u8]) -> io::Result<bool> {
    Ok(orientation(exif)?.is_some_and(|turn| (5..=8).contains(&turn)))
}

fn icon(content: &Content) -> Found {
    let count = little_endian(&content.read(4, 2)?, 0, 2).unwrap_or_default();
    let entries = content.read(6, count.min(1000) as usize * 16)?;
    let sizes = entries.chunks(16).filter_map(|entry| {
        let side = |side: u8| if side == 0 { 256 } else { i64::from(side) };
        both(side(entry[0]), side(*entry.get(1)?))
    });
    Ok(sizes.reduce(|best, size| {
        if size.width * size.height > best.width * best.height {
            size
        } else {
            best
        }
    }))
}

fn jxl_container(content: &Content) -> Found {
    let mut position = 0;
    let mut parts = Vec::new();
    for _ in 0..1000 {
        let header = content.read(position, 16)?;
        if header.len() < 8 {
            break;
        }
        let left = content.size() - position;
        let (size, start) = match big_endian(&header, 0) {
            Some(1) => match header.get(8..16) {
                Some(size) => (
                    size.iter()
                        .fold(0, |size, byte| size << 8 | u64::from(*byte)),
                    16,
                ),
                None => break,
            },
            Some(0) => (left, 8),
            size => (size.unwrap_or_default() as u64, 8),
        };
        if size < start || size > left {
            break;
        }
        let body = (size - start).min(64) as usize;
        match &header[4..8] {
            b"jxlc" => {
                let codestream = content.read(position + start, body)?;
                return Ok(codestream.get(2..).and_then(jxl));
            }
            b"jxlp" if parts.len() < 64 => {
                let part = content.read(position + start, body)?;
                parts.extend_from_slice(part.get(4..).unwrap_or_default());
            }
            _ => {}
        }
        position += size;
    }
    Ok(parts.get(2..).and_then(jxl))
}

fn jxl(bytes: &[u8]) -> Option<Dimensions> {
    let mut position = 0;
    let mut bits = |length: usize| {
        let mut value = 0;
        for index in 0..length {
            let byte = bytes.get(position / 8)?;
            value |= i64::from(byte >> (position % 8) & 1) << index;
            position += 1;
        }
        Some(value)
    };
    let explicit = |bits: &mut dyn FnMut(usize) -> Option<i64>| {
        let length = [9, 13, 18, 30][bits(2)? as usize];
        Some(1 + bits(length)?)
    };
    let is_small = bits(1)? == 1;
    let height = if is_small {
        8 * (1 + bits(5)?)
    } else {
        explicit(&mut bits)?
    };
    let width = match bits(3)? {
        0 if is_small => 8 * (1 + bits(5)?),
        0 => explicit(&mut bits)?,
        1 => height,
        2 => height * 6 / 5,
        3 => height * 4 / 3,
        4 => height * 3 / 2,
        5 => height * 16 / 9,
        6 => height * 5 / 4,
        _ => height * 2,
    };
    both(width, height)
}

fn is_space(char: char) -> bool {
    char.is_whitespace() || char == '\u{feff}'
}

fn svg(data: &[u8]) -> Option<Dimensions> {
    let head = String::from_utf8_lossy(&data[..data.len().min(1000)]).to_ascii_lowercase();
    let is_svg = head.match_indices("<svg").any(|(index, tag)| {
        let next = head[index + tag.len()..].chars().next();
        next.is_some_and(|next| next == '>' || is_space(next))
    });
    let is_xml = head.trim_start_matches(is_space).starts_with("<?xml") && head.contains("<svg");
    if !is_svg && !is_xml {
        return None;
    }
    let text = String::from_utf8_lossy(data).to_ascii_lowercase();
    let tag = &text[text.find("<svg")?..];
    let tag = &tag[..=tag.find('>')?];

    let width = length(tag, "width");
    let height = length(tag, "height");
    if let (Some(width), Some(height)) = (width, height) {
        return rounded(width, height);
    }
    let view_box = value_of(tag, "viewbox", |char| {
        char.is_ascii_digit() || ".,+-".contains(char) || is_space(char)
    })?;
    let view_box: Vec<f64> = view_box
        .trim_matches(is_space)
        .split(|char| char == ',' || is_space(char))
        .filter(|part| !part.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [_, _, view_width, view_height] = view_box[..] else {
        return None;
    };
    match (width, height) {
        (Some(width), _) => rounded(width, width / view_width * view_height),
        (_, Some(height)) => rounded(height / view_height * view_width, height),
        _ => rounded(view_width, view_height),
    }
}

fn rounded(width: f64, height: f64) -> Option<Dimensions> {
    let round = |side: f64| side.is_finite().then(|| (side + 0.5).floor() as i64);
    both(round(width)?, round(height)?)
}

fn value_of<'a>(tag: &'a str, name: &str, is_value: impl Fn(char) -> bool) -> Option<&'a str> {
    tag.match_indices(name).find_map(|(index, name)| {
        let rest = tag[index + name.len()..].trim_start_matches(is_space);
        let rest = rest.strip_prefix('=')?.trim_start_matches(is_space);
        let rest = rest.strip_prefix(['"', '\'']).unwrap_or(rest);
        let rest = rest.trim_start_matches(is_space);
        let end = rest.find(|char| !is_value(char)).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}

fn length(tag: &str, name: &str) -> Option<f64> {
    let value = value_of(tag, name, |char| !"\"'>".contains(char) && !is_space(char))?;
    if value.ends_with('%') {
        return None;
    }
    (1..=value.len())
        .rev()
        .filter(|end| value.is_char_boundary(*end))
        .map(|end| &value[..end])
        .filter(|start| start.ends_with(|char: char| char.is_ascii_digit() || char == '.'))
        .find_map(|start| start.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size_of(data: &[u8]) -> Option<(i64, i64)> {
        let content = Content::Bytes(data.to_vec().into());
        let found = dimensions(&content).unwrap()?;
        Some((found.width, found.height))
    }

    #[test]
    fn vector_images_have_sizes() {
        for (svg, size) in [
            (r#"<svg width="10" height="20.5">"#, Some((10, 21))),
            (r#"<SVG width='1e2px' HEIGHT = 4>"#, Some((100, 4))),
            (r#"<svg viewBox="0 0 30 40">"#, Some((30, 40))),
            (r#"<svg width="60" viewBox="0,0,30,40">"#, Some((60, 80))),
            (r#"<svg height="100%" viewBox="0 0 3 4">"#, Some((3, 4))),
            (r#"<svg width="100%" height="100%">"#, None),
            (r#"<svg width="0" height="5">"#, None),
            ("<svgs width='1' height='1'>", None),
        ] {
            assert_eq!(size_of(svg.as_bytes()), size, "{svg}");
        }
    }

    #[test]
    fn broken_images_have_no_size() {
        for data in [
            &b""[..],
            b"\x89PNG\r\n\x1a\n",
            b"\xff\xd8\xff\xe0\0\x10",
            b"GIF89a\x01",
            b"RIFF\0\0\0\0WEBPVP8X",
            b"\0\0\0\x18ftypavif\0\0\0\0avifmif1",
            b"BM",
            b"\xff\x0a",
            b"II\x2a\0\xff\xff\xff\xff",
            b"\0\0\x01\0\xff\xff",
        ] {
            assert_eq!(size_of(data), None, "{data:?}");
        }
    }
}
