use std::{io, ops::Range};

use super::{big_endian, heif, movie, patches::Patches};
use crate::content::Content;

const DESCRIPTION_LIMIT: u64 = 64 * 1024 * 1024;

pub struct Part {
    pub body: Range<usize>,
    pub kind: [u8; 4],
    pub start: usize,
}

pub struct Boxes<'a> {
    pub data: &'a [u8],
    pub offset: u64,
}

fn header(data: &[u8], start: usize, rest: u64) -> Option<([u8; 4], u64, u64)> {
    let kind = *data.get(start + 4..start + 8)?.as_array()?;
    let (header, size) = match big_endian(data, start, 4)? {
        0 => (8, rest),
        1 => (16, big_endian(data, start + 8, 8)? as u64),
        size => (8, size as u64),
    };
    (size >= header && size <= rest).then_some((kind, header, size))
}

impl Boxes<'_> {
    pub fn parts(&self, range: Range<usize>) -> Option<Vec<Part>> {
        let mut found = Vec::new();
        let mut start = range.start;
        while start < range.end {
            if range.end - start == 4 && self.data.get(start..range.end)? == [0; 4] {
                break;
            }
            let (kind, header, size) = header(self.data, start, (range.end - start) as u64)?;
            let end = start + size as usize;
            found.push(Part {
                body: start + header as usize..end,
                kind,
                start,
            });
            start = end;
        }
        Some(found)
    }

    pub fn place(&self, range: Range<usize>) -> Range<u64> {
        self.offset + range.start as u64..self.offset + range.end as u64
    }

    pub fn free(&self, patches: &mut Patches, part: &Part) -> Option<()> {
        let name = part.start + 4..part.start + 8;
        patches.replace(self.place(name), b"free".to_vec())?;
        patches.erase(self.place(part.body.clone()))
    }
}

pub fn clean(content: &Content, is_picture: bool) -> io::Result<Option<Patches>> {
    let size = content.size();
    let mut patches = Patches::new(size);
    let mut found = movie::Found::default();
    let mut has_fragments = false;
    let mut has_items = false;
    let mut position = 0;
    while position < size {
        let start = content.read(position, 16)?;
        let Some((kind, header, length)) = header(&start, 0, size - position) else {
            return Ok(None);
        };
        let end = position + length;
        let is_description = match &kind {
            b"meta" => is_picture,
            b"moov" => true,
            _ => false,
        };
        let done = if is_description {
            if length > DESCRIPTION_LIMIT {
                return Ok(None);
            }
            let boxes = Boxes {
                data: &content.read(position, length as usize)?,
                offset: position,
            };
            let body = header as usize..length as usize;
            match &kind {
                b"meta" => {
                    has_items = true;
                    heif::clean(&boxes, body, &mut patches)
                }
                _ => movie::clean(&boxes, body, &mut patches, &mut found),
            }
        } else {
            has_fragments |= &kind == b"moof";
            match &kind {
                b"ftyp" | b"mdat" | b"mfra" | b"moof" | b"pdin" | b"sidx" | b"ssix" | b"styp"
                | b"wide" => Some(()),
                _ => patches
                    .replace(position + 4..position + 8, b"free".to_vec())
                    .and_then(|()| patches.erase(position + header..end)),
            }
        };
        if done.is_none() {
            return Ok(None);
        }
        position = end;
    }
    let is_complete = has_items || found.has_picture;
    let is_known = is_complete && !(has_fragments && found.has_removed);
    Ok(is_known.then_some(patches))
}
