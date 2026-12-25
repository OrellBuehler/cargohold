use cargohold_contracts::{Document, Locale, Req, Value, document};

pub(crate) fn restored_statuses(is_draft: bool, status: Option<&Value>) -> Vec<Document> {
    if is_draft {
        return vec![document! { "_status": "draft" }];
    }
    let mut statuses: Vec<_> = match status {
        Some(Value::String(status)) => vec![written(status)],
        Some(Value::Object(statuses)) => statuses
            .values()
            .map(|status| written(status.as_str().unwrap_or_default()))
            .collect(),
        _ => Vec::new(),
    };
    let first = statuses.first().copied();
    statuses.retain(|status| Some(*status) != first);
    statuses.truncate(1);
    match first {
        Some(first) => [first]
            .into_iter()
            .chain(statuses)
            .map(|status| document! { "_status": status })
            .collect(),
        None => vec![Document::new()],
    }
}

fn written(status: &str) -> &'static str {
    if status == "published" {
        "published"
    } else {
        "draft"
    }
}

pub(crate) fn validation_request(req: &Req) -> Req {
    let localization = req.cms.config.localization.as_ref();
    let default = localization.map(|localization| localization.default_locale.as_str());
    let locale = default.map(Locale::from).or_else(|| req.locale.clone());
    req.with(|parts| {
        parts.locale = locale;
        parts.fallback_locale = None;
    })
}
