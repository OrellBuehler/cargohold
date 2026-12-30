use std::{collections::HashMap, ops::Range};

use super::{big_endian, exif_with};

const PICTURES: &[&[u8; 4]] = &[
    b"av01", b"avc1", b"grid", b"hev1", b"hvc1", b"hvt1", b"iden", b"iovl", b"jpeg", b"tmap",
    b"vvc1",
];
const TRACKS: &[&[u8]] = &[b"auxv", b"pict", b"vide"];

struct Part<'a> {
    body: Range<usize>,
    kind: &'a [u8; 4],
    start: usize,
}

fn parts(data: &[u8], range: Range<usize>) -> Option<Vec<Part<'_>>> {
    let mut found = Vec::new();
    let mut start = range.start;
    while start < range.end {
        let kind = data.get(start + 4..start + 8)?.as_array()?;
        let (header, size) = match big_endian(data, start, 4)? {
            0 => (8, range.end - start),
            1 => (16, big_endian(data, start + 8, 8)?),
            size => (8, size),
        };
        let end = start.checked_add(size)?;
        if size < header || end > range.end {
            return None;
        }
        found.push(Part {
            body: start + header..end,
            kind,
            start,
        });
        start = end;
    }
    Some(found)
}

fn erase(output: &mut [u8], part: &Part<'_>) {
    output[part.start + 4..part.start + 8].copy_from_slice(b"free");
    output[part.body.clone()].fill(0);
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl Reader<'_> {
    fn next(&mut self, length: usize) -> Option<usize> {
        let value = big_endian(self.data, self.position, length)?;
        self.position += length;
        Some(value)
    }
}

fn metadata_items(data: &[u8], list: &Part<'_>) -> Option<HashMap<usize, bool>> {
    let list = &list.body;
    let count = if *data.get(list.start)? == 0 { 2 } else { 4 };
    let mut items = HashMap::new();
    for entry in parts(data, list.start + 4 + count..list.end)? {
        let start = entry.body.start;
        let length = match data.get(start)? {
            2 => 2,
            3 => 4,
            _ => return None,
        };
        let id = big_endian(data, start + 4, length)?;
        let kind = data.get(start + 6 + length..start + 10 + length)?;
        let is_exif = kind == b"Exif";
        if is_exif || kind == b"mime" || kind == b"uri " {
            items.insert(id, is_exif);
        } else if !PICTURES.iter().any(|picture| *picture == kind) {
            return None;
        }
    }
    Some(items)
}

fn clean_items(data: &[u8], output: &mut [u8], body: Range<usize>) -> Option<()> {
    let parts = parts(data, body.start + 4..body.end)?;
    let part = |kind: &[u8; 4]| parts.iter().find(|part| part.kind == kind);
    let Some(list) = part(b"iinf") else {
        return Some(());
    };
    let mut items = metadata_items(data, list)?;
    if items.is_empty() {
        return Some(());
    }
    let mut reader = Reader {
        data,
        position: part(b"iloc")?.body.start,
    };
    let version = reader.next(1)?;
    reader.next(3)?;
    let sizes = reader.next(1)?;
    let (offset_size, length_size) = (sizes >> 4, sizes & 15);
    let sizes = reader.next(1)?;
    let (base_size, index_size) = (sizes >> 4, if version == 0 { 0 } else { sizes & 15 });
    let id_size = if version < 2 { 2 } else { 4 };
    let mut unerased = data.len();
    for _ in 0..reader.next(id_size)? {
        let id = reader.next(id_size)?;
        let method = if version == 0 {
            0
        } else {
            reader.next(2)? & 15
        };
        let is_elsewhere = reader.next(2)? != 0;
        let base = reader.next(base_size)?;
        let item = items.remove(&id);
        for index in 0..reader.next(2)? {
            reader.next(index_size)?;
            let offset = reader.next(offset_size)?;
            let length = reader.next(length_size)?;
            let Some(is_exif) = item else {
                continue;
            };
            if is_elsewhere || length == 0 {
                return None;
            }
            let within = match method {
                0 => 0..data.len(),
                1 => part(b"idat")?.body.clone(),
                _ => return None,
            };
            let start = within.start.checked_add(base)?.checked_add(offset)?;
            let end = start.checked_add(length)?;
            if end > within.end {
                return None;
            }
            unerased = unerased.checked_sub(length)?;
            let bytes = &mut output[start..end];
            bytes.fill(0);
            if is_exif
                && index == 0
                && let Some(exif) = bytes.get_mut(4..30)
            {
                exif.copy_from_slice(&exif_with(1));
            }
        }
    }
    items.is_empty().then_some(())
}

fn clean_tracks(
    data: &[u8],
    output: &mut [u8],
    body: Range<usize>,
    inner: &[&[u8; 4]],
) -> Option<()> {
    for part in parts(data, body)? {
        match part.kind {
            b"meta" | b"udta" | b"uuid" => erase(output, &part),
            b"hdlr" => {
                let start = part.body.start + 8;
                if !TRACKS.contains(&data.get(start..start + 4)?) {
                    return None;
                }
            }
            kind if inner.first() == Some(&kind) => {
                clean_tracks(data, output, part.body, &inner[1..])?;
            }
            _ => {}
        }
    }
    Some(())
}

pub fn clean(data: &[u8]) -> Option<Vec<u8>> {
    let mut output = data.to_vec();
    let mut has_picture = false;
    for part in parts(data, 0..data.len())? {
        match part.kind {
            b"meta" => clean_items(data, &mut output, part.body)?,
            b"moov" => clean_tracks(data, &mut output, part.body, &[b"trak", b"mdia"])?,
            b"ftyp" | b"mdat" => continue,
            _ => {
                erase(&mut output, &part);
                continue;
            }
        }
        has_picture = true;
    }
    has_picture.then_some(output)
}
