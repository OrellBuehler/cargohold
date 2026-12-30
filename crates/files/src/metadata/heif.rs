use std::{collections::HashMap, ops::Range};

use super::{
    big_endian,
    boxes::{Boxes, Part},
    exif_with,
    patches::Patches,
};

const PICTURES: &[&[u8]] = &[
    b"av01", b"avc1", b"grid", b"hev1", b"hvc1", b"hvt1", b"iden", b"iovl", b"jpeg", b"tmap",
    b"vvc1",
];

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

fn metadata_items(boxes: &Boxes<'_>, list: &Part) -> Option<HashMap<usize, bool>> {
    let (data, list) = (boxes.data, &list.body);
    let count = if *data.get(list.start)? == 0 { 2 } else { 4 };
    let mut items = HashMap::new();
    for entry in boxes.parts(list.start + 4 + count..list.end)? {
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
        } else if !PICTURES.contains(&kind) {
            return None;
        }
    }
    Some(items)
}

pub fn clean(boxes: &Boxes<'_>, body: Range<usize>, patches: &mut Patches) -> Option<()> {
    let parts = boxes.parts(body.start + 4..body.end)?;
    let part = |kind: &[u8; 4]| parts.iter().find(|part| part.kind == *kind);
    let Some(list) = part(b"iinf") else {
        return Some(());
    };
    let mut items = metadata_items(boxes, list)?;
    if items.is_empty() {
        return Some(());
    }
    let mut reader = Reader {
        data: boxes.data,
        position: part(b"iloc")?.body.start,
    };
    let version = reader.next(1)?;
    reader.next(3)?;
    let sizes = reader.next(1)?;
    let (offset_size, length_size) = (sizes >> 4, sizes & 15);
    let sizes = reader.next(1)?;
    let (base_size, index_size) = (sizes >> 4, if version == 0 { 0 } else { sizes & 15 });
    let id_size = if version < 2 { 2 } else { 4 };
    for _ in 0..reader.next(id_size)? {
        let item = items.remove(&reader.next(id_size)?);
        let method = if version == 0 {
            0
        } else {
            reader.next(2)? & 15
        };
        let is_elsewhere = reader.next(2)? != 0;
        let base = reader.next(base_size)?;
        let count = reader.next(2)?;
        let Some(is_exif) = item else {
            reader.position += count * (index_size + offset_size + length_size);
            continue;
        };
        for index in 0..count {
            reader.next(index_size)?;
            let offset = reader.next(offset_size)?;
            let length = reader.next(length_size)?;
            if is_elsewhere || length == 0 {
                return None;
            }
            let within = match method {
                0 => 0..u64::MAX,
                1 => boxes.place(part(b"idat")?.body.clone()),
                _ => return None,
            };
            let start = within.start.checked_add(base as u64)?;
            let start = start.checked_add(offset as u64)?;
            let end = start.checked_add(length as u64)?;
            if end > within.end {
                return None;
            }
            let content = match is_exif && index == 0 && length >= 30 {
                true => [&[0; 4], &exif_with(1)[..]].concat(),
                false => Vec::new(),
            };
            patches.replace(start..end, content)?;
        }
    }
    items.is_empty().then_some(())
}
