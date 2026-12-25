use std::fmt::Write;

use cargohold_contracts::{Error, Result};
use pbkdf2::pbkdf2_hmac_array;
use sha2::Sha256;

#[derive(Clone, PartialEq, Eq)]
pub struct PasswordHash {
    pub hash: String,
    pub salt: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn derive(password: &str, salt: &str, iterations: u32) -> String {
    hex(&pbkdf2_hmac_array::<Sha256, 32>(
        password.as_bytes(),
        salt.as_bytes(),
        iterations,
    ))
}

pub async fn hash_password(password: &str, iterations: u32) -> Result<PasswordHash> {
    let prefix = match iterations {
        100_000 => "pbkdf2-sha256-100k-v1:",
        600_000 => "pbkdf2-sha256-v1:",
        _ => {
            return Err(Error::configuration(
                "InvalidConfiguration",
                "auth.passwordHashIterations has to be 100000 or 600000.",
            ));
        }
    };
    let mut random = [0; 32];
    getrandom::fill(&mut random)?;
    let salt = hex(&random);
    let password = password.to_string();
    Ok(tokio::task::spawn_blocking(move || PasswordHash {
        hash: format!("{prefix}{}", derive(&password, &salt, iterations)),
        salt,
    })
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_payload() {
        assert_eq!(
            derive("test", "00ff", 1000),
            "0b63cfd974b0b0b8805b94ac80df9f6435f3db28d034148df1dc904dc1cb3d50"
        );
    }
}
