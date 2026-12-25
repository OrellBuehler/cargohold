use aes::Aes256;
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::Aead,
    aes::cipher::{KeyIvInit, StreamCipher},
};
use cargohold_contracts::{Cms, Error, Result, Settings};
use ctr::Ctr128BE;
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::encoding::{hex, unhex};

const TAG_LENGTH: usize = 16;

pub struct Keyring {
    keys: Vec<Key>,
}

struct Key {
    id: String,
    old: String,
    current: [u8; 32],
}

impl Key {
    fn new(secret: &str) -> Result<Self> {
        let mut current = [0; 32];
        Hkdf::<Sha256>::new(None, secret.as_bytes())
            .expand(b"payload-secret-v1", &mut current)
            .map_err(|error| Error::internal(error.to_string()))?;
        let mut id = hex(&Sha256::digest(current));
        id.truncate(16);
        let mut old = hex(&Sha256::digest(secret));
        old.truncate(32);
        Ok(Self { id, old, current })
    }

    fn mac(&self, message: &[u8]) -> Result<Hmac<Sha256>> {
        let mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(self.old.as_bytes())?;
        Ok(mac.chain_update(message))
    }
}

fn unreadable(message: impl Into<String>) -> Error {
    Error::internal(format!("decrypt: {}", message.into()))
}

impl Keyring {
    pub fn new<'a>(secrets: impl IntoIterator<Item = &'a str>) -> Result<Self> {
        let keys = secrets
            .into_iter()
            .map(Key::new)
            .collect::<Result<Vec<_>>>()?;
        if keys.is_empty() {
            return Err(Error::internal("A keyring needs at least one secret."));
        }
        Ok(Self { keys })
    }

    pub fn of(config: &Settings) -> Result<Self> {
        let previous = config.previous_secrets.iter().map(|secret| &**secret);
        Self::new(std::iter::once(&*config.secret).chain(previous))
    }

    fn active(&self) -> &Key {
        &self.keys[0]
    }

    pub fn encrypt(&self, text: &str) -> Result<String> {
        let key = self.active();
        let mut nonce = [0; 12];
        getrandom::fill(&mut nonce)?;
        let mut encrypted = Aes256Gcm::new(&key.current.into())
            .encrypt(&nonce.into(), text.as_bytes())
            .map_err(|error| Error::internal(error.to_string()))?;
        let tag = encrypted.split_off(encrypted.len() - TAG_LENGTH);
        Ok(format!(
            "v1:{}:{}:{}:{}",
            key.id,
            hex(&nonce),
            hex(&tag),
            hex(&encrypted)
        ))
    }

    pub fn decrypt(&self, encrypted: &str) -> Result<String> {
        let Some(envelope) = encrypted.strip_prefix("v1:") else {
            return self.decrypt_old(encrypted);
        };
        let parts: Vec<_> = envelope.split(':').collect();
        let [id, nonce, tag, text] = parts[..] else {
            return Err(unreadable(
                "malformed v1 envelope, expected \"v1:keyId:iv:authTag:ciphertext\".",
            ));
        };
        let key = self.keys.iter().find(|key| key.id == id).ok_or_else(|| {
            unreadable(format!(
                "no secret in the keyring matches key id \"{id}\". Add the secret that encrypted this value to config.previousSecrets."
            ))
        })?;
        let invalid = || unreadable("the value was changed after it was encrypted.");
        let nonce: [u8; 12] = unhex(nonce)
            .and_then(|nonce| nonce.try_into().ok())
            .ok_or_else(invalid)?;
        let tag = unhex(tag).filter(|tag| tag.len() == TAG_LENGTH);
        let mut message = unhex(text).ok_or_else(invalid)?;
        message.extend(tag.ok_or_else(invalid)?);
        let text = Aes256Gcm::new(&key.current.into())
            .decrypt(&nonce.into(), message.as_slice())
            .map_err(|_| invalid())?;
        Ok(String::from_utf8_lossy(&text).into_owned())
    }

    fn decrypt_old(&self, encrypted: &str) -> Result<String> {
        let (nonce, text) = encrypted
            .split_at_checked(32)
            .ok_or_else(|| unreadable("the value is too short."))?;
        let invalid = || unreadable("the value is not hexadecimal.");
        let nonce: [u8; 16] = unhex(nonce)
            .and_then(|nonce| nonce.try_into().ok())
            .ok_or_else(invalid)?;
        let mut text = unhex(text).ok_or_else(invalid)?;
        let key: [u8; 32] = self.active().old.as_bytes().try_into()?;
        Ctr128BE::<Aes256>::new(&key.into(), &nonce.into()).apply_keystream(&mut text);
        Ok(String::from_utf8_lossy(&text).into_owned())
    }

    pub fn reencrypt(&self, encrypted: &str, old_secret: &str) -> Result<String> {
        self.encrypt(&Self::new([old_secret])?.decrypt(encrypted)?)
    }

    pub fn api_key_index(&self, api_key: &str) -> Result<String> {
        Ok(hex(&self.sign(api_key.as_bytes())?))
    }

    pub(crate) fn api_key_indexes(&self, api_key: &str) -> Result<Vec<String>> {
        let index = |key: &Key| Ok(hex(&key.mac(api_key.as_bytes())?.finalize().into_bytes()));
        self.keys.iter().map(index).collect()
    }

    pub(crate) fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        Ok(self.active().mac(message)?.finalize().into_bytes().to_vec())
    }

    pub(crate) fn is_signed(&self, message: &[u8], signature: &[u8]) -> Result<bool> {
        for key in &self.keys {
            if key.mac(message)?.verify_slice(signature).is_ok() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub trait Encryption {
    fn encrypt(&self, text: &str) -> Result<String>;
    fn decrypt(&self, encrypted: &str) -> Result<String>;
}

impl Encryption for Cms {
    fn encrypt(&self, text: &str) -> Result<String> {
        Keyring::of(&self.config)?.encrypt(text)
    }

    fn decrypt(&self, encrypted: &str) -> Result<String> {
        Keyring::of(&self.config)?.decrypt(encrypted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "TEST_SECRET";
    const CURRENT: &str = "v1:442173ad01b88a93:070707070707070707070707:cc615e3a7a205b4735753c4c299b0f64:dcf6fba1767a9e";
    const OLD: &str = "ffffffffffffffffffffffffffffffff6ff94d54bf2dc8bffa5bdb36ca6dd10b4ba8cb686d76426a1224285f3b";

    #[test]
    fn values_encrypted_by_payload_are_read() {
        let keyring = Keyring::new([SECRET]).unwrap();
        assert_eq!(keyring.decrypt(CURRENT).unwrap(), "grüezi");
        assert_eq!(
            keyring.decrypt(OLD).unwrap(),
            "a legacy api key that is long"
        );
        assert_eq!(
            keyring.api_key_index("some-key").unwrap(),
            "0ce695bdba6a337c57b1ded67214080ec893a7ae91f6b7164755e608efa4da3c"
        );
    }

    #[test]
    fn secrets_can_be_changed() {
        let old = Keyring::new([SECRET]).unwrap();
        let new = Keyring::new(["new", SECRET]).unwrap();
        let encrypted = old.encrypt("text").unwrap();
        assert_eq!(new.decrypt(&encrypted).unwrap(), "text");
        assert_eq!(
            new.api_key_indexes("k").unwrap()[1],
            old.api_key_index("k").unwrap()
        );

        let encrypted = new.reencrypt(OLD, SECRET).unwrap();
        assert!(old.decrypt(&encrypted).is_err());
        assert_eq!(new.decrypt(&encrypted).unwrap(), old.decrypt(OLD).unwrap());
    }

    #[test]
    fn changed_values_are_rejected() {
        let keyring = Keyring::new([SECRET]).unwrap();
        for changed in [
            CURRENT.replace("dcf6", "dcf7"),
            CURRENT.replace("cc61", "cc62"),
            CURRENT.replace("cc615e", "615e"),
            CURRENT.replace("4421", "4422"),
            CURRENT.replace(":dcf6", ""),
            "ffff".into(),
        ] {
            assert!(keyring.decrypt(&changed).is_err(), "{changed}");
        }
    }
}
