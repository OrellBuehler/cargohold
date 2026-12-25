use cargohold_contracts::{Error, Req, Result, SanitizedCollection, document};
use hmac::{Hmac, KeyInit, Mac, digest::CtOutput};
use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;

use crate::{
    encoding::{hex, random_hex, unhex},
    user::invalid,
};

const FORMATS: [(u32, &str); 2] = [
    (100_000, "pbkdf2-sha256-100k-v1:"),
    (600_000, "pbkdf2-sha256-v1:"),
];
const OLD_ITERATIONS: u32 = 25_000;
const OLD_LENGTH: usize = 512;
const MIN_LENGTH: usize = 3;

#[derive(Clone, PartialEq, Eq)]
pub struct PasswordHash {
    pub hash: String,
    pub salt: String,
}

fn derive(password: &str, salt: &str, iterations: u32, length: usize) -> Vec<u8> {
    let mut derived = vec![0; length];
    pbkdf2_hmac::<Sha256>(
        password.as_bytes(),
        salt.as_bytes(),
        iterations,
        &mut derived,
    );
    derived
}

fn sealed(salt: &str, bytes: &[u8]) -> Result<CtOutput<Hmac<Sha256>>> {
    let mac = <Hmac<Sha256> as KeyInit>::new_from_slice(salt.as_bytes())?;
    Ok(mac.chain_update(bytes).finalize())
}

fn prefix(iterations: u32) -> Result<&'static str> {
    FORMATS
        .iter()
        .find(|(known, _)| *known == iterations)
        .map(|(_, prefix)| *prefix)
        .ok_or_else(|| {
            Error::configuration(
                "InvalidConfiguration",
                "auth.passwordHashIterations has to be 100000 or 600000.",
            )
        })
}

pub async fn hash_password(password: &str, iterations: u32) -> Result<PasswordHash> {
    let prefix = prefix(iterations)?;
    let salt = random_hex::<32>()?;
    let password = password.to_string();
    Ok(tokio::task::spawn_blocking(move || PasswordHash {
        hash: format!("{prefix}{}", hex(&derive(&password, &salt, iterations, 32))),
        salt,
    })
    .await?)
}

impl PasswordHash {
    pub async fn verify(&self, password: &str) -> Result<bool> {
        let (iterations, length, stored) = FORMATS
            .iter()
            .find_map(|(iterations, prefix)| {
                Some((*iterations, 32, self.hash.strip_prefix(prefix)?))
            })
            .unwrap_or((OLD_ITERATIONS, OLD_LENGTH, &self.hash));
        let Some(stored) = unhex(stored).filter(|stored| stored.len() == length) else {
            return Ok(false);
        };
        let (password, salt) = (password.to_string(), self.salt.clone());
        tokio::task::spawn_blocking(move || {
            let derived = derive(&password, &salt, iterations, length);
            Ok(sealed(&salt, &derived)? == sealed(&salt, &stored)?)
        })
        .await?
    }

    pub fn is_current(&self, iterations: u32) -> bool {
        prefix(iterations).is_ok_and(|prefix| self.hash.starts_with(prefix))
    }
}

pub(crate) async fn new_password(
    req: &Req,
    collection: &SanitizedCollection,
    password: &str,
) -> Result<PasswordHash> {
    let length = password.encode_utf16().count();
    let max = req.cms.config.default_max_text_length;
    let message = if password.is_empty() {
        Some(req.t("validation:required"))
    } else if i64::try_from(length).unwrap_or(i64::MAX) > max {
        Some(req.t_with("validation:shorterThanMax", &document! { "maxLength": max }))
    } else if length < MIN_LENGTH {
        let vars = document! { "minLength": MIN_LENGTH };
        Some(req.t_with("validation:longerThanMin", &vars))
    } else {
        None
    };
    if let Some(message) = message {
        return Err(invalid(req, collection, [("password", message)]));
    }
    hash_password(password, req.cms.config.auth.password_hash_iterations).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_payload() {
        assert_eq!(
            hex(&derive("test", "00ff", 1000, 32)),
            "0b63cfd974b0b0b8805b94ac80df9f6435f3db28d034148df1dc904dc1cb3d50"
        );
    }

    #[test]
    fn stored_passwords_are_checked() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let current = hash_password("test", 100_000).await.unwrap();
            let old = PasswordHash {
                hash: hex(&derive("test", "00ff", OLD_ITERATIONS, OLD_LENGTH)),
                salt: "00ff".into(),
            };
            for hash in [&current, &old] {
                assert!(hash.verify("test").await.unwrap());
                assert!(!hash.verify("Test").await.unwrap());
            }
            assert!(current.is_current(100_000) && !current.is_current(600_000));
            assert!(!old.is_current(600_000));
        });
    }
}
