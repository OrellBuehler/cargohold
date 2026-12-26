use cargohold_contracts::{Error, ReservedObject, Result};

use crate::canonical::hex;

const DIGITS: usize = 5;
const FOLDER: &str = "payload-upload-sessions/";
const LAST_NUMBER: u64 = 99_999;

pub fn staging_path(object: &ReservedObject) -> String {
    format!("{FOLDER}{}", object.storage_file_path)
}

pub fn parts_folder(object: &ReservedObject) -> String {
    format!("{}/", staging_path(object))
}

pub fn part_path(object: &ReservedObject, number: u64) -> Result<String> {
    if !(1..=LAST_NUMBER).contains(&number) {
        let message = format!("Segment {number} cannot be staged.");
        return Err(Error::internal(message));
    }
    Ok(format!("{}{number:0DIGITS$}", parts_folder(object)))
}

pub fn attempt() -> Result<String> {
    let mut bytes = [0; 6];
    getrandom::fill(&mut bytes)?;
    Ok(hex(&bytes))
}

pub fn number_in(name: &str, digits: usize) -> Option<u64> {
    let is_number = name.len() == digits && name.bytes().all(|byte| byte.is_ascii_digit());
    name.parse().ok().filter(|_| is_number)
}

pub fn part_number(object: &ReservedObject, path: &str) -> Option<u64> {
    let name = path.strip_prefix(&parts_folder(object))?;
    number_in(name, DIGITS).filter(|number| *number > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_named_by_number() {
        let object = ReservedObject {
            storage_file_path: "media/key/a.mp4".into(),
            ..ReservedObject::default()
        };
        let folder = "payload-upload-sessions/media/key/a.mp4/";
        assert_eq!(part_path(&object, 7).unwrap(), format!("{folder}00007"));
        assert!(part_path(&object, 0).is_err() && part_path(&object, 100_000).is_err());
        let number = |name: &str| part_number(&object, &format!("{folder}{name}"));
        assert_eq!(number("00007"), Some(7));
        for other in ["00000", "7", "+0007", "composed-a-1-1", "00007/a"] {
            assert_eq!(number(other), None);
        }
        assert_eq!(part_number(&object, "media/key/a.mp4/00007"), None);
    }
}
