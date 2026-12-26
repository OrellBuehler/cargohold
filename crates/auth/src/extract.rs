use cargohold_contracts::{JwtSource, Req, Settings};
use http::{HeaderMap, Method, Uri, header::AUTHORIZATION};

use crate::cookies::read_cookie;

pub(crate) fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

pub fn extract_token(req: &Req) -> Option<String> {
    find_token(&req.cms.config, &req.headers, &req.method)
}

pub(crate) fn find_token(
    config: &Settings,
    headers: &HeaderMap,
    method: &Method,
) -> Option<String> {
    config
        .auth
        .jwt_order
        .iter()
        .find_map(|source| match source {
            JwtSource::Bearer => bearer_token(headers).map(Into::into),
            JwtSource::Cookie => cookie(config, headers, method),
            JwtSource::Jwt => header(headers, AUTHORIZATION.as_str())?
                .strip_prefix("JWT ")
                .map(Into::into),
        })
        .filter(|token| !token.is_empty())
}

pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = header(headers, AUTHORIZATION.as_str())?;
    let (scheme, token) = value.split_at_checked(7)?;
    let token = token.trim_start_matches(' ');
    let is_token = !token.is_empty() && !token.contains(char::is_whitespace);
    (scheme.eq_ignore_ascii_case("bearer ") && is_token).then_some(token)
}

fn cookie(config: &Settings, headers: &HeaderMap, method: &Method) -> Option<String> {
    let token = read_cookie(headers, &format!("{}-token", config.cookie_prefix))?;
    is_trusted(config, headers, method).then_some(token)
}

fn is_trusted(config: &Settings, headers: &HeaderMap, method: &Method) -> bool {
    let is_known = |origin: &str| config.csrf.iter().any(|known| known == origin);
    if config.csrf.is_empty() {
        return true;
    }
    if let Some(origin) = header(headers, "origin").filter(|origin| !origin.is_empty()) {
        return is_known(origin);
    }
    let site = header(headers, "sec-fetch-site").filter(|site| !site.is_empty());
    if matches!(site, Some("same-origin" | "same-site" | "none")) {
        return true;
    }
    let is_safe_navigation = site == Some("cross-site")
        && header(headers, "sec-fetch-mode") == Some("navigate")
        && (method == Method::GET || method == Method::HEAD);
    let destination = header(headers, "sec-fetch-dest").filter(|_| is_safe_navigation);
    match (site, destination) {
        (_, Some("document")) => true,
        (None, _) | (_, Some("iframe")) => header(headers, "referer")
            .and_then(origin)
            .is_some_and(|origin| is_known(&origin)),
        _ => false,
    }
}

pub(crate) fn origin(url: &str) -> Option<String> {
    let url = url.split(['#', '?']).next()?;
    let url: Uri = url.parse().ok()?;
    let scheme = url.scheme_str()?.to_ascii_lowercase();
    let host = url.host()?.to_ascii_lowercase();
    let is_default = |port: &u16| matches!((scheme.as_str(), port), ("http", 80) | ("https", 443));
    Some(match url.port_u16().filter(|port| !is_default(port)) {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

pub fn without_cross_site_user(req: &Req) -> Req {
    let headers = &req.headers;
    let is_cross_site = header(headers, "sec-fetch-site") == Some("cross-site")
        && header(headers, "sec-fetch-mode") == Some("navigate");
    if is_cross_site {
        req.with(|parts| parts.user = None)
    } else {
        req.clone()
    }
}

#[cfg(test)]
mod tests {
    use http::{HeaderName, HeaderValue};

    use super::*;

    fn token(csrf: &[&str], method: &Method, headers: &[(&'static str, &'static str)]) -> bool {
        let config = Settings {
            csrf: csrf.iter().map(|origin| (*origin).into()).collect(),
            ..Settings::default()
        };
        let headers: HeaderMap = headers
            .iter()
            .map(|(name, value)| {
                (
                    HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect();
        find_token(&config, &headers, method).as_deref() == Some("abc")
    }

    #[test]
    fn tokens_are_read_from_headers() {
        let get = &Method::GET;
        for (value, is_found) in [
            ("JWT abc", true),
            ("Bearer abc", true),
            ("bearer   abc", true),
            ("Bearer abc d", false),
            ("Bearer", false),
            ("Basic abc", false),
        ] {
            assert_eq!(token(&[], get, &[("authorization", value)]), is_found);
        }
    }

    #[test]
    fn cookies_need_a_trusted_origin() {
        let own = "https://app.example";
        let cookie = ("cookie", "payload-token=abc");
        let site = |value| ("sec-fetch-site", value);
        let navigate = ("sec-fetch-mode", "navigate");
        let to = |value| ("sec-fetch-dest", value);
        let referer = ("referer", "https://app.example/page?x=1#top");
        let get = &Method::GET;
        let post = &Method::POST;
        assert!(token(&[], get, &[cookie, ("origin", "https://other")]));
        for (method, headers, is_found) in [
            (get, vec![], false),
            (get, vec![("origin", "https://app.example")], true),
            (get, vec![("origin", "https://other"), referer], false),
            (get, vec![site("same-origin")], true),
            (get, vec![site("none")], true),
            (get, vec![site("cross-site")], false),
            (get, vec![site("cross-site"), referer], false),
            (
                get,
                vec![site("cross-site"), navigate, to("document")],
                true,
            ),
            (
                post,
                vec![site("cross-site"), navigate, to("document")],
                false,
            ),
            (get, vec![site("cross-site"), navigate, to("iframe")], false),
            (
                get,
                vec![site("cross-site"), navigate, to("iframe"), referer],
                true,
            ),
            (
                post,
                vec![site("cross-site"), navigate, to("iframe"), referer],
                false,
            ),
            (
                &Method::HEAD,
                vec![site("cross-site"), navigate, to("iframe"), referer],
                true,
            ),
            (get, vec![referer], true),
            (get, vec![("referer", "https://other/")], false),
            (get, vec![("referer", "nonsense")], false),
        ] {
            let mut all = vec![cookie];
            all.extend(headers.clone());
            assert_eq!(
                token(&[own], method, &all),
                is_found,
                "{method} {headers:?}"
            );
        }
    }
}
