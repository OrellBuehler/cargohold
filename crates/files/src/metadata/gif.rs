const KEPT: &[&[u8]] = &[b"\x0bANIMEXTS1.0", b"\x0bICCRGBG1012", b"\x0bNETSCAPE2.0"];

fn colors(flags: u8) -> usize {
    match flags & 0x80 {
        0 => 0,
        _ => 6 << (flags & 7),
    }
}

pub fn clean(data: &[u8]) -> Option<Vec<u8>> {
    let mut position = 13 + colors(*data.get(10)?);
    let mut output = data.get(..position)?.to_vec();
    let mut has_picture = false;
    loop {
        let start = position;
        let is_kept = match data.get(position) {
            None | Some(0x3b) => break,
            Some(0) => {
                position += 1;
                continue;
            }
            Some(0x2c) => {
                position += 11 + colors(*data.get(position + 9)?);
                has_picture = true;
                true
            }
            Some(0x21) => {
                position += 2;
                let body = data.get(position..)?;
                match data[position - 1] {
                    0x01 | 0xf9 => true,
                    0xff => KEPT.iter().any(|name| body.starts_with(name)),
                    _ => false,
                }
            }
            Some(_) => return None,
        };
        while let Some(length) = data.get(position) {
            position += 1 + usize::from(*length);
            if *length == 0 {
                break;
            }
        }
        if is_kept {
            output.extend_from_slice(&data[start..position.min(data.len())]);
        }
    }
    output.push(0x3b);
    has_picture.then_some(output)
}
