pub(crate) const MASKED: &str = "••••";
const SAFE_LENGTH: usize = 24;

pub(crate) fn last_four(api_key: &str) -> String {
    let units: Vec<u16> = api_key.encode_utf16().collect();
    if units.len() < SAFE_LENGTH {
        return MASKED.into();
    }
    String::from_utf16_lossy(&units[units.len() - 4..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_keys_are_masked() {
        assert_eq!(last_four("short"), MASKED);
        assert_eq!(last_four("0123456789abcdef01234567"), "4567");
    }
}
