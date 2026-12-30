use std::{collections::HashSet, ops::Range};

use super::{
    big_endian,
    boxes::{Boxes, Part},
    patches::Patches,
};

const COMPRESSOR: Range<usize> = 50..82;
const SPHERICAL: &[u8] = b"\xff\xcc\x82\x63\xf8\x55\x4a\x93\x88\x14\x58\x7a\x02\x52\x1f\xdd";
const TRACKS: &[&[u8]] = &[b"auxv", b"clcp", b"pict", b"soun", b"vide"];

#[derive(Default)]
pub struct Found {
    pub has_picture: bool,
    pub has_removed: bool,
}

struct Track {
    description: Vec<Part>,
    handler: [u8; 4],
    id: usize,
    parts: Vec<Part>,
}

fn find<'a>(parts: &'a [Part], kind: &[u8; 4]) -> Option<&'a Part> {
    parts.iter().find(|part| part.kind == *kind)
}

fn inner(boxes: &Boxes<'_>, parts: &[Part], kind: &[u8; 4]) -> Option<Vec<Part>> {
    boxes.parts(find(parts, kind)?.body.clone())
}

fn erase_dates(boxes: &Boxes<'_>, patches: &mut Patches, part: &Part) -> Option<()> {
    let start = part.body.start;
    let length = if *boxes.data.get(start)? == 1 { 16 } else { 8 };
    let end = (start + 4 + length).min(part.body.end);
    patches.erase(boxes.place(start + 4..end))
}

fn erase_name(boxes: &Boxes<'_>, patches: &mut Patches, part: &Part) -> Option<()> {
    let start = part.body.start + 24;
    patches.erase(boxes.place(start.min(part.body.end)..part.body.end))
}

fn read_track(boxes: &Boxes<'_>, part: &Part) -> Option<Track> {
    let parts = boxes.parts(part.body.clone())?;
    let head = &find(&parts, b"tkhd")?.body;
    let length = if *boxes.data.get(head.start)? == 1 {
        16
    } else {
        8
    };
    let media = inner(boxes, &parts, b"mdia")?;
    let handler = find(&media, b"hdlr")?.body.start + 8;
    Some(Track {
        handler: *boxes.data.get(handler..handler + 4)?.as_array()?,
        id: big_endian(boxes.data, head.start + 4 + length, 4)?,
        description: media,
        parts,
    })
}

fn clean_track(
    boxes: &Boxes<'_>,
    patches: &mut Patches,
    track: &Track,
    removed: &HashSet<usize>,
) -> Option<()> {
    for part in &track.parts {
        match &part.kind {
            b"meta" | b"udta" => boxes.free(patches, part)?,
            b"uuid" if !boxes.data[part.body.clone()].starts_with(SPHERICAL) => {
                boxes.free(patches, part)?;
            }
            b"tkhd" => erase_dates(boxes, patches, part)?,
            b"tref" => {
                for reference in boxes.parts(part.body.clone())? {
                    let mut ids = boxes.data[reference.body.clone()].as_chunks::<4>().0.iter();
                    if ids.any(|id| removed.contains(&(u32::from_be_bytes(*id) as usize))) {
                        boxes.free(patches, &reference)?;
                    }
                }
            }
            _ => {}
        }
    }
    for part in &track.description {
        match &part.kind {
            b"hdlr" => erase_name(boxes, patches, part)?,
            b"mdhd" => erase_dates(boxes, patches, part)?,
            b"meta" | b"udta" | b"uuid" => boxes.free(patches, part)?,
            _ => {}
        }
    }
    let media = inner(boxes, &track.description, b"minf")?;
    let samples = inner(boxes, &media, b"stbl")?;
    let formats = find(&samples, b"stsd")?;
    for format in boxes.parts(formats.body.start + 8..formats.body.end)? {
        let name = format.start + COMPRESSOR.start..format.start + COMPRESSOR.end;
        if &track.handler == b"vide" && name.end <= format.body.end {
            patches.erase(boxes.place(name))?;
        }
    }
    Some(())
}

fn erase_samples(boxes: &Boxes<'_>, patches: &mut Patches, track: &Track) -> Option<()> {
    let media = inner(boxes, &track.description, b"minf")?;
    let samples = inner(boxes, &media, b"stbl")?;
    let number = |start: usize| big_endian(boxes.data, start, 4);
    let sizes = find(&samples, b"stsz")?.body.start;
    let (same_size, count) = (number(sizes + 4)?, number(sizes + 8)?);
    if count == 0 {
        return Some(());
    }
    let (chunks, width) = match find(&samples, b"stco") {
        Some(chunks) => (chunks, 4),
        None => (find(&samples, b"co64")?, 8),
    };
    let chunks = chunks.body.start;
    let groups = find(&samples, b"stsc")?.body.start;
    let group_count = number(groups + 4)?;
    let (mut group, mut per_chunk) = (0, 0);
    let mut sample = 0;
    for chunk in 0..number(chunks + 4)? {
        if group < group_count && number(groups + 8 + group * 12)? == chunk + 1 {
            per_chunk = number(groups + 12 + group * 12)?;
            group += 1;
        }
        let in_chunk = per_chunk.min(count - sample);
        let length = match same_size {
            0 => (sample..sample + in_chunk).try_fold(0, |sum, sample| {
                Some(sum + number(sizes + 12 + sample * 4)?)
            })?,
            size => size.checked_mul(in_chunk)?,
        };
        sample += in_chunk;
        let start = big_endian(boxes.data, chunks + 8 + chunk * width, width)? as u64;
        patches.erase(start..start.checked_add(length as u64)?)?;
    }
    (sample == count).then_some(())
}

pub fn clean(
    boxes: &Boxes<'_>,
    body: Range<usize>,
    patches: &mut Patches,
    found: &mut Found,
) -> Option<()> {
    let mut kept = Vec::new();
    let mut removed = HashSet::new();
    for part in boxes.parts(body)? {
        match &part.kind {
            b"cmov" | b"gps " => return None,
            b"iods" | b"mvex" | b"pssh" | b"wide" => {}
            b"mvhd" => erase_dates(boxes, patches, &part)?,
            b"trak" => {
                let track = read_track(boxes, &part)?;
                if TRACKS.contains(&&track.handler[..]) {
                    kept.push(track);
                    continue;
                }
                erase_samples(boxes, patches, &track)?;
                boxes.free(patches, &part)?;
                removed.insert(track.id);
            }
            _ => boxes.free(patches, &part)?,
        }
    }
    for track in &kept {
        clean_track(boxes, patches, track, &removed)?;
    }
    found.has_picture |= !kept.is_empty();
    found.has_removed |= !removed.is_empty();
    Some(())
}
