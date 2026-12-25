use std::{env, time::Duration};

use cargohold_contracts::{Error, Result};
use tokio_postgres::{
    Config,
    config::{SslMode, SslNegotiation},
};

use crate::tls::{Check, Settings, Tls};

const KNOWN: [&str; 17] = [
    "application_name",
    "channel_binding",
    "connect_timeout",
    "dbname",
    "host",
    "hostaddr",
    "keepalives",
    "keepalives_idle",
    "keepalives_interval",
    "keepalives_retries",
    "load_balance_hosts",
    "options",
    "password",
    "port",
    "sslnegotiation",
    "target_session_attrs",
    "user",
];

fn decode(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let digits = tail.get(..2).and_then(|digits| str::from_utf8(digits).ok());
        let byte = digits.and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match byte.filter(|_| *first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn check(mode: &str, has_root: bool, is_libpq: bool) -> Result<Option<Check>> {
    Ok(match mode {
        "disable" => None,
        "no-verify" => Some(Check::Nothing),
        "prefer" if is_libpq => Some(Check::Nothing),
        "require" if is_libpq && !has_root => Some(Check::Nothing),
        "verify-ca" if is_libpq && !has_root => {
            return Err(Error::internal(
                "sslmode=verify-ca needs the certificate of the authority in sslrootcert.",
            ));
        }
        "require" | "verify-ca" if is_libpq => Some(Check::Authority),
        "prefer" | "require" | "verify-ca" | "verify-full" => Some(Check::AuthorityAndName),
        mode => return Err(Error::internal(format!("Unknown sslmode {mode}."))),
    })
}

pub(crate) fn parse(url: &str) -> Result<(Config, Tls)> {
    let (server, query) = url.split_once('?').unwrap_or((url, ""));
    let mut known = Vec::new();
    let mut settings = Settings::default();
    let mut mode = None;
    let mut is_encrypted = None;
    let mut is_libpq = false;
    for option in query.split('&').filter(|option| !option.is_empty()) {
        let (name, value) = option.split_once('=').unwrap_or((option, ""));
        let decoded = decode(value);
        match name {
            "ssl" => is_encrypted = Some(["1", "true"].contains(&value)),
            "sslmode" => mode = Some(decoded),
            "sslrootcert" => settings.root_certificate = Some(decoded),
            "sslcert" => settings.certificate = Some(decoded),
            "sslkey" => settings.key = Some(decoded),
            "uselibpqcompat" => is_libpq = value == "true",
            name if KNOWN.contains(&name) => known.push(option),
            _ => {}
        }
    }
    let mut config: Config = format!("{server}?{}", known.join("&")).parse()?;
    if config.get_user().is_none() {
        let user = env::var("PGUSER")
            .or_else(|_| env::var("USER"))
            .map_err(|_| Error::internal("The database URL has no user."))?;
        config.user(user);
    }
    if config.get_connect_timeout().is_none() {
        config.connect_timeout(Duration::from_secs(10));
    }
    let has_file = settings.root_certificate.is_some()
        || settings.certificate.is_some()
        || settings.key.is_some();
    let is_direct = config.get_ssl_negotiation() == SslNegotiation::Direct;
    if mode.is_none() && !has_file && is_encrypted.is_none() && !is_direct {
        mode = env::var("PGSSLMODE").ok().filter(|mode| !mode.is_empty());
    }
    let check = match mode {
        Some(mode) => check(&mode, settings.root_certificate.is_some(), is_libpq)?,
        None => (has_file || is_encrypted.unwrap_or(is_direct)).then_some(Check::default()),
    };
    config.ssl_mode(if check.is_some() {
        SslMode::Require
    } else {
        SslMode::Disable
    });
    let settings = check.map(|check| Settings { check, ..settings });
    Ok((config, Tls::new(settings)?))
}
