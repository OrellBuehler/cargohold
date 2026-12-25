use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

use crate::Js;

pub fn random_hex(length: usize) -> String {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    hex(&bytes)
}

pub fn sha256_hex(text: impl Js) -> String {
    hex(&Sha256::digest(text.to_text().as_bytes()))
}

pub fn hmac_sha256_hex(key: impl Js, text: impl Js) -> String {
    let mac = Hmac::<Sha256>::new_from_slice(key.to_text().as_bytes());
    let mac = mac.expect("a key of any length fits");
    let mac = mac.chain_update(text.to_text().as_bytes());
    hex(&mac.finalize().into_bytes())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_the_same_as_in_node() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hmac_sha256_hex("key", "The quick brown fox jumps over the lazy dog"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        assert_eq!(random_hex(32).len(), 64);
        assert_ne!(random_hex(8), random_hex(8));
    }
}
