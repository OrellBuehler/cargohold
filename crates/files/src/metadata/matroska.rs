use std::io;

use super::{big_endian, patches::Patches};
use crate::content::Content;

const CHECKSUM: usize = 0xbf;
const CLUSTER: usize = 0x1f43_b675;
const DATE: usize = 0x4461;
const INFO: usize = 0x1549_a966;
const KEPT: &[usize] = &[
    0xa0,
    0xa3,
    0xa7,
    0xab,
    0xaf,
    0xe7,
    0x5854,
    0x114d_9b74,
    0x1a45_dfa3,
    0x1c53_bb6b,
    CLUSTER,
];
const NAMES: &[usize] = &[
    0x3c_83ab, 0x3e_83bb, 0x4d80, 0x536e, 0x5741, 0x7384, 0x7ba9, DATE,
];
const SEGMENT: usize = 0x1853_8067;
const TRACK: usize = 0xae;
const TRACKS: usize = 0x1654_ae6b;
const TRACK_TYPE: usize = 0x83;
const VOID: usize = 0xec;

struct Element {
    body: u64,
    id: usize,
    length: Option<u64>,
}

fn element(content: &Content, position: u64) -> io::Result<Option<Element>> {
    let start = content.read(position, 12)?;
    let read = || {
        let id_length = start.first()?.leading_zeros() as usize + 1;
        let id = big_endian(&start, 0, id_length).filter(|_| id_length <= 4)?;
        let width = start.get(id_length)?.leading_zeros() as usize + 1;
        let length = big_endian(&start, id_length, width).filter(|_| width <= 8)?;
        let highest = 1 << (7 * width);
        let length = length as u64 ^ highest;
        Some(Element {
            body: position + (id_length + width) as u64,
            id,
            length: (length != highest - 1).then_some(length),
        })
    };
    Ok(read())
}

fn void(patches: &mut Patches, start: u64, end: u64) -> Option<()> {
    let width = (end - start - 1).min(8);
    let length = (end - start - 1 - width) | 1 << (7 * width);
    let mut bytes = vec![VOID as u8];
    bytes.extend(&length.to_be_bytes()[8 - width as usize..]);
    patches.replace(start..end, bytes)
}

fn clean_names(
    content: &Content,
    patches: &mut Patches,
    mut position: u64,
    end: u64,
) -> io::Result<Option<()>> {
    while position < end {
        let Some(Element { body, id, length }) = element(content, position)? else {
            return Ok(None);
        };
        let Some(next) = length
            .map(|length| body + length)
            .filter(|next| *next <= end)
        else {
            return Ok(None);
        };
        if id == TRACK {
            position = body;
            continue;
        }
        let done = match id {
            CHECKSUM => void(patches, position, next),
            TRACK_TYPE => matches!(content.read(body, 1)?[..], [1 | 2]).then_some(()),
            id if NAMES.contains(&id) => patches.erase(body..next),
            _ => Some(()),
        };
        if done.is_none() {
            return Ok(None);
        }
        position = next;
    }
    Ok(Some(()))
}

pub fn clean(content: &Content) -> io::Result<Option<Patches>> {
    let size = content.size();
    let mut patches = Patches::new(size);
    let mut has_tracks = false;
    let mut position = 0;
    while position < size {
        let Some(Element { body, id, length }) = element(content, position)? else {
            return Ok(None);
        };
        has_tracks |= id == TRACKS;
        if id == SEGMENT || id == CLUSTER && length.is_none() {
            position = body;
            continue;
        }
        let Some(length) = length else {
            return Ok(None);
        };
        let next = body.saturating_add(length);
        let end = next.min(size);
        let done = match id {
            INFO | TRACKS => clean_names(content, &mut patches, body, end)?,
            id if KEPT.contains(&id) => Some(()),
            _ => void(&mut patches, position, end),
        };
        if done.is_none() {
            return Ok(None);
        }
        position = next;
    }
    Ok(has_tracks.then_some(patches))
}
