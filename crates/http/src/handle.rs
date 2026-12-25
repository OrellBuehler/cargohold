use std::sync::Arc;

use cargohold_contracts::{
    AfterErrorArgs, Api, Authenticate, Body, Cms, Document, Endpoint, Error, Origins, Req,
    RequestBody, RequestOptions, Response, Result, SanitizedCollection, Toggle, Value, json,
    json_response,
};
use http::{
    HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, Uri,
    header::{
        ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS,
        ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, HOST, ORIGIN, SET_COOKIE,
    },
};

use crate::{
    body::{BODY_LIMIT, content_type},
    collection::ENDPOINTS,
    query::parse_query,
    route,
};

const ALLOWED_HEADERS: &str = "Origin, X-Requested-With, Content-Type, Accept, Authorization, \
    Content-Encoding, x-apollo-tracing, X-Payload-HTTP-Method-Override";

pub async fn handle(cms: &Cms, request: Request<Body>) -> Response {
    let req = match request_from(cms, request).await {
        Ok(req) => req,
        Err(error) => {
            let req = cms.request(RequestOptions::default());
            return error_response(&req, None, error).await;
        }
    };
    let mut collection = None;
    match respond(&req, &mut collection).await {
        Ok(response) => response,
        Err(error) => error_response(&req, collection, error).await,
    }
}

async fn request_from(cms: &Cms, request: Request<Body>) -> Result<Req> {
    let (mut head, mut body) = request.into_parts();
    let mut query = head.uri.query().unwrap_or_default().to_string();
    let is_get = |name: &str| head.headers.get(name).is_some_and(|method| method == "GET");
    if head.method == Method::POST
        && (is_get("x-payload-http-method-override") || is_get("x-http-method-override"))
    {
        head.method = Method::GET;
        match content_type(&head.headers) {
            "application/x-www-form-urlencoded" => {
                let form = std::mem::take(&mut body).collect(BODY_LIMIT).await?;
                query = String::from_utf8_lossy(&form).into_owned();
            }
            "application/json" => {
                return Err(Error::not_implemented("a GET request with a JSON body"));
            }
            _ => {}
        }
    }
    let query = parse_query(&query);
    let fallback_locale = ["fallbackLocale", "fallback-locale"]
        .iter()
        .find_map(|name| query.get(*name).cloned())
        .and_then(|locale| serde_json::from_value(locale).ok());
    let req = cms.request(RequestOptions::default()).with(|parts| {
        parts.api = Api::Rest;
        parts.method = head.method;
        parts.uri = absolute(head.uri, &head.headers);
        parts.headers = Arc::new(head.headers);
        parts.query = Arc::new(query);
        parts.body = RequestBody::new(body);
        parts.locale = None;
        parts.fallback_locale = None;
    });
    Ok(cms.request(RequestOptions {
        req: Some(req),
        fallback_locale,
        ..RequestOptions::default()
    }))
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
    Uri::builder()
        .scheme("http")
        .authority(host)
        .path_and_query(path)
        .build()
        .unwrap_or(uri)
}

async fn respond(req: &Req, collection: &mut Option<Arc<SanitizedCollection>>) -> Result<Response> {
    let config = &req.cms.config;
    let pathname = without_trailing_slash(req.uri.path());
    let Some(path) = pathname
        .strip_prefix(without_trailing_slash(&config.routes.api))
        .filter(|path| path.is_empty() || path.starts_with('/'))
    else {
        return not_found(req, pathname);
    };

    let (global_path, is_global) = match path.strip_prefix("/globals") {
        Some(rest) if rest.starts_with('/') => (rest, true),
        _ => (path, false),
    };
    let slug = global_path.split('/').nth(1).unwrap_or_default();
    let global = is_global.then(|| config.global(slug)).flatten();
    let current = (!is_global).then(|| config.collection(slug)).flatten();
    *collection = current.cloned();

    let root = Toggle::Enabled(config.endpoints.clone());
    let (endpoints, builtin, path): (&Toggle<Vec<Endpoint>>, &[Endpoint], &str) =
        match (current, global) {
            (Some(collection), _) => (
                &collection.endpoints,
                &ENDPOINTS,
                &global_path[slug.len() + 1..],
            ),
            (None, Some(global)) => (&global.endpoints, &[], &global_path[slug.len() + 1..]),
            (None, None) => (&root, &[], global_path),
        };
    if endpoints.is_disabled() {
        let message = format!("Cannot {} {}", req.method, req.uri);
        return with_cors(
            req,
            json_response(StatusCode::NOT_IMPLEMENTED, &json!({ "message": message }))?,
        );
    }

    let path = if path.is_empty() { "/" } else { path };
    let custom = endpoints.get().into_iter().flatten();
    let Some((endpoint, mut params)) = route::find(custom.chain(builtin), &req.method, path) else {
        if req.method == Method::OPTIONS {
            return with_cors(req, json_response(StatusCode::OK, &json!({}))?);
        }
        return not_found(req, pathname);
    };
    if let Some(collection) = current {
        params.insert("collection".into(), collection.slug.as_str().into());
    } else if let Some(global) = global {
        params.insert("global".into(), global.slug.as_str().into());
    }

    let mut req = req.with(|parts| parts.route_params = Arc::new(params));
    if !endpoint.disable_auth {
        req = authenticate(req).await?;
    }
    let response = endpoint.handler.call(req.clone()).await?;
    with_cors(&req, response)
}

fn without_trailing_slash(path: &str) -> &str {
    path.strip_suffix('/').unwrap_or(path)
}

fn not_found(req: &Req, pathname: &str) -> Result<Response> {
    let message = format!("Route not found \"{pathname}\"");
    with_cors(
        req,
        json_response(StatusCode::NOT_FOUND, &json!({ "message": message }))?,
    )
}

async fn authenticate(req: Req) -> Result<Req> {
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
    let mut headers = req.response_headers.to_headers();
    for (name, value) in response.headers() {
        if name == SET_COOKIE {
            headers.append(name, value.clone());
        } else {
            headers.insert(name, value.clone());
        }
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
    *response.headers_mut() = headers;
    Ok(response)
}

async fn error_response(
    req: &Req,
    collection: Option<Arc<SanitizedCollection>>,
    error: Error,
) -> Response {
    let config = &req.cms.config;
    if error.status == StatusCode::INTERNAL_SERVER_ERROR {
        eprintln!("{} {} failed with {error}", req.method, req.uri.path());
    }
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
                eprintln!("An afterError hook failed with {error}");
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
