use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold_contracts::{Req, Result, to_json};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Serialize, de::DeserializeOwned};
use sha2::Sha256;

pub fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    u64::try_from(now.unwrap_or_default().as_millis()).unwrap_or(u64::MAX)
}

pub fn uuid() -> Result<String> {
    let (high, low) = (getrandom::u64()?, getrandom::u64()?);
    let high = high & 0xffff_ffff_ffff_0fff | 0x4000;
    let low = low & 0x3fff_ffff_ffff_ffff | 0x8000_0000_0000_0000;
    Ok(format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        high >> 32,
        high >> 16 & 0xffff,
        high & 0xffff,
        low >> 48,
        low & 0xffff_ffff_ffff
    ))
}

fn mac(req: &Req, domain: &str, message: &str) -> Result<Hmac<Sha256>> {
    let key = format!("{domain}:{}", req.cms.config.secret.0);
    let mut mac = Hmac::new_from_slice(key.as_bytes())?;
    mac.update(message.as_bytes());
    Ok(mac)
}

pub fn sign(req: &Req, domain: &str, data: &impl Serialize) -> Result<String> {
    let encoded = URL_SAFE_NO_PAD.encode(to_json(data)?);
    let signature = mac(req, domain, &encoded)?.finalize().into_bytes();
    Ok(format!("{encoded}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

pub fn read_signed<T: DeserializeOwned>(req: &Req, domain: &str, text: &str) -> Option<T> {
    let (encoded, signature) = text.split_once('.')?;
    let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
    let mac = mac(req, domain, encoded).ok()?;
    mac.verify_slice(&signature).ok()?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(encoded).ok()?).ok()
}
