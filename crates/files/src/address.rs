use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use cargohold_contracts::{AllowedUrl, Error, Origins, Req, Result, Toggle, Upload};
use http::{StatusCode, header::HOST};
use url::Url;

fn bad_request(message: &str) -> Error {
    Error::api(message, StatusCode::BAD_REQUEST)
}

fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

pub fn parse(url: &str, base: Option<&Url>) -> Result<Url> {
    let url = Url::options().base_url(base).parse(url);
    let url = url.map_err(|_| bad_request("Invalid external file URL."))?;
    if is_web(&url) {
        Ok(url)
    } else {
        Err(bad_request("External file URLs must use HTTP or HTTPS."))
    }
}

pub struct FileUrl {
    pub url: Url,
    pub own_origin: Option<String>,
}

pub fn resolve(req: &Req, url: &str) -> Result<FileUrl> {
    let has_scheme = url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || "+.-".contains(char))
    });
    if has_scheme {
        let url = parse(url, None)?;
        return Ok(FileUrl {
            url,
            own_origin: None,
        });
    }
    let config = &req.cms.config;
    if !config.server_url.is_empty() {
        let base = parse(&config.server_url, None)?;
        return Ok(FileUrl {
            url: parse(url, Some(&base))?,
            own_origin: Some(origin(&base)),
        });
    }
    let base = request_address(req).ok_or_else(|| {
        bad_request("Unable to determine an HTTP(S) base URL for the external file.")
    })?;
    let own = origin(&base);
    let is_trusted = match &config.cors.origins {
        Origins::All => false,
        Origins::List(origins) => origins.contains(&own) || config.csrf.contains(&own),
    };
    Ok(FileUrl {
        url: parse(url, Some(&base))?,
        own_origin: is_trusted.then_some(own),
    })
}

fn request_address(req: &Req) -> Option<Url> {
    let text = |name| req.headers.get(name).and_then(|value| value.to_str().ok());
    let scheme = req.uri.scheme_str().or_else(|| {
        let forwarded = text("x-forwarded-proto")?;
        forwarded.split(',').next().map(str::trim)
    });
    let host = text(HOST.as_str()).or_else(|| Some(req.uri.authority()?.as_str()))?;
    parse(&format!("{}://{host}", scheme.unwrap_or("http")), None).ok()
}

pub fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

pub fn check_policy(upload: &Upload, url: &str, requires_list: bool) -> Result<Url> {
    if matches!(upload.paste_url, Toggle::Disabled) {
        return Err(bad_request(
            "Uploading files from URLs is disabled for this collection.",
        ));
    }
    let allowed = allow_list(upload);
    if requires_list && allowed.is_none() {
        return Err(bad_request(
            "Server-side URL uploads require upload.pasteURL.allowList.",
        ));
    }
    let url = Url::parse(url).map_err(|_| bad_request("A valid URL string is required."))?;
    if !is_web(&url) {
        return Err(bad_request("File URLs must use http or https."));
    }
    match allowed {
        Some(allowed) if !is_allowed(&url, allowed) => {
            Err(bad_request("The provided file URL is not allowed."))
        }
        _ => Ok(url),
    }
}

pub fn allow_list(upload: &Upload) -> Option<&[AllowedUrl]> {
    let paste = upload.paste_url.get()?;
    Some(&paste.allow_list)
}

pub fn is_allowed(url: &Url, allowed: &[AllowedUrl]) -> bool {
    let matches = |wanted: &Option<String>, is_match: &dyn Fn(&str) -> bool| {
        let wanted = wanted.as_deref().filter(|wanted| !wanted.is_empty());
        wanted.is_none_or(is_match)
    };
    allowed.iter().any(|allowed| {
        (allowed.hostname.is_empty() || url.host_str() == Some(&allowed.hostname))
            && matches(&allowed.protocol, &|protocol| url.scheme() == protocol)
            && matches(&allowed.port, &|port| {
                url.port().is_some_and(|own| own.to_string() == port)
            })
            && matches(&allowed.search, &|search| {
                url.query()
                    .is_some_and(|query| search.strip_prefix('?') == Some(query))
            })
            && matches(&allowed.pathname, &|pattern| {
                matches_path(pattern, url.path())
            })
    })
}

fn matches_path(pattern: &str, path: &str) -> bool {
    if let Some(rest) = pattern.strip_prefix("**") {
        let mut ends = path.char_indices().map(|(at, _)| at).chain([path.len()]);
        return ends.any(|end| matches_path(rest, &path[end..]));
    }
    if let Some(rest) = pattern.strip_prefix('*') {
        let segment = path.find('/').unwrap_or(path.len());
        let ends = path[..segment].char_indices().map(|(at, _)| at);
        return ends
            .chain([segment])
            .any(|end| matches_path(rest, &path[end..]));
    }
    if pattern == "/" {
        return path.is_empty() || path == "/";
    }
    let mut rest = pattern.chars();
    match rest.next() {
        None => path.is_empty(),
        Some(first) => path
            .strip_prefix(first)
            .is_some_and(|path| matches_path(rest.as_str(), path)),
    }
}

pub fn is_public(address: IpAddr) -> bool {
    let is_in = |ranges: &[(IpAddr, u32)]| {
        ranges.iter().any(|(start, length)| match (address, start) {
            (IpAddr::V4(address), IpAddr::V4(start)) => {
                (address.to_bits() ^ start.to_bits()).leading_zeros() >= *length
            }
            (IpAddr::V6(address), IpAddr::V6(start)) => {
                (address.to_bits() ^ start.to_bits()).leading_zeros() >= *length
            }
            _ => false,
        })
    };
    !is_in(&SPECIAL)
}

const fn v4(a: u8, b: u8, c: u8, length: u32) -> (IpAddr, u32) {
    (IpAddr::V4(Ipv4Addr::new(a, b, c, 0)), length)
}

const fn v6(start: [u16; 6], length: u32) -> (IpAddr, u32) {
    let [a, b, c, d, e, f] = start;
    (IpAddr::V6(Ipv6Addr::new(a, b, c, d, e, f, 0, 0)), length)
}

const SPECIAL: [(IpAddr, u32); 36] = [
    v4(0, 0, 0, 8),
    v4(10, 0, 0, 8),
    v4(100, 64, 0, 10),
    v4(127, 0, 0, 8),
    v4(169, 254, 0, 16),
    v4(172, 16, 0, 12),
    v4(192, 0, 0, 24),
    v4(192, 0, 2, 24),
    v4(192, 31, 196, 24),
    v4(192, 52, 193, 24),
    v4(192, 88, 99, 24),
    v4(192, 168, 0, 16),
    v4(192, 175, 48, 24),
    v4(198, 18, 0, 15),
    v4(198, 51, 100, 24),
    v4(203, 0, 113, 24),
    v4(224, 0, 0, 4),
    v4(240, 0, 0, 4),
    v6([0, 0, 0, 0, 0, 0], 128),
    (IpAddr::V6(Ipv6Addr::LOCALHOST), 128),
    v6([0, 0, 0, 0, 0, 0xffff], 96),
    v6([0, 0, 0, 0, 0xffff, 0], 96),
    v6([0x64, 0xff9b, 0, 0, 0, 0], 96),
    v6([0x100, 0, 0, 0, 0, 0], 64),
    v6([0x2001, 0, 0, 0, 0, 0], 23),
    v6([0x2001, 0x2, 0, 0, 0, 0], 48),
    v6([0x2001, 0x4, 0x112, 0, 0, 0], 48),
    v6([0x2001, 0x10, 0, 0, 0, 0], 28),
    v6([0x2001, 0x20, 0, 0, 0, 0], 28),
    v6([0x2001, 0x30, 0, 0, 0, 0], 28),
    v6([0x2001, 0xdb8, 0, 0, 0, 0], 32),
    v6([0x2002, 0, 0, 0, 0, 0], 16),
    v6([0x2620, 0x4f, 0x8000, 0, 0, 0], 48),
    v6([0xfc00, 0, 0, 0, 0, 0], 7),
    v6([0xfe80, 0, 0, 0, 0, 0], 10),
    v6([0xff00, 0, 0, 0, 0, 0], 8),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_are_safe() {
        for (address, expected) in [
            ("127.0.0.1", false),
            ("10.0.0.1", false),
            ("192.168.1.1", false),
            ("172.16.0.1", false),
            ("172.31.255.255", false),
            ("169.254.1.1", false),
            ("224.0.0.1", false),
            ("0.0.0.0", false),
            ("255.255.255.255", false),
            ("100.127.0.1", false),
            ("::", false),
            ("::1", false),
            ("::ffff:8.8.8.8", false),
            ("fd00::1", false),
            ("fe80::1", false),
            ("2001:db8::1", false),
            ("8.8.8.8", true),
            ("172.32.0.1", true),
            ("100.128.0.1", true),
            ("2606:4700::1111", true),
        ] {
            assert_eq!(is_public(address.parse().unwrap()), expected, "{address}");
        }
    }

    #[test]
    fn addresses_are_allowed_like_in_payload() {
        let allowed = |hostname: &str, pathname: &str| {
            [AllowedUrl {
                hostname: hostname.into(),
                pathname: Some(pathname.into()),
                ..AllowedUrl::default()
            }]
        };
        for (url, hostname, pathname, expected) in [
            ("https://a.example/images/1.png", "a.example", "", true),
            ("https://a.example/images/1.png", "b.example", "", false),
            (
                "https://a.example/images/1.png",
                "a.example",
                "/images/*",
                true,
            ),
            (
                "https://a.example/images/x/1.png",
                "a.example",
                "/images/*",
                false,
            ),
            (
                "https://a.example/images/x/1.png",
                "a.example",
                "/images/**",
                true,
            ),
            (
                "https://a.example/images/1xpng",
                "a.example",
                "/images/1.png",
                false,
            ),
            ("https://a.example/images", "a.example", "/images/", true),
            ("https://a.example/images/", "a.example", "/images/", true),
            ("https://a.example/images/", "a.example", "/images", false),
            ("https://a.example/a/x/b", "a.example", "/*/x/b", true),
        ] {
            let url = Url::parse(url).unwrap();
            assert_eq!(
                is_allowed(&url, &allowed(hostname, pathname)),
                expected,
                "{url} {pathname}"
            );
        }
    }
}
