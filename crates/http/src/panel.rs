use std::sync::LazyLock;

use cargohold_contracts::{
    Body, Boot, BootRoutes, Document, Endpoint, Error, File, Layout, PageAnswer, PageArgs, Req,
    Response, Result, ServerFunctionCall, Value, json_response,
};
use http::{
    HeaderValue, Method, StatusCode,
    header::{
        ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_TYPE, HeaderMap, HeaderName,
        LOCATION, VARY,
    },
};

use crate::{
    handle::{authenticate, with_locale, without_trailing_slash},
    og,
    query::decode,
};

const FILES: &str = "/_panel";

pub(crate) static ENDPOINTS: LazyLock<Vec<Endpoint>> = LazyLock::new(|| {
    vec![
        og::endpoint(),
        Endpoint::get("/panel/layout", layout),
        Endpoint::post("/panel/page", page),
        Endpoint::post("/panel/server-function", server_function),
    ]
});

async fn layout(req: Req) -> Result<Response> {
    let layout = req.cms.operations.panel.layout(req.clone()).await?;
    json_response(StatusCode::OK, &layout)
}

async fn page(req: Req) -> Result<Response> {
    let args: PageArgs = arguments(&req)?;
    let page = req.cms.operations.panel.page(req.clone(), args).await?;
    json_response(StatusCode::OK, &page)
}

async fn server_function(req: Req) -> Result<Response> {
    let call: ServerFunctionCall = arguments(&req)?;
    let req = match &call.locale {
        Some(locale) => with_locale(&req, locale),
        None => req,
    };
    let panel = &req.cms.operations.panel;
    let result = panel.call(req.clone(), call.function).await?;
    json_response(StatusCode::OK, &result)
}

fn arguments<T: serde::de::DeserializeOwned>(req: &Req) -> Result<T> {
    let data = req.data.as_deref().unwrap_or(&Value::Null);
    T::deserialize(data).map_err(|error| Error::api(error.to_string(), StatusCode::BAD_REQUEST))
}

pub(crate) fn route(base: &str, path: &str) -> String {
    let is_file = path
        .strip_prefix(FILES)
        .is_some_and(|path| path.starts_with('/'));
    format!("{base}{}/*", if is_file { FILES } else { "" })
}

pub(crate) async fn respond(req: &Req, base: &str, path: &str) -> Result<Option<Response>> {
    let config = &req.cms.config;
    if config.admin.disable || ![Method::GET, Method::HEAD].contains(&req.method) {
        return Ok(None);
    }
    if let Some(path) = path
        .strip_prefix(FILES)
        .and_then(|path| path.strip_prefix('/'))
    {
        return Ok(file(req, path));
    }
    let panel = &req.cms.operations.panel;
    let Some(template) = panel.file("index.html") else {
        return Err(Error::not_implemented("the admin panel"));
    };
    if let Some(address) = other_slash(req) {
        return redirect(StatusCode::PERMANENT_REDIRECT, &address).map(Some);
    }

    let req = authenticate(req.clone()).await?;
    let segments = path.split('/').filter(|segment| !segment.is_empty());
    let args = PageArgs {
        segments: segments.map(decode).collect(),
        search_params: search_params(req.uri.query().unwrap_or_default()),
    };
    let layout = panel.layout(req.clone()).await?;
    let page = panel.page(req.clone(), args).await?;
    let mut response = match &page {
        PageAnswer::Redirect { url } => {
            let base_path = without_trailing_slash(&req.cms.config.base_path);
            let is_outside = url.starts_with('/') && !url.starts_with(&format!("{base_path}/"));
            let base_path = if is_outside { base_path } else { "" };
            redirect(StatusCode::TEMPORARY_REDIRECT, &format!("{base_path}{url}"))?
        }
        PageAnswer::View(view) => {
            let is_missing = view.not_found;
            let files = format!("{base}{FILES}");
            let mut response = Response::new(start_page(&req, &template, &files, layout, page)?);
            if is_missing {
                *response.status_mut() = StatusCode::NOT_FOUND;
            }
            response
        }
    };
    let headers = response.headers_mut();
    let scheme = HeaderValue::from_static("Sec-CH-Prefers-Color-Scheme");
    for name in ["accept-ch", "vary", "critical-ch"] {
        headers.insert(HeaderName::from_static(name), scheme.clone());
    }
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers
        .entry(CONTENT_TYPE)
        .or_insert(HeaderValue::from_static("text/html; charset=utf-8"));
    headers.extend(req.response_headers.to_headers());
    Ok(Some(response))
}

fn start_page(
    req: &Req,
    template: &File,
    files: &str,
    layout: Layout,
    page: PageAnswer,
) -> Result<Body> {
    let config = &req.cms.config;
    let boot = Boot {
        base_path: config.base_path.clone(),
        layout: Some(layout),
        page: Some(page),
        routes: BootRoutes {
            admin: config.routes.admin.clone(),
            api: config.routes.api.clone(),
        },
        trailing_slash: config.trailing_slash,
    };
    let boot = serde_json::to_string(&boot)?.replace('<', "\\u003c");
    let template = String::from_utf8_lossy(&template.data).replace("%ASSETS%", files);
    Ok(template.replace("%BOOT%", &boot).into())
}

fn file(req: &Req, path: &str) -> Option<Response> {
    let panel = &req.cms.operations.panel;
    let encodings = [("br", ".br"), ("gzip", ".gz")];
    let compressed = encodings
        .iter()
        .filter(|(encoding, _)| accepts(&req.headers, encoding))
        .find_map(|(encoding, ending)| {
            Some((panel.file(&format!("{path}{ending}"))?, Some(*encoding)))
        });
    let (file, encoding) = compressed.or_else(|| Some((panel.file(path)?, None)))?;
    let mut response = Response::new(file.data.into());
    let headers = response.headers_mut();
    if let Ok(mimetype) = file.mimetype.try_into() {
        headers.insert(CONTENT_TYPE, mimetype);
    }
    if let Some(encoding) = encoding {
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static(encoding));
    }
    headers.insert(VARY, HeaderValue::from_static("Accept-Encoding"));
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    Some(response)
}

fn accepts(headers: &HeaderMap, encoding: &str) -> bool {
    let accepted = headers.get(ACCEPT_ENCODING);
    let accepted = accepted.and_then(|accepted| accepted.to_str().ok());
    accepted
        .unwrap_or_default()
        .split(',')
        .any(|accepted| match accepted.split_once(';') {
            Some((name, weight)) => {
                let weight = weight.trim().trim_start_matches("q=");
                name.trim() == encoding && weight.parse() != Ok(0.0)
            }
            None => accepted.trim() == encoding,
        })
}

fn other_slash(req: &Req) -> Option<String> {
    let path = req.uri.path();
    if path == "/" || path.ends_with('/') == req.cms.config.trailing_slash {
        return None;
    }
    let slash = if path.ends_with('/') { "" } else { "/" };
    let query = req.uri.query().map(|query| format!("?{query}"));
    Some(format!(
        "/{}{slash}{}",
        path.trim_matches(['/', '\\']),
        query.unwrap_or_default()
    ))
}

fn redirect(status: StatusCode, address: &str) -> Result<Response> {
    let mut response = Response::default();
    *response.status_mut() = status;
    response.headers_mut().insert(LOCATION, address.try_into()?);
    Ok(response)
}

fn search_params(query: &str) -> Document {
    let mut params = Document::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let [name, value] = [name, value].map(|text| decode(&text.replace('+', " ")));
        match params.get_mut(&name) {
            Some(Value::Array(values)) => values.push(value.into()),
            Some(first) => *first = vec![first.take(), value.into()].into(),
            None => {
                params.insert(name, value.into());
            }
        }
    }
    params
}
