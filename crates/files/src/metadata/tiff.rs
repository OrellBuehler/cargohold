use super::{big_endian, little_endian};

const DIRECTORIES: &[usize] = &[330, 34_665, 34_853, 40_965];
const DIRECTORY_LIMIT: usize = 1000;
const SUBDIRECTORY_LIMIT: usize = 100;
const KEPT: &[usize] = &[
    254, 255, 256, 257, 258, 259, 262, 263, 266, 273, 274, 277, 278, 279, 280, 281, 282, 283, 284,
    290, 291, 292, 293, 296, 297, 301, 317, 318, 319, 320, 321, 322, 323, 324, 325, 332, 334, 336,
    338, 339, 340, 341, 342, 347, 512, 513, 514, 515, 517, 518, 519, 520, 521, 529, 530, 531, 532,
    34_675,
];

struct Tiff {
    data: Vec<u8>,
    is_big_endian: bool,
    unerased: usize,
}

struct Entry {
    position: usize,
    tag: usize,
}

impl Tiff {
    fn number(&self, start: usize, length: usize) -> Option<usize> {
        match self.is_big_endian {
            true => big_endian(&self.data, start, length),
            false => little_endian(&self.data, start, length),
        }
    }

    fn entries(&self, directory: usize) -> Option<Vec<Entry>> {
        let count = self.number(directory, 2)?;
        self.data.get(directory..directory + 6 + count * 12)?;
        let entries = (0..count).map(|index| {
            let position = directory + 2 + index * 12;
            let tag = self.number(position, 2)?;
            Some(Entry { position, tag })
        });
        entries.collect()
    }

    fn erase(&mut self, start: usize, length: usize) -> Option<()> {
        let end = start.saturating_add(length).min(self.data.len());
        if let Some(bytes) = self.data.get_mut(start..end) {
            self.unerased = self.unerased.checked_sub(bytes.len())?;
            bytes.fill(0);
        }
        Some(())
    }

    fn erase_value(&mut self, entry: &Entry, depth: usize) -> Option<()> {
        let unit = match self.number(entry.position + 2, 2)? {
            3 | 8 => 2,
            4 | 9 | 11 | 13 => 4,
            5 | 10 | 12 => 8,
            _ => 1,
        };
        let count = self.number(entry.position + 4, 4)?;
        let length = count * unit;
        let start = match length {
            0..=4 => entry.position + 8,
            _ => self.number(entry.position + 8, 4)?,
        };
        if DIRECTORIES.contains(&entry.tag) && depth > 0 {
            for index in 0..count.min(SUBDIRECTORY_LIMIT) {
                let directory = self.number(start + index * 4, 4);
                if let Some(directory) = directory.filter(|directory| *directory >= 8) {
                    self.erase_directory(directory, depth - 1)?;
                }
            }
        }
        self.erase(start, length)
    }

    fn erase_directory(&mut self, directory: usize, depth: usize) -> Option<()> {
        let entries = self.entries(directory).unwrap_or_default();
        for entry in &entries {
            self.erase_value(entry, depth)?;
        }
        self.erase(directory, 2 + entries.len() * 12)
    }

    fn clean_directory(&mut self, directory: usize) -> Option<usize> {
        let entries = self.entries(directory)?;
        let end = directory + 2 + entries.len() * 12;
        let next = self.number(end, 4)?;
        let (kept, removed): (Vec<_>, Vec<_>) = entries
            .into_iter()
            .partition(|entry| KEPT.contains(&entry.tag));
        let count = u16::try_from(kept.len()).ok()?;
        let mut output = match self.is_big_endian {
            true => count.to_be_bytes().to_vec(),
            false => count.to_le_bytes().to_vec(),
        };
        for entry in &kept {
            output.extend_from_slice(&self.data[entry.position..entry.position + 12]);
        }
        output.extend_from_slice(&self.data[end..end + 4]);
        output.resize(end + 4 - directory, 0);
        for entry in &removed {
            self.erase_value(entry, 2)?;
        }
        self.data[directory..end + 4].copy_from_slice(&output);
        Some(next)
    }
}

pub fn clean(data: &[u8]) -> Option<Vec<u8>> {
    let mut tiff = Tiff {
        data: data.to_vec(),
        is_big_endian: data.first() == Some(&b'M'),
        unerased: data.len() * 2,
    };
    if tiff.number(2, 2)? != 42 {
        return None;
    }
    let mut directory = tiff.number(4, 4)?;
    for _ in 0..DIRECTORY_LIMIT {
        directory = tiff.clean_directory(directory)?;
        if directory == 0 {
            return Some(tiff.data);
        }
    }
    None
}
