use cargohold_contracts::{Document, PRINTED, Value};
use tracing::{error, info, warn};

use crate::{ErrorPart, Js, Prop, random_uuid};

const PARTS: [&str; 6] = ["contexts", "extra", "fingerprint", "level", "tags", "user"];

macro_rules! send {
    ($log:ident, $id:expr, $kind:expr, $text:expr, $context:expr) => {
        $log!(
            target: PRINTED,
            {
                "exception.type" = $kind,
                "exception.message" = $kind.map(|_| $text),
                "sentry.context" = %$context,
                "sentry.event_id" = $id,
            },
            "{}",
            $text,
        )
    };
}

fn parts_of(context: impl Js) -> Document {
    let context = context.to_json();
    let is_hint = !PARTS.iter().any(|part| context.prop(*part).is_some());
    let context = match is_hint {
        true => context.prop("captureContext").cloned(),
        false => context,
    };
    let part = |name: &str| Some((name.to_string(), context.prop(name)?.clone()));
    PARTS.into_iter().filter_map(part).collect()
}

fn send(kind: Option<&str>, text: &str, mut context: Document, level: &str) -> String {
    let id = random_uuid().replace('-', "");
    let level = match context.get("level").and_then(Value::as_str) {
        Some(own) => own.to_string(),
        None => level.into(),
    };
    context.insert("level".into(), level.as_str().into());
    let context = Value::Object(context);
    match level.as_str() {
        "error" | "fatal" => send!(error, id, kind, text, context),
        "warning" => send!(warn, id, kind, text, context),
        _ => send!(info, id, kind, text, context),
    }
    id
}

pub fn capture_exception(error: &impl ErrorPart, context: impl Js) -> String {
    let context = parts_of(context);
    let Some(error) = error.error() else {
        return send(Some("Error"), "undefined", context, "error");
    };
    let mut text = error.message.clone();
    let mut cause = error
        .source
        .as_deref()
        .map(|cause| cause as &dyn std::error::Error);
    while let Some(own) = cause {
        let message = own.to_string();
        if !text.contains(&message) {
            text = format!("{text}: {message}");
        }
        cause = own.source();
    }
    send(Some(&error.name), &text, context, "error")
}

pub fn add_breadcrumb(breadcrumb: impl Js) {
    let breadcrumb = breadcrumb.to_json().unwrap_or_default();
    let text = breadcrumb.prop("message").string().unwrap_or_default();
    info!(target: PRINTED, { "sentry.breadcrumb" = %breadcrumb }, "{text}");
}

pub fn capture_message(message: impl Js, context: impl Js) -> String {
    let message = message.to_text();
    match context.string() {
        Some(level) => send(None, &message, Document::new(), &level),
        None => send(None, &message, parts_of(context), "info"),
    }
}
