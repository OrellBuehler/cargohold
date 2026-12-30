use std::{fs, io, ops::Range, path::Path};

use io::{Read, Seek, SeekFrom, Write};

const LIMIT: usize = 1_000_000;

struct Patch {
    bytes: Vec<u8>,
    place: Range<u64>,
}

pub struct Patches {
    left: u64,
    list: Vec<Patch>,
    size: u64,
}

impl Patches {
    pub fn new(size: u64) -> Self {
        Self {
            left: size,
            list: Vec::new(),
            size,
        }
    }

    pub fn erase(&mut self, place: Range<u64>) -> Option<()> {
        self.replace(place, Vec::new())
    }

    pub fn replace(&mut self, place: Range<u64>, bytes: Vec<u8>) -> Option<()> {
        let length = place.end.checked_sub(place.start)?;
        if place.end > self.size || bytes.len() as u64 > length || self.list.len() == LIMIT {
            return None;
        }
        self.left = self.left.checked_sub(length)?;
        self.list.push(Patch { bytes, place });
        Some(())
    }

    pub fn apply(&self, data: &mut [u8]) {
        for Patch { bytes, place } in &self.list {
            let place = &mut data[place.start as usize..place.end as usize];
            let (start, rest) = place.split_at_mut(bytes.len());
            start.copy_from_slice(bytes);
            rest.fill(0);
        }
    }

    pub fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut file = fs::File::create_new(to)?;
        io::copy(&mut fs::File::open(from)?, &mut file)?;
        for Patch { bytes, place } in &self.list {
            file.seek(SeekFrom::Start(place.start))?;
            file.write_all(bytes)?;
            let rest = place.end - place.start - bytes.len() as u64;
            io::copy(&mut io::repeat(0).take(rest), &mut file)?;
        }
        file.flush()
    }
}
