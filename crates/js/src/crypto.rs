use std::borrow::Cow;

use bytes::Bytes;
use hmac::{Hmac, KeyInit, Mac};
use md5::Md5;
use sha1::Sha1;
use sha2::{
    Digest, Sha256, Sha512,
    digest::{FixedOutput, Update},
};

use crate::{Js, text_of};

pub trait Content {
    fn content(&self) -> Cow<'_, [u8]>;
}

impl<T: Js + ?Sized> Content for T {
    fn content(&self) -> Cow<'_, [u8]> {
        self.to_text().into_bytes().into()
    }
}

impl Content for Bytes {
    fn content(&self) -> Cow<'_, [u8]> {
        self.as_ref().into()
    }
}

impl Content for &Bytes {
    fn content(&self) -> Cow<'_, [u8]> {
        self.as_ref().into()
    }
}

pub fn random_bytes(length: usize) -> Bytes {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes.into()
}

pub fn random_hex(length: usize) -> String {
    text_of(&random_bytes(length), "hex")
}

macro_rules! hash {
    ($($name:ident $hash:ident)+) => {
        $(pub fn $name(content: impl Content) -> Bytes {
            $hash::digest(content.content()).to_vec().into()
        })+
    };
}

hash!(md5 Md5 sha1 Sha1 sha256 Sha256 sha512 Sha512);

pub fn sha256_hex(content: impl Content) -> String {
    text_of(&sha256(content), "hex")
}

macro_rules! hmac {
    ($($name:ident $hash:ident)+) => {
        $(pub fn $name(key: impl Content, content: impl Content) -> Bytes {
            let mac = Hmac::<$hash>::new_from_slice(&key.content());
            let mac = mac.expect("a key of any length fits");
            let mac = mac.chain_update(content.content());
            mac.finalize().into_bytes().to_vec().into()
        })+
    };
}

hmac!(hmac_sha1 Sha1 hmac_sha256 Sha256 hmac_sha512 Sha512);

pub fn hmac_sha256_hex(key: impl Content, content: impl Content) -> String {
    text_of(&hmac_sha256(key, content), "hex")
}

trait Hashing: Send {
    fn add(&mut self, content: &[u8]);
    fn end(self: Box<Self>) -> Bytes;
}

impl<T: FixedOutput + Send + Update> Hashing for T {
    fn add(&mut self, content: &[u8]) {
        Update::update(self, content);
    }

    fn end(self: Box<Self>) -> Bytes {
        self.finalize_fixed().to_vec().into()
    }
}

pub struct Hash(Box<dyn Hashing>);

macro_rules! new_hash {
    ($($name:ident $keyed:ident $hash:ident)+) => {
        impl Hash {
            $(pub fn $name() -> Self {
                Self(Box::new($hash::default()))
            }

            pub fn $keyed(key: impl Content) -> Self {
                let mac = Hmac::<$hash>::new_from_slice(&key.content());
                Self(Box::new(mac.expect("a key of any length fits")))
            })+
        }
    };
}

new_hash!(md5 hmac_md5 Md5 sha1 hmac_sha1 Sha1 sha256 hmac_sha256 Sha256 sha512 hmac_sha512 Sha512);

impl Hash {
    pub fn add(&mut self, content: impl Content) {
        self.0.add(&content.content());
    }

    pub fn update(mut self, content: impl Content) -> Self {
        self.add(content);
        self
    }

    pub fn digest(self) -> Bytes {
        self.0.end()
    }
}

pub fn is_same_secret(one: impl Content, two: impl Content) -> bool {
    let (one, two) = (one.content(), two.content());
    let pairs = one.iter().zip(two.iter());
    let difference = pairs.fold(0, |all, (one, two)| all | (one ^ two));
    one.len() == two.len() && std::hint::black_box(difference) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytes_of;

    #[test]
    fn hashes_are_the_same_as_in_node() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256(bytes_of("616263", "hex")), sha256("abc"));
        assert_eq!(
            text_of(&md5("abc"), "hex"),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            text_of(&sha1("abc"), "hex"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            text_of(
                &hmac_sha1("key", "The quick brown fox jumps over the lazy dog"),
                "hex"
            ),
            "de7c9b85b8b78aa6bc8a7a36f70a90701c9db4d9"
        );
        assert_eq!(
            text_of(&sha512("abc"), "base64"),
            "3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw=="
        );
        assert_eq!(
            hmac_sha256_hex("key", "The quick brown fox jumps over the lazy dog"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        assert_eq!(hmac_sha512("key", "a").len(), 64);
        assert_eq!(
            Hash::sha256().update("a").update("bc").digest(),
            sha256("abc")
        );
        let mut hash = Hash::hmac_sha1("key");
        hash.add("The quick brown fox ");
        hash.add("jumps over the lazy dog");
        assert_eq!(
            hash.digest(),
            hmac_sha1("key", "The quick brown fox jumps over the lazy dog")
        );
        assert_eq!(random_hex(32).len(), 64);
        assert_ne!(random_hex(8), random_hex(8));
    }

    #[test]
    fn secrets_are_compared_as_a_whole() {
        assert!(is_same_secret("abc", bytes_of("abc", "utf8")));
        assert!(!is_same_secret("abc", "abd") && !is_same_secret("abc", "ab"));
    }
}
