use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, LazyLock},
};

use cargohold_contracts::{Document, Error, Result, Value, json};
use cargohold_js::{
    Fetch, Js, encode_uri_component, fetch, hmac_sha256_hex, now_ms, parse_int, random_hex,
};
use http::StatusCode;

const API_VERSION: &str = "2022-08-01";
const DEFAULT_URL: &str = "https://api.stripe.com";
const SIGNATURE_TOLERANCE: f64 = 300.0;
const TIMEOUT: i64 = 80_000;

const OPTIONS: [(&str, &str); 12] = [
    ("apiKey", "apiKey"),
    ("apiVersion", "Stripe-Version"),
    ("api_key", "apiKey"),
    ("host", ""),
    ("idempotencyKey", "Idempotency-Key"),
    ("idempotency_key", "Idempotency-Key"),
    ("maxNetworkRetries", ""),
    ("stripeAccount", "Stripe-Account"),
    ("stripeVersion", "Stripe-Version"),
    ("stripe_account", "Stripe-Account"),
    ("stripe_version", "Stripe-Version"),
    ("timeout", "timeout"),
];

static METHODS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("methods.json")).expect("the methods are written by a script")
});

#[derive(Clone)]
pub struct Stripe {
    api_version: Arc<str>,
    secret_key: Arc<str>,
    url: Arc<str>,
}

impl fmt::Debug for Stripe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stripe").finish_non_exhaustive()
    }
}

impl Stripe {
    pub fn new(secret_key: &str) -> Self {
        Self {
            api_version: API_VERSION.into(),
            secret_key: secret_key.into(),
            url: DEFAULT_URL.into(),
        }
    }

    pub fn api_version(mut self, api_version: &str) -> Self {
        self.api_version = api_version.into();
        self
    }

    pub fn url(mut self, url: &str) -> Self {
        self.url = url.trim_end_matches('/').into();
        self
    }

    pub fn has_method(method: &str) -> bool {
        METHODS.contains_key(method)
    }

    pub async fn call(&self, method: &str, args: impl Into<Vec<Value>>) -> Result<Value> {
        let Some(&route) = METHODS.get(method) else {
            return Err(failed(format!(
                "The provided Stripe method of '{method}' is not a part of the Stripe API."
            )));
        };
        let request = self.request(method, route, args.into())?;
        let answer = fetch(request).await.map_err(|error| {
            let is_timeout = error.message.ends_with("did not answer in time");
            failed(if is_timeout {
                "Request aborted due to timeout being reached"
            } else {
                "An error occurred with our connection to Stripe."
            })
            .with_data(json!({ "type": "connection_error", "message": error.message }))
        })?;
        let Ok(answer) = answer.json() else {
            return Err(failed("Invalid JSON received from the Stripe API"));
        };
        match answer.get("error") {
            None | Some(Value::Null) => Ok(answer),
            Some(Value::String(kind)) => {
                let message = answer.get("error_description").to_text();
                Err(failed(&message).with_data(json!({ "type": kind, "message": message })))
            }
            Some(error) => Err(failed(error.get("message").to_text()).with_data(error.clone())),
        }
    }

    fn request(&self, method: &str, route: &str, args: Vec<Value>) -> Result<Fetch> {
        let is_named_account = matches!(method, "account.retrieve" | "accounts.retrieve")
            && args.first().is_some_and(Value::is_string);
        let route = if is_named_account {
            "GET /v1/accounts/{id}"
        } else {
            route
        };
        let (verb, address) = route.split_once(' ').unwrap_or(("GET", route));
        let mut args = args.into_iter().peekable();
        let mut path = String::new();
        for part in address.split_inclusive('}') {
            let Some((before, name)) = part.trim_end_matches('}').split_once('{') else {
                path.push_str(part);
                continue;
            };
            let Some(Value::String(value)) = args.next_if(Value::is_string) else {
                let got = args.next().as_ref().map_or("undefined".into(), Js::to_text);
                return Err(failed(format!(
                    "Stripe: Argument \"{name}\" must be a string, but got: {got} \
                     (on API request to `{verb} {address}`)"
                )));
            };
            path.push_str(before);
            path.push_str(&encode_uri_component(value));
        }
        let mut args = args.filter(|arg| !arg.is_null()).peekable();
        let is_data = |arg: &Value| arg.is_object() && !is_options(arg);
        let data = args.next_if(is_data).unwrap_or_default();
        let options = args.next().unwrap_or_default();
        if args.next().is_some() {
            return Err(failed(format!(
                "Stripe: Unknown arguments (on API request to {verb} `{address}`)"
            )));
        }
        let data = form(&data);
        let url = match address.starts_with('/') {
            true => format!("{}{path}", self.url),
            false => path,
        };
        let in_address = verb != "POST" && !data.is_empty();
        let request = Fetch::new(match in_address {
            true => format!("{url}?{data}"),
            false => url,
        });
        let request = request.method(verb).timeout(TIMEOUT);
        let request = match verb {
            "POST" => request.body(data),
            _ => request,
        };
        Ok(self.with_options(request, &options))
    }

    fn with_options(&self, request: Fetch, options: &Value) -> Fetch {
        let mut key = self.secret_key.to_string();
        if let Some(own) = options.as_str() {
            key = own.into();
        }
        let mut request = request
            .set("Accept", "application/json")
            .set("Content-Type", "application/x-www-form-urlencoded")
            .set("Stripe-Version", &*self.api_version);
        for (name, header) in OPTIONS {
            let value = options.get(name).filter(|value| !value.is_null());
            let Some(value) = value else { continue };
            match header {
                "" => {}
                "apiKey" => key = value.to_text(),
                "timeout" => request = request.timeout(value),
                header => request = request.set(header, value),
            }
        }
        request.set("Authorization", format!("Bearer {key}"))
    }

    pub fn construct_event(body: &str, signature: &str, secret: &str) -> Result<Value> {
        let mut time = f64::NAN;
        let mut signatures = Vec::new();
        for item in signature.split(',') {
            match item.split_once('=') {
                Some(("t", value)) => time = parse_int(value, 10),
                Some(("v1", value)) => signatures.push(value),
                _ => {}
            }
        }
        if time.is_nan() {
            return Err(failed(
                "Unable to extract timestamp and signatures from header",
            ));
        }
        if signatures.is_empty() {
            return Err(failed("No signatures found with expected scheme"));
        }
        let expected = hmac_sha256_hex(secret, format!("{time}.{body}"));
        if !signatures.iter().any(|one| is_same(one, &expected)) {
            return Err(failed(
                "No signatures found matching the expected signature for payload. \
                 Are you passing the raw request body you received from Stripe? \
                 https://github.com/stripe/stripe-node#webhook-signing",
            ));
        }
        if (now_ms() / 1000.0).floor() - time > SIGNATURE_TOLERANCE {
            return Err(failed("Timestamp outside the tolerance zone"));
        }
        Ok(serde_json::from_str(body)?)
    }
}

fn failed(message: impl Into<String>) -> Error {
    Error::api(message, StatusCode::INTERNAL_SERVER_ERROR).with_name("Error")
}

fn is_options(arg: &Value) -> bool {
    OPTIONS.iter().any(|(name, _)| arg.get(name).is_some())
}

fn is_same(one: &str, other: &str) -> bool {
    let key = random_hex(16);
    hmac_sha256_hex(&key, one) == hmac_sha256_hex(&key, other)
}

fn form(data: &Value) -> String {
    let mut pairs = Vec::new();
    for (name, value) in data.as_object().into_iter().flatten() {
        add_pairs(encode_uri_component(name), value, &mut pairs);
    }
    pairs.join("&")
}

fn add_pairs(name: String, value: &Value, pairs: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                let name = format!("{name}[{}]", encode_uri_component(key));
                add_pairs(name, value, pairs);
            }
        }
        Value::Array(items) => {
            for (at, value) in items.iter().enumerate() {
                add_pairs(format!("{name}[{at}]"), value, pairs);
            }
        }
        Value::Null => pairs.push(format!("{name}=")),
        value => pairs.push(format!("{name}={}", encode_uri_component(value))),
    }
}

pub(super) fn synced(data: &Document, fields: impl Iterator<Item = (String, String)>) -> Document {
    let mut result = Document::new();
    for (from, to) in fields {
        let Some(value) = data.get(&from) else {
            continue;
        };
        let mut current = &mut result;
        let mut keys = str::split(&to, '.').peekable();
        while let Some(key) = keys.next() {
            if keys.peek().is_none() {
                current.insert(key.into(), value.clone());
                break;
            }
            let next = current.entry(key).or_insert_with(|| json!({}));
            if !next.is_object() {
                *next = json!({});
            }
            let Value::Object(next) = next else { break };
            current = next;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn nested_values_become_names_with_brackets() {
        let data = json!({
            "address": { "city": "Zürich" },
            "expand": ["data.customer", "total"],
            "limit": 2,
            "name": null,
        });
        assert_eq!(
            form(&data),
            "address[city]=Z%C3%BCrich&expand[0]=data.customer&expand[1]=total&limit=2&name="
        );
    }

    #[test]
    fn an_event_needs_a_fresh_and_right_signature() {
        let body = r#"{"id":"evt_1"}"#;
        let sign = |time: f64, secret: &str| {
            let signature = hmac_sha256_hex(secret, format!("{time}.{body}"));
            format!("t={time},v1=00,v1={signature},v0=1")
        };
        let read = |header: &str| Stripe::construct_event(body, header, "whsec_1");
        let now = (now_ms() / 1000.0).floor();
        assert_eq!(read(&sign(now, "whsec_1")).unwrap()["id"], "evt_1");
        let problem = |header: &str| read(header).unwrap_err().message.clone();
        assert!(problem(&sign(now, "other")).starts_with("No signatures found matching"));
        assert_eq!(
            problem(&sign(now - 400.0, "whsec_1")),
            "Timestamp outside the tolerance zone"
        );
        assert_eq!(problem("t=1"), "No signatures found with expected scheme");
        assert_eq!(
            problem("v1=1"),
            "Unable to extract timestamp and signatures from header"
        );
    }

    #[test]
    fn fields_are_matched_by_name_and_nested_by_path() {
        let data = document! { "default_price": "price_1", "name": "Shoe" };
        let fields = [
            ("name", "name"),
            ("default_price", "price.stripePriceID"),
            ("missing", "price.other"),
        ];
        let fields = fields.map(|(from, to)| (from.into(), to.into()));
        let expected = json!({ "name": "Shoe", "price": { "stripePriceID": "price_1" } });
        assert_eq!(Value::Object(synced(&data, fields.into_iter())), expected);
    }
}
