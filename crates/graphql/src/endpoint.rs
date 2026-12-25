use std::sync::{Arc, OnceLock};

use cargohold_contracts::{
    AfterErrorArgs, Api, Document, Endpoint, Error, GraphqlRuleArgs, Req, Response, Result,
    Settings, Value, document, json, json_response,
};
use cargohold_http::{log_error, read_data};
use http::{
    HeaderName, HeaderValue, StatusCode,
    header::{ACCEPT, CONTENT_TYPE, SET_COOKIE},
};

use crate::{
    error::GraphqlError,
    execute::{Outcome, execute, find_operation},
    language::{ast::OperationKind, parse},
    playground,
    schema::Schema,
    validate::{Options, query_fields, validate},
};

const JSON: &str = "application/json; charset=utf-8";
const GRAPHQL_JSON: &str = "application/graphql-response+json; charset=utf-8";

struct Params {
    query: String,
    operation_name: Option<String>,
    variables: Arc<Document>,
}

type SchemaCell = Arc<OnceLock<Result<Schema, String>>>;

pub fn endpoints(settings: &Settings) -> Vec<Endpoint> {
    let schema = SchemaCell::default();
    let routes = &settings.routes;
    vec![
        Endpoint::post(routes.graphql.as_str(), move |req| {
            answer(req, schema.clone())
        }),
        Endpoint::get(routes.graphql_playground.as_str(), playground::page).without_auth(),
    ]
}

pub fn is_production() -> bool {
    !std::env::var("NODE_ENV").is_ok_and(|value| matches!(&*value, "development" | "test"))
}

fn empty(status: StatusCode) -> Response {
    let mut response = Response::default();
    *response.status_mut() = status;
    response
}

fn typed(status: StatusCode, content_type: &'static str, body: &Value) -> Result<Response> {
    let mut response = json_response(status, body)?;
    let value = HeaderValue::from_static(content_type);
    response.headers_mut().insert(CONTENT_TYPE, value);
    Ok(response)
}

fn refused(message: &str) -> Result<Response> {
    let body = json!({ "errors": [{ "message": message }] });
    typed(StatusCode::BAD_REQUEST, JSON, &body)
}

fn header(req: &Req, name: HeaderName) -> String {
    let values = req.headers.get_all(name);
    let values: Vec<_> = values
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    values
        .join(",")
        .replace(char::is_whitespace, "")
        .to_lowercase()
}

fn accepted_type(accept: &str) -> Option<&'static str> {
    let accept = if accept.is_empty() { "*/*" } else { accept };
    accept.split(',').find_map(|accept| {
        let mut parts = accept.split(';');
        let media_type = parts.next().unwrap_or_default();
        let charset = parts
            .find(|part| part.contains("charset="))
            .unwrap_or("charset=utf-8");
        match (media_type, charset) {
            ("application/graphql-response+json", "charset=utf-8") => Some(GRAPHQL_JSON),
            ("application/json" | "application/*" | "*/*", "charset=utf-8" | "charset=utf8") => {
                Some(JSON)
            }
            _ => None,
        }
    })
}

fn is_json(content_type: &str) -> bool {
    let (media_type, rest) = content_type.split_once(';').unwrap_or((content_type, ""));
    let charset = rest.split(';').next().unwrap_or_default();
    media_type == "application/json" && matches!(charset, "" | "charset=utf-8")
}

fn params(data: Option<&Value>) -> Result<Params, &'static str> {
    let data = data.ok_or("Missing body")?;
    let data = data.as_object().ok_or("JSON body must be an object")?;
    let get = |name| data.get(name).filter(|value| !value.is_null());
    let query = get("query").ok_or("Missing query")?;
    let query = query.as_str().ok_or("Invalid query")?;
    let object = |name, message| match get(name) {
        None => Ok(Document::new()),
        Some(Value::Object(object)) => Ok(object.clone()),
        Some(_) => Err(message),
    };
    let variables = object("variables", "Invalid variables")?;
    let operation_name = match get("operationName") {
        None => None,
        Some(Value::String(name)) => Some(name.clone()),
        Some(_) => return Err("Invalid operationName"),
    };
    object("extensions", "Invalid extensions")?;
    Ok(Params {
        query: query.into(),
        operation_name,
        variables: Arc::new(variables),
    })
}

async fn answer(req: Req, schema: SchemaCell) -> Result<Response> {
    let config = req.cms.config.clone();
    if config.graphql.disable {
        return Ok(empty(StatusCode::NOT_FOUND));
    }
    let Some(content_type) = accepted_type(&header(&req, ACCEPT)) else {
        let mut response = empty(StatusCode::NOT_ACCEPTABLE);
        let accept = HeaderValue::from_static(
            "application/graphql-response+json; charset=utf-8, application/json; charset=utf-8",
        );
        response.headers_mut().insert(ACCEPT, accept);
        return Ok(response);
    };
    if !is_json(&header(&req, CONTENT_TYPE)) {
        return Ok(empty(StatusCode::UNSUPPORTED_MEDIA_TYPE));
    }
    let req = read_data(&req)
        .await?
        .with(|parts| parts.api = Api::GraphQL);
    let params = match params(req.data.as_deref()) {
        Ok(params) => params,
        Err(message) => return refused(message),
    };
    let schema = schema.get_or_init(|| {
        let db = &req.cms.db;
        Schema::from_config(&config, db.default_id_type(), db.allow_id_on_create())
            .map_err(|error| error.message)
    });
    let schema = schema
        .as_ref()
        .map_err(|error| Error::internal(error.as_str()))?;

    let query = params.query.as_str();
    let failed = |errors: Vec<GraphqlError>| {
        let errors: Value = errors.iter().map(|error| error.to_json(query)).collect();
        let status = if content_type == JSON {
            StatusCode::OK
        } else {
            StatusCode::BAD_REQUEST
        };
        typed(status, content_type, &json!({ "errors": errors }))
    };
    let document = match parse(query) {
        Ok(document) => document,
        Err(error) => return failed(vec![error]),
    };
    let graphql = &config.graphql;
    let options = Options {
        max_complexity: graphql.max_complexity,
        variables: &params.variables,
        is_introspection_blocked: graphql.disable_introspection_in_production && is_production(),
    };
    let mut errors = validate(schema, &document, &options);
    if let Some(rules) = &graphql.validation_rules {
        let args = GraphqlRuleArgs {
            query: query.into(),
            operation_name: params.operation_name.clone(),
            variables: params.variables.clone(),
            fields: query_fields(&document),
        };
        let refused = rules.call(args).into_iter();
        errors.extend(refused.map(|error| GraphqlError::new(error.message).at(error.position)));
    }
    if !errors.is_empty() {
        return failed(errors);
    }
    let Ok(operation) = find_operation(&document, params.operation_name.as_deref()) else {
        return failed(vec![GraphqlError::new("Unable to detect operation AST")]);
    };
    if operation.kind == OperationKind::Subscription {
        return failed(vec![GraphqlError::new("Subscriptions are not supported")]);
    }

    let outcome = execute(schema, &document, operation, &params.variables, req.clone()).await;
    let Outcome {
        data,
        errors,
        cookie,
    } = outcome;
    let mut result = Document::new();
    if !errors.is_empty() {
        let mut formatted = Vec::with_capacity(errors.len());
        for error in errors {
            formatted.push(format_error(&req, query, error).await?);
        }
        result.insert("errors".into(), formatted.into());
    }
    if let Some(data) = data {
        result.insert("data".into(), data);
    }
    let mut response = typed(StatusCode::OK, content_type, &result.into())?;
    if let Some(cookie) = cookie {
        response.headers_mut().insert(SET_COOKIE, cookie);
    }
    Ok(response)
}

async fn format_error(req: &Req, query: &str, error: GraphqlError) -> Result<Value> {
    let config = &req.cms.config;
    let locations = error.locations(query);
    let path = error.path;
    let error = error
        .source
        .unwrap_or_else(|| Arc::new(Error::internal(error.message).with_name("GraphQLError")));
    log_error(req, &error);
    let status = error.status;
    let is_hidden = !config.debug && status == StatusCode::INTERNAL_SERVER_ERROR;
    let message = if is_hidden {
        "Something went wrong."
    } else {
        &error.message
    };
    let mut extensions = document! { "name": error.name.as_ref() };
    if let Some(data) = &error.data {
        extensions.insert("data".into(), data.clone());
    }
    if config.debug {
        extensions.insert("stack".into(), error.to_string().into());
    }
    extensions.insert("statusCode".into(), status.as_u16().into());
    let mut formatted = document! { "extensions": extensions };
    if let Some(locations) = locations {
        formatted.insert("locations".into(), locations);
    }
    formatted.insert("message".into(), message.into());
    if let Some(path) = path {
        formatted.insert("path".into(), json!(path));
    }
    let mut formatted = Value::from(formatted);
    for hook in &config.hooks.after_error {
        let args = AfterErrorArgs {
            error: error.clone(),
            result: None,
            graphql_result: Some(formatted.clone()),
            collection: None,
            req: req.clone(),
        };
        let changed = hook.call(args).await?;
        if let Some(result) = changed.and_then(|result| result.graphql_result) {
            formatted = result;
        }
    }
    Ok(formatted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_read_like_payload() {
        for (accept, expected) in [
            ("", Some(JSON)),
            ("text/html,*/*;q=0.8", Some(JSON)),
            (
                "application/graphql-response+json,application/json",
                Some(GRAPHQL_JSON),
            ),
            ("application/json;charset=utf8", Some(JSON)),
            ("application/json;charset=latin1", None),
            ("text/html", None),
        ] {
            assert_eq!(accepted_type(accept), expected, "{accept}");
        }
        for (content_type, expected) in [
            ("application/json", true),
            ("application/json;charset=utf-8", true),
            ("application/json;charset=latin1", false),
            ("multipart/form-data;boundary=a", false),
            ("", false),
        ] {
            assert_eq!(is_json(content_type), expected, "{content_type}");
        }
    }
}
