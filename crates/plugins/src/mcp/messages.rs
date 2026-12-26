use base64::{Engine, engine::general_purpose::STANDARD};
use cargohold_contracts::{Document, Error, Response, Result, Value, json, json_response};
use cargohold_js::{WithHeader, empty_response};
use http::{HeaderMap, StatusCode, header::ACCEPT, header::CONTENT_TYPE};

use super::server::{Era, INVALID_PARAMS, METHOD_NOT_FOUND, RpcError, Server};

pub(super) const LEGACY_VERSIONS: [&str; 5] = [
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
    "2024-10-07",
];
pub(super) const MODERN_VERSION: &str = "2026-07-28";
pub(super) const DEFAULT_BODY_SIZE: usize = 4 * 1024 * 1024;

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const LONGEST_BATCH: usize = 100;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;
const TRANSPORT_ERROR: i64 = -32000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Request,
    Notification,
    Answer,
}

pub(super) fn kind_of(message: &Value) -> Option<Kind> {
    let object = message.as_object()?;
    let only = |names: &[&str]| object.keys().all(|key| names.contains(&key.as_str()));
    let is_id = |id: &Value| id.is_string() || id.is_i64() || id.is_u64();
    let has_params = object.get("params").is_none_or(Value::is_object);
    if object.get("jsonrpc")? != "2.0" {
        return None;
    }
    if object.get("method").is_some_and(Value::is_string) && has_params {
        if object.get("id").is_some_and(is_id) && only(&["jsonrpc", "id", "method", "params"]) {
            return Some(Kind::Request);
        }
        return only(&["jsonrpc", "method", "params"]).then_some(Kind::Notification);
    }
    let is_result = object.get("id").is_some_and(is_id)
        && object.get("result").is_some_and(Value::is_object)
        && only(&["jsonrpc", "id", "result"]);
    let is_error = object.get("id").is_none_or(is_id)
        && object
            .get("error")
            .is_some_and(|error| error["code"].is_i64() && error["message"].is_string())
        && only(&["jsonrpc", "id", "error"]);
    (is_result || is_error).then_some(Kind::Answer)
}

#[derive(Debug)]
struct Rejection {
    code: i64,
    data: Option<Value>,
    message: String,
    status: StatusCode,
}

impl Rejection {
    fn new(status: StatusCode, code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            data: None,
            message: message.into(),
            status,
        }
    }

    fn bad(code: i64, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message)
    }

    fn data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    fn mismatch(header: &str, body: String) -> Self {
        let message = format!("Bad Request: the request headers and body disagree: {body}");
        let data = json!({ "mismatch": { "header": header, "body": body } });
        Self::bad(HEADER_MISMATCH, message).data(data)
    }

    fn unsupported(version: &str) -> Self {
        let message = format!("Unsupported protocol version: {version}");
        let data = json!({ "supported": [MODERN_VERSION], "requested": version });
        Self::bad(UNSUPPORTED_VERSION, message).data(data)
    }

    fn body(&self, id: Value) -> Value {
        tracing::error!("Error serving MCP request: {}", self.message);
        let mut error = json!({ "code": self.code, "message": self.message });
        if let Some(data) = &self.data {
            error["data"] = data.clone();
        }
        json!({ "jsonrpc": "2.0", "error": error, "id": id })
    }

    fn response(self, id: Value) -> Result<Response> {
        json_response(self.status, &self.body(id))
    }
}

type Checked<T = ()> = std::result::Result<T, Rejection>;

fn is_modern(version: &str) -> bool {
    version >= MODERN_VERSION
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let value = headers.get(name)?.to_str().ok()?;
    Some(value.trim_matches([' ', '\t']))
}

fn meta_of(message: &Value) -> Option<&Document> {
    message.get("params")?.get("_meta")?.as_object()
}

fn has_claim(message: &Value) -> bool {
    meta_of(message).is_some_and(|meta| meta.contains_key(VERSION_KEY))
}

fn claimed_version(message: &Value) -> Option<&str> {
    meta_of(message)?.get(VERSION_KEY)?.as_str()
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn envelope_issues(meta: Option<&Document>) -> Vec<(&'static str, String)> {
    let expected = [(VERSION_KEY, "string"), (CAPABILITIES_KEY, "object")];
    let value = |key: &str| meta.and_then(|meta| meta.get(key));
    let missing = expected
        .iter()
        .filter(|(key, _)| value(key).is_none())
        .map(|(key, _)| (*key, "missing".to_owned()));
    let invalid = expected.iter().filter_map(|(key, expected)| {
        let received = type_name(value(key)?);
        let message = format!("Invalid input: expected {expected}, received {received}");
        (received != *expected).then_some((*key, message))
    });
    missing.chain(invalid).collect()
}

fn invalid_envelope((key, problem): &(&str, String)) -> Rejection {
    let message =
        format!("Invalid _meta envelope for protocol revision {MODERN_VERSION}: {key}: {problem}");
    let data = json!({ "envelope": { "key": key, "problem": problem } });
    Rejection::bad(INVALID_PARAMS, message).data(data)
}

struct Headers<'a> {
    method: Option<&'a str>,
    name: Option<&'a str>,
    version: Option<&'a str>,
}

impl<'a> Headers<'a> {
    fn new(headers: &'a HeaderMap) -> Self {
        Self {
            method: header(headers, "mcp-method"),
            name: header(headers, "mcp-name"),
            version: header(headers, "mcp-protocol-version"),
        }
    }

    fn check_method(&self, what: &str, method: &str) -> Checked {
        match self.method.filter(|given| *given != method) {
            Some(given) => Err(Rejection::mismatch(
                given,
                format!("the {what} names method {method} but the Mcp-Method header names {given}"),
            )),
            None => Ok(()),
        }
    }

    fn check_version(&self, what: &str, claimed: Option<&str>) -> Checked {
        match (self.version, claimed) {
            (Some(given), Some(claimed)) if given != claimed => Err(Rejection::mismatch(
                given,
                format!(
                    "the {what} envelope names protocol version {claimed} but the MCP-Protocol-Version header names {given}"
                ),
            )),
            _ => Ok(()),
        }
    }

    fn check_request(&self, message: &Value, version: &str) -> Checked {
        let method = message["method"].as_str().unwrap_or_default();
        if self.version.is_none() {
            return Err(Rejection::mismatch(
                "(missing)",
                format!(
                    "the body envelope names protocol version {version} but the required MCP-Protocol-Version header is absent"
                ),
            ));
        }
        if self.method.is_none() {
            return Err(Rejection::mismatch(
                "(missing)",
                format!(
                    "the body names method {method} but the required Mcp-Method header is absent"
                ),
            ));
        }
        let field = match method {
            "tools/call" | "prompts/get" => "name",
            "resources/read" => "uri",
            "tasks/get" | "tasks/update" | "tasks/cancel" => "taskId",
            _ => return Ok(()),
        };
        let value = message["params"][field].as_str();
        let Some(given) = self.name else {
            return match value {
                Some(value) => Err(Rejection::mismatch(
                    "(missing)",
                    format!(
                        "the body carries params.{field}=\"{value}\" but the required Mcp-Name header is absent"
                    ),
                )),
                None => Ok(()),
            };
        };
        let encoded = given.strip_prefix("=?base64?");
        let decoded = match encoded.and_then(|encoded| encoded.strip_suffix("?=")) {
            Some(encoded) => STANDARD
                .decode(encoded)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok()),
            None => Some(given.to_owned()),
        };
        let Some(decoded) = decoded else {
            return Err(Rejection::mismatch(
                given,
                "the Mcp-Name header carries an invalid Base64 sentinel value".into(),
            ));
        };
        match value.filter(|value| *value != decoded) {
            Some(value) => Err(Rejection::mismatch(
                given,
                format!(
                    "the body carries params.{field}=\"{value}\" but the Mcp-Name header names \"{decoded}\""
                ),
            )),
            None => Ok(()),
        }
    }
}

fn era_of_request(message: &Value, headers: &Headers) -> Checked<Era> {
    let method = message["method"].as_str().unwrap_or_default();
    let modern_header = headers.version.filter(|version| is_modern(version));
    let issues = envelope_issues(meta_of(message));
    let claims_modern = claimed_version(message).is_some_and(is_modern) && issues.is_empty();
    if method == "initialize" && !claims_modern {
        return match modern_header {
            Some(version) => Err(Rejection::mismatch(
                version,
                "an initialize request (legacy handshake) was sent with a modern MCP-Protocol-Version header"
                    .into(),
            )),
            None => Ok(Era::Legacy),
        };
    }
    if has_claim(message) {
        if let Some(issue) = issues.first() {
            return Err(invalid_envelope(issue));
        }
        headers.check_version("body", claimed_version(message))?;
        headers.check_method("body", method)?;
        return Ok(Era::Modern);
    }
    let Some(version) = modern_header else {
        return Ok(Era::Legacy);
    };
    let missing: Vec<&str> = match meta_of(message) {
        None => vec!["_meta"],
        Some(_) => {
            let missing = issues.iter().filter(|(_, problem)| problem == "missing");
            missing.map(|(key, _)| *key).collect()
        }
    };
    let message = format!(
        "Invalid params: the MCP-Protocol-Version header names protocol revision {version}, but the request is missing the required per-request envelope key(s): {}",
        missing.join(", ")
    );
    let data = json!({ "envelope": { "missing": missing } });
    Err(Rejection::bad(INVALID_PARAMS, message).data(data))
}

fn era_of_notification(message: &Value, headers: &Headers) -> Checked<Era> {
    let method = message["method"].as_str().unwrap_or_default();
    if has_claim(message) {
        let Some(claimed) = claimed_version(message) else {
            let issues = envelope_issues(meta_of(message));
            let own = issues.iter().find(|(key, _)| *key == VERSION_KEY);
            let unknown = (VERSION_KEY, "expected a protocol version string".into());
            return Err(invalid_envelope(own.unwrap_or(&unknown)));
        };
        headers.check_version("notification", Some(claimed))?;
        if is_modern(claimed) {
            headers.check_method("notification body", method)?;
        }
        return Ok(Era::Modern);
    }
    if headers.version.is_some_and(is_modern) {
        headers.check_method("notification body", method)?;
        return Ok(Era::Modern);
    }
    Ok(Era::Legacy)
}

fn era_of(body: &Value, headers: &Headers) -> Checked<Era> {
    let invalid = |message: &str| Err(Rejection::bad(INVALID_REQUEST, message));
    if let Some(batch) = body.as_array() {
        if batch.is_empty() {
            return invalid("Bad Request: empty JSON-RPC batch");
        }
        for message in batch {
            if has_claim(message) {
                return invalid(
                    "Bad Request: JSON-RPC batches may not contain requests for protocol revision 2026-07-28 or later",
                );
            }
            if kind_of(message).is_none() {
                return invalid("Bad Request: JSON-RPC batch contains an invalid message");
            }
        }
        return Ok(Era::Legacy);
    }
    match kind_of(body) {
        Some(Kind::Answer) => Ok(Era::Legacy),
        Some(Kind::Request) => era_of_request(body, headers),
        Some(Kind::Notification) => era_of_notification(body, headers),
        None => invalid("Bad Request: the request body is not a valid JSON-RPC message"),
    }
}

fn is_json(headers: &HeaderMap) -> bool {
    let kind = header(headers, CONTENT_TYPE.as_str()).unwrap_or_default();
    let essence = kind.split(';').next().unwrap_or_default().trim();
    essence.eq_ignore_ascii_case("application/json")
}

fn check_json(headers: &HeaderMap) -> Checked {
    if is_json(headers) {
        return Ok(());
    }
    Err(Rejection::new(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        TRANSPORT_ERROR,
        "Unsupported Media Type: Content-Type must be application/json",
    ))
}

fn check_legacy(headers: &HeaderMap) -> Checked {
    let accept = headers.get(ACCEPT).and_then(|accept| accept.to_str().ok());
    let accepts = |kind: &str| accept.is_some_and(|accept| accept.contains(kind));
    if !accepts("application/json") || !accepts("text/event-stream") {
        return Err(Rejection::new(
            StatusCode::NOT_ACCEPTABLE,
            TRANSPORT_ERROR,
            "Not Acceptable: Client must accept both application/json and text/event-stream",
        ));
    }
    check_json(headers)
}

fn legacy_messages(body: Value, headers: &HeaderMap) -> Checked<Vec<Value>> {
    let messages = match body {
        Value::Array(batch) => batch,
        message => vec![message],
    };
    if messages.len() > LONGEST_BATCH {
        return Err(Rejection::bad(
            INVALID_REQUEST,
            format!("Invalid Request: Batch must not exceed {LONGEST_BATCH} messages"),
        ));
    }
    let is_initialize = |message: &Value| {
        let params = &message["params"];
        message["method"] == "initialize"
            && message.get("id").is_some()
            && params["protocolVersion"].is_string()
            && params["capabilities"].is_object()
            && params["clientInfo"].is_object()
    };
    if messages.iter().any(is_initialize) {
        if messages.len() > 1 {
            return Err(Rejection::bad(
                INVALID_REQUEST,
                "Invalid Request: Only one initialization request is allowed",
            ));
        }
        return Ok(messages);
    }
    let version = header(headers, "mcp-protocol-version");
    match version.filter(|version| !LEGACY_VERSIONS.contains(version)) {
        Some(version) => Err(Rejection::bad(
            TRANSPORT_ERROR,
            format!(
                "Bad Request: Unsupported protocol version: {version} (supported versions: {})",
                LEGACY_VERSIONS.join(", ")
            ),
        )),
        None => Ok(messages),
    }
}

pub(super) async fn answer(server: &Server, message: &Value) -> (Value, Option<i64>) {
    let method = message["method"].as_str().unwrap_or_default();
    let id = &message["id"];
    match server.answer(method, &message["params"]).await {
        Ok(result) => (
            json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            None,
        ),
        Err(RpcError {
            code,
            data,
            message,
        }) => {
            let mut error = json!({ "code": code, "message": message });
            if let Some(data) = data {
                error["data"] = data;
            }
            let answer = json!({ "jsonrpc": "2.0", "id": id, "error": error });
            (answer, Some(code))
        }
    }
}

async fn serve_legacy(server: &Server, messages: Vec<Value>) -> Result<Response> {
    let mut answers = Vec::new();
    for message in &messages {
        if kind_of(message) == Some(Kind::Request) {
            answers.push(answer(server, message).await.0);
        }
    }
    match answers.len() {
        0 => empty_response(StatusCode::ACCEPTED),
        1 => json_response(StatusCode::OK, &answers[0]),
        _ => json_response(StatusCode::OK, &answers),
    }
}

fn check_modern(message: &Value, headers: &Headers) -> Checked {
    let is_request = kind_of(message) == Some(Kind::Request);
    let version = match claimed_version(message) {
        Some(version) => version,
        None => headers.version.unwrap_or("unknown"),
    };
    if version != MODERN_VERSION {
        return Err(Rejection::unsupported(version));
    }
    if is_request {
        headers.check_request(message, version)?;
    }
    if is_request && message["method"] == "subscriptions/listen" {
        return Err(Rejection::new(
            StatusCode::OK,
            -32603,
            "Subscription limit reached",
        ));
    }
    Ok(())
}

async fn serve_modern(server: &Server, message: &Value) -> Result<Response> {
    if kind_of(message) != Some(Kind::Request) {
        return empty_response(StatusCode::ACCEPTED);
    }
    let (answer, code) = answer(server, message).await;
    let status = match code {
        Some(METHOD_NOT_FOUND) => StatusCode::NOT_FOUND,
        _ => StatusCode::OK,
    };
    json_response(status, &answer)
}

pub(super) async fn serve(
    headers: &HeaderMap,
    body: std::result::Result<Vec<u8>, usize>,
    server: impl FnOnce(Era) -> Result<Server, Error>,
) -> Result<Response> {
    let body = match body {
        Ok(body) => body,
        Err(limit) => {
            let too_large = Rejection::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                TRANSPORT_ERROR,
                format!("Payload Too Large: Request body must not exceed {limit} bytes"),
            );
            let checked = check_json(headers).and(Err::<(), _>(too_large));
            return match checked {
                Err(rejection) => rejection.response(Value::Null),
                Ok(()) => empty_response(StatusCode::PAYLOAD_TOO_LARGE),
            };
        }
    };
    let Ok(body) = serde_json::from_slice::<Value>(&body) else {
        let checked = check_legacy(headers);
        let invalid = Rejection::bad(PARSE_ERROR, "Parse error: Invalid JSON");
        return checked.err().unwrap_or(invalid).response(Value::Null);
    };
    let named = Headers::new(headers);
    let id = match body.get("method") {
        Some(Value::String(_)) => body["id"].clone(),
        _ => Value::Null,
    };
    let era = era_of(&body, &named);
    if !matches!(era, Ok(Era::Legacy))
        && let Err(rejection) = check_json(headers)
    {
        return rejection.response(Value::Null);
    }
    match era {
        Err(rejection) => rejection.response(id),
        Ok(Era::Legacy) => {
            let checked = check_legacy(headers).and_then(|()| legacy_messages(body, headers));
            match checked {
                Err(rejection) => rejection.response(Value::Null),
                Ok(messages) => serve_legacy(&server(Era::Legacy)?, messages).await,
            }
        }
        Ok(Era::Modern) => match check_modern(&body, &named) {
            Err(rejection) => rejection.response(id),
            Ok(()) => serve_modern(&server(Era::Modern)?, &body).await,
        },
    }
}

pub(super) async fn answer_line(
    server: impl FnOnce(Era) -> Result<Server>,
    line: &str,
) -> Result<Option<Value>> {
    let message = serde_json::from_str::<Value>(line).unwrap_or_default();
    let is_request = match kind_of(&message) {
        Some(kind) => kind == Kind::Request,
        None => {
            tracing::error!("Error serving MCP over stdio: the line is not a JSON-RPC message");
            return Ok(None);
        }
    };
    if !is_request {
        return Ok(None);
    }
    let none = Headers {
        method: None,
        name: None,
        version: None,
    };
    let era = era_of_request(&message, &none).and_then(|era| match claimed_version(&message) {
        Some(version) if era == Era::Modern && version != MODERN_VERSION => {
            Err(Rejection::unsupported(version))
        }
        _ => Ok(era),
    });
    Ok(Some(match era {
        Ok(era) => answer(&server(era)?, &message).await.0,
        Err(rejection) => rejection.body(message["id"].clone()),
    }))
}

pub(super) fn not_allowed() -> Result<Response> {
    empty_response(StatusCode::METHOD_NOT_ALLOWED).with_header("Allow", "POST")
}
