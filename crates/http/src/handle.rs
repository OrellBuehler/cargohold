use std::sync::Arc;

use cargohold_contracts::{
    AfterErrorArgs, Api, Authenticate, Body, Cms, Document, Endpoint, Error, Locale, Origins, Req,
    RequestBody, RequestOptions, Response, Result, SanitizedCollection, SanitizedConfig, Toggle,
    Value, json, json_response,
};
use http::{
    HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, Uri,
    header::{
        ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS,
        ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, HOST, ORIGIN,
    },
    request::Parts,
};
use tracing::{Instrument, error};

use crate::{
    body::{content_type, parse_json, read_all, read_data},
    collection, global,
    language::request_language,
    log::log_error,
    panel, public,
    query::parse_query,
    route,
    trace::{PanicWatch, request_span, set_error, set_response, set_route},
};

const ALLOWED_HEADERS: &str = "Origin, X-Requested-With, Content-Type, Accept, Authorization, \
    Content-Encoding, x-apollo-tracing, X-Payload-HTTP-Method-Override";

pub async fn handle(cms: &Cms, request: Request<Body>) -> Response {
    let (head, body) = request.into_parts();
    let req = new_request(cms, head, body);
    let span = request_span(&req);
    let _watch = PanicWatch(&span);
    let response = answer(req).instrument(span.clone()).await;
    set_response(&span, &response);
    response
}

async fn answer(req: Req) -> Response {
    let mut collection = None;
    let result = match override_method(&req).await {
        Ok(req) => respond(&req, &mut collection)
            .await
            .map_err(|error| (req, error)),
        Err(error) => Err((req, error)),
    };
    match result {
        Ok(response) => response,
        Err((req, error)) => error_response(&req, collection, error).await,
    }
}

fn new_request(cms: &Cms, head: Parts, body: Body) -> Req {
    let query = parse_query(head.uri.query().unwrap_or_default());
    let language = request_language(&cms.config, &head.headers);
    let req = cms.request(RequestOptions::default()).with(|parts| {
        parts.api = if is_graphql(&cms.config, head.uri.path()) {
            Api::GraphQL
        } else {
            Api::Rest
        };
        parts.method = head.method;
        parts.uri = absolute(head.uri, &head.headers);
        parts.headers = Arc::new(head.headers);
        parts.body = RequestBody::new(body);
        parts.i18n = cms.config.i18n.language(&language);
    });
    with_query(&req, query)
}

fn is_graphql(config: &SanitizedConfig, path: &str) -> bool {
    let base = without_trailing_slash(&config.base_path);
    let api = without_trailing_slash(&config.routes.api);
    !config.graphql.disable
        && without_trailing_slash(path)
            .strip_prefix(base)
            .and_then(|path| path.strip_prefix(api))
            == Some(config.routes.graphql.as_str())
}

fn with_query(req: &Req, query: Document) -> Req {
    let locale = query.get("locale").map(|locale| match locale {
        Value::Array(locales) => locales.first().unwrap_or(locale),
        locale => locale,
    });
    let locale = locale
        .and_then(Value::as_str)
        .filter(|locale| !locale.is_empty())
        .map(Locale::from)
        .filter(|locale| match (&req.cms.config.localization, locale) {
            (_, Locale::All) => true,
            (Some(localization), Locale::Code(code)) => {
                !localization.fallback || localization.locale(code).is_some()
            }
            (None, _) => false,
        });
    let fallback_locale = ["fallbackLocale", "fallback-locale"]
        .iter()
        .find_map(|name| query.get(*name).filter(|locale| **locale != ""))
        .or_else(|| query.get("fallbackLocale"))
        .and_then(|locale| serde_json::from_value(locale.clone()).ok());
    let localization = req.cms.config.localization.as_ref();
    let locale = locale.or_else(|| Some(localization?.default_locale.as_str().into()));
    let req = req.with(|parts| {
        parts.query = Arc::new(query);
        parts.locale = None;
        parts.fallback_locale = None;
    });
    req.cms.request(RequestOptions {
        req: Some(req.clone()),
        locale,
        fallback_locale,
        ..RequestOptions::default()
    })
}

pub(crate) fn with_locale(req: &Req, locale: &str) -> Req {
    let mut query = Document::clone(&req.query);
    query.insert("locale".into(), locale.into());
    with_query(req, query)
}

async fn override_method(req: &Req) -> Result<Req> {
    let is_get = |name: &str| req.headers.get(name).is_some_and(|method| method == "GET");
    if req.method != Method::POST
        || !is_get("x-payload-http-method-override") && !is_get("x-http-method-override")
    {
        return Ok(req.clone());
    }
    let req = req.with(|parts| parts.method = Method::GET);
    match content_type(&req.headers) {
        "application/x-www-form-urlencoded" => {
            let form = read_all(&req, req.body.take()).await?;
            let form = String::from_utf8_lossy(&form);
            let query = [req.uri.query().unwrap_or_default(), &form].join("&");
            Ok(with_query(&req, parse_query(&query)))
        }
        "application/json" => {
            let data = parse_json(&read_all(&req, req.body.take()).await?)?;
            let mut query = Document::clone(&req.query);
            for name in ["locale", "fallbackLocale"] {
                if let Some(value) = data.get(name).filter(|value| !value.is_null()) {
                    query.insert(name.into(), value.clone());
                }
            }
            Ok(with_query(&req, query).with(|parts| parts.data = Some(Arc::new(data))))
        }
        _ => Ok(req),
    }
}

fn absolute(uri: Uri, headers: &HeaderMap) -> Uri {
    if uri.authority().is_some() {
        return uri;
    }
    let host = headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .unwrap_or("localhost");
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    let forwarded = headers.get("x-forwarded-proto");
    let is_secure = forwarded.is_some_and(|scheme| scheme.as_bytes().starts_with(b"https"));
    Uri::builder()
        .scheme(if is_secure { "https" } else { "http" })
        .authority(host)
        .path_and_query(path)
        .build()
        .unwrap_or(uri)
}

async fn respond(req: &Req, collection: &mut Option<Arc<SanitizedCollection>>) -> Result<Response> {
    let config = &req.cms.config;
    let pathname = without_trailing_slash(req.uri.path());
    let base = without_trailing_slash(&config.base_path);
    let api = format!("{base}{}", without_trailing_slash(&config.routes.api));
    let Some(path) = below(&api, pathname) else {
        let file = req.uri.path().strip_prefix(base).unwrap_or_default();
        if let Some(response) = public::respond(req, file).await? {
            set_route(req, || "/public/*".into());
            return Ok(response);
        }
        let admin = format!("{base}{}", without_trailing_slash(&config.routes.admin));
        let page = match below(&admin, pathname) {
            Some(path) => {
                set_route(req, || panel::route(&admin, path));
                panel::respond(req, &admin, path).await?
            }
            None => None,
        };
        return page.map_or_else(|| not_found(req, pathname), Ok);
    };

    let (global_path, is_global) = match path.strip_prefix("/globals") {
        Some(rest) if rest.starts_with('/') => (rest, true),
        _ => (path, false),
    };
    let slug = global_path.split('/').nth(1).unwrap_or_default();
    let global = is_global.then(|| config.global(slug)).flatten();
    let current = (!is_global).then(|| config.collection(slug)).flatten();
    *collection = current.cloned();

    let (own, builtin): (Option<&Toggle<_>>, &[Endpoint]) = match (current, global) {
        (Some(collection), _) => (Some(&collection.endpoints), &collection::ENDPOINTS),
        (None, Some(global)) => (Some(&global.endpoints), &global::ENDPOINTS),
        (None, None) => (None, &panel::ENDPOINTS),
    };
    let path = match own {
        Some(_) => &global_path[slug.len() + 1..],
        None => global_path,
    };
    if own.is_some_and(Toggle::is_disabled) {
        let message = format!("Cannot {} {}", req.method, req.uri);
        return with_cors(
            req,
            json_response(StatusCode::NOT_IMPLEMENTED, &json!({ "message": message }))?,
        );
    }

    let path = if path.is_empty() { "/" } else { path };
    let has_duplicate = current.is_none_or(|collection| collection.disable_duplicate != Some(true));
    let custom = own.map_or(Some(&config.endpoints), Toggle::get);
    let custom = custom.into_iter().flatten();
    let builtin = builtin
        .iter()
        .filter(|endpoint| has_duplicate || endpoint.path != collection::DUPLICATE);
    let custom = route::find(custom, &req.method, path).map(|found| (found, false));
    let found = custom.or_else(|| Some((route::find(builtin, &req.method, path)?, true)));
    let Some(((endpoint, mut params), is_builtin)) = found else {
        if req.method == Method::OPTIONS {
            return with_cors(req, json_response(StatusCode::OK, &json!({}))?);
        }
        return not_found(req, pathname);
    };
    set_route(req, || {
        let pattern = without_trailing_slash(&endpoint.path);
        match (current, global) {
            (Some(collection), _) => format!("{api}/{}{pattern}", collection.slug),
            (None, Some(global)) => format!("{api}/globals/{}{pattern}", global.slug),
            (None, None) => format!("{api}{pattern}"),
        }
    });
    if let Some(collection) = current {
        params.insert("collection".into(), collection.slug.as_str().into());
    } else if let Some(global) = global {
        params.insert("global".into(), global.slug.as_str().into());
    }

    let mut req = req.with(|parts| parts.route_params = Arc::new(params));
    if !endpoint.disable_auth {
        req = authenticate(req).await?;
    }
    if is_builtin {
        req = read_data(&req).await?;
    }
    let response = endpoint.handler.call(req.clone()).await?;
    with_cors(&req, response)
}

fn below<'a>(prefix: &str, path: &'a str) -> Option<&'a str> {
    let path = path.strip_prefix(prefix)?;
    (path.is_empty() || path.starts_with('/')).then_some(path)
}

pub(crate) fn without_trailing_slash(path: &str) -> &str {
    path.strip_suffix('/').unwrap_or(path)
}

fn not_found(req: &Req, pathname: &str) -> Result<Response> {
    let message = format!("Route not found \"{pathname}\"");
    with_cors(
        req,
        json_response(StatusCode::NOT_FOUND, &json!({ "message": message }))?,
    )
}

pub(crate) async fn authenticate(req: Req) -> Result<Req> {
    let args = Authenticate {
        headers: req.headers.clone(),
        can_set_headers: true,
    };
    let result = req
        .cms
        .operations
        .auth
        .authenticate(req.clone(), args)
        .await;
    let authenticated = match result {
        Err(error) if error.is("NotImplemented") => return Ok(req),
        result => result?,
    };
    req.response_headers
        .update(|headers| headers.extend(authenticated.response_headers));
    Ok(req.with(|parts| parts.user = authenticated.user))
}

fn with_cors(req: &Req, mut response: Response) -> Result<Response> {
    let headers = response.headers_mut();
    for (name, value) in &req.response_headers.to_headers() {
        headers.append(name, value.clone());
    }
    let cors = &req.cms.config.cors;
    let mut set = |name: HeaderName, value: HeaderValue| {
        headers.entry(name).or_insert(value);
    };
    set(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("PUT, PATCH, POST, GET, DELETE, OPTIONS"),
    );
    let mut allowed = ALLOWED_HEADERS.to_string();
    for header in cors.headers.iter().filter(|header| !header.is_empty()) {
        allowed += ", ";
        allowed += header;
    }
    set(ACCESS_CONTROL_ALLOW_HEADERS, allowed.try_into()?);
    let origin = req.headers.get(ORIGIN);
    match (&cors.origins, origin) {
        (Origins::All, _) => {
            set(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
        }
        (Origins::List(origins), Some(origin))
            if origins.iter().any(|allowed| origin == allowed.as_str()) =>
        {
            set(
                ACCESS_CONTROL_ALLOW_CREDENTIALS,
                HeaderValue::from_static("true"),
            );
            set(ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
        }
        _ => {}
    }
    Ok(response)
}

async fn error_response(
    req: &Req,
    collection: Option<Arc<SanitizedCollection>>,
    error: Error,
) -> Response {
    let config = &req.cms.config;
    set_error(&error);
    log_error(req, &error);
    let mut status = error.status;
    let mut body = if config.debug || error.is_public {
        format_error(&error)
    } else {
        json!({ "errors": [{ "message": "Something went wrong." }] })
    };
    let error = Arc::new(error);
    let own = collection
        .as_ref()
        .map_or(&[][..], |collection| &collection.hooks.after_error);
    for hook in own.iter().chain(&config.hooks.after_error) {
        let args = AfterErrorArgs {
            error: error.clone(),
            result: Some(body.clone()),
            graphql_result: None,
            collection: collection.clone(),
            req: req.clone(),
        };
        match hook.call(args).await {
            Ok(Some(changed)) => {
                if let Some(response) = changed.response {
                    body = Value::Object(response);
                }
                status = changed.status.unwrap_or(status);
            }
            Ok(None) => {}
            Err(error) => {
                error!("an afterError hook failed: {error}");
                break;
            }
        }
    }
    json_response(status, &body)
        .and_then(|response| with_cors(req, response))
        .unwrap_or_else(|_| {
            let mut response = Response::default();
            *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
            response
        })
}

fn format_error(error: &Error) -> Value {
    let mut formatted = Document::new();
    if let Some(data) = &error.data {
        formatted.insert("name".into(), error.name.as_ref().into());
        formatted.insert("data".into(), data.clone());
    }
    formatted.insert("message".into(), error.message.as_str().into());
    json!({ "errors": [formatted] })
}
