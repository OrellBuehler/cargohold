use cargohold_contracts::{Value, js_number, json};
use url::Url;

use super::{
    Issues, Refine, Schema, Test,
    forms::Form,
    issue::{Issue, Message, Outcome},
};
use crate::{Js, Pattern, View, is_space, time_of};

const SAFE: f64 = 9_007_199_254_740_991.0;
const SAFE_NOTE: &str = "Integers must be within the safe integer range.";

#[derive(Clone)]
pub struct Check {
    pub rule: Rule,
    pub message: Option<Message>,
    pub aborts: bool,
}

#[derive(Clone)]
pub enum Rule {
    Above(f64, bool),
    Below(f64, bool),
    Custom {
        test: Test,
        path: Vec<Value>,
    },
    EndsWith(String),
    Format(String, &'static Pattern),
    Includes(String),
    Length(usize),
    LowerCase,
    MaxLength(usize),
    MinLength(usize),
    MultipleOf(f64),
    Refine(Refine),
    StartsWith(String),
    Trim,
    UpperCase,
    Url {
        host: Option<&'static Pattern>,
        protocol: Option<&'static Pattern>,
    },
    Whole,
}

impl Check {
    pub fn new(rule: Rule) -> Self {
        Self {
            rule,
            message: None,
            aborts: false,
        }
    }

    fn is_about_length(&self) -> bool {
        matches!(
            self.rule,
            Rule::Length(_) | Rule::MaxLength(_) | Rule::MinLength(_)
        )
    }
}

fn length_of(value: &Option<Value>) -> Option<usize> {
    match value.view() {
        View::Array(items) => Some(items.len()),
        View::Text(text) => Some(text.chars().count()),
        _ => None,
    }
}

fn remainder(value: f64, step: f64) -> f64 {
    let ratio = value / step;
    let rounded = (ratio + 0.5).floor();
    match (ratio - rounded).abs() < 4.0 * f64::EPSILON * ratio.abs().max(1.0) {
        true => 0.0,
        false => ratio - rounded,
    }
}

impl Schema {
    pub(super) fn is_too_long(&self, value: &Option<Value>) -> Option<&Check> {
        let Form::List(_) = self.form else {
            return None;
        };
        let length = value.list()?.len();
        self.checks
            .iter()
            .take_while(|check| check.is_about_length())
            .find(|check| match check.rule {
                Rule::Length(limit) | Rule::MaxLength(limit) => length > limit,
                _ => false,
            })
    }

    pub(super) fn checked(&self, mut outcome: Outcome) -> Outcome {
        let mut is_aborted = outcome.is_aborted_since(0);
        for check in &self.checks {
            let is_skipped = match check.is_about_length() {
                true => outcome.is_aborted_for_good() || length_of(&outcome.value).is_none(),
                false => is_aborted,
            };
            if is_skipped {
                continue;
            }
            let start = outcome.issues.len();
            self.apply(check, &mut outcome);
            if outcome.issues.len() > start {
                is_aborted = is_aborted || outcome.is_aborted_since(start);
            }
        }
        outcome
    }

    pub(super) fn apply(&self, check: &Check, outcome: &mut Outcome) {
        if let Rule::Refine(refine) = &check.rule {
            let mut issues = Issues::default();
            refine(outcome.value.as_ref(), &mut issues);
            for issue in issues.0 {
                let issue = Issue::given(issue, Some(!check.aborts));
                let issue = self.issue(issue, check.message.as_ref(), outcome.value.as_ref());
                outcome.issues.push(issue);
            }
            return;
        }
        for issue in self.issues(check, outcome) {
            let goes_on = issue.goes_on.unwrap_or(!check.aborts);
            let issue = self.issue(issue, check.message.as_ref(), outcome.value.as_ref());
            outcome.issues.push(issue.going_on(goes_on));
        }
    }

    fn issues(&self, check: &Check, outcome: &mut Outcome) -> Vec<Issue> {
        let value = &outcome.value;
        let text = || value.to_text();
        let format = |name: &str, key: &str, own: &str| {
            Issue::new(json!({
                "origin": "string",
                "code": "invalid_format",
                "format": name,
                key: own,
            }))
        };
        let is_date = matches!(self.form, Form::Date { .. });
        let origin = if is_date { "date" } else { "number" };
        let amount = || match is_date {
            true => time_of(value),
            false => value.to_number(),
        };
        let sizes = || {
            let origin = if value.is_array() { "array" } else { "string" };
            (origin, length_of(value).unwrap_or_default())
        };
        let wrong = match &check.rule {
            Rule::Above(limit, includes) => {
                let is_right = amount() > *limit || *includes && amount() == *limit;
                (!is_right).then(|| {
                    Issue::new(json!({
                        "origin": origin,
                        "code": "too_small",
                        "minimum": js_number(*limit),
                        "inclusive": includes,
                    }))
                })
            }
            Rule::Below(limit, includes) => {
                let is_right = amount() < *limit || *includes && amount() == *limit;
                (!is_right).then(|| {
                    Issue::new(json!({
                        "origin": origin,
                        "code": "too_big",
                        "maximum": js_number(*limit),
                        "inclusive": includes,
                    }))
                })
            }
            Rule::Custom { test, path } => (!test(value.as_ref()))
                .then(|| Issue::new(json!({ "code": "custom" })).at(path.clone())),
            Rule::EndsWith(end) => (!text().as_str().ends_with(end.as_str()))
                .then(|| format("ends_with", "suffix", end)),
            Rule::Format(name, pattern) => {
                (!pattern.test(value)).then(|| format(name, "pattern", &pattern.to_string()))
            }
            Rule::Includes(part) => {
                (!text().contains(part.as_str())).then(|| format("includes", "includes", part))
            }
            Rule::Length(limit) => {
                let (origin, length) = sizes();
                (length != *limit).then(|| {
                    let (code, key) = match length > *limit {
                        true => ("too_big", "maximum"),
                        false => ("too_small", "minimum"),
                    };
                    Issue::new(json!({
                        "origin": origin,
                        "code": code,
                        key: limit,
                        "inclusive": true,
                        "exact": true,
                    }))
                })
            }
            Rule::LowerCase => {
                outcome.value = Some(text().to_lowercase().into());
                None
            }
            Rule::MaxLength(limit) => {
                let (origin, length) = sizes();
                (length > *limit).then(|| {
                    Issue::new(json!({
                        "origin": origin,
                        "code": "too_big",
                        "maximum": limit,
                        "inclusive": true,
                    }))
                })
            }
            Rule::MinLength(limit) => {
                let (origin, length) = sizes();
                (length < *limit).then(|| {
                    Issue::new(json!({
                        "origin": origin,
                        "code": "too_small",
                        "minimum": limit,
                        "inclusive": true,
                    }))
                })
            }
            Rule::MultipleOf(step) => (remainder(value.to_number(), *step) != 0.0).then(|| {
                Issue::new(json!({
                    "origin": "number",
                    "code": "not_multiple_of",
                    "divisor": js_number(*step),
                }))
            }),
            Rule::Refine(_) => None,
            Rule::StartsWith(start) => (!text().as_str().starts_with(start.as_str()))
                .then(|| format("starts_with", "prefix", start)),
            Rule::Trim => {
                outcome.value = Some(text().trim_matches(is_space).into());
                None
            }
            Rule::UpperCase => {
                outcome.value = Some(text().to_uppercase().into());
                None
            }
            Rule::Url { host, protocol } => {
                let (text, issues) = address(&text(), *host, *protocol);
                if let Some(text) = text {
                    outcome.value = Some(text.into());
                }
                return issues;
            }
            Rule::Whole => whole(value.to_number()),
        };
        wrong.into_iter().collect()
    }
}

fn whole(number: f64) -> Option<Issue> {
    if number.fract() != 0.0 {
        let issue = json!({ "expected": "int", "format": "safeint", "code": "invalid_type" });
        return Some(Issue::new(issue).going_on(false));
    }
    let (code, key, limit) = match number {
        _ if number > SAFE => ("too_big", "maximum", SAFE),
        _ if number < -SAFE => ("too_small", "minimum", -SAFE),
        _ => return None,
    };
    Some(Issue::new(json!({
        "code": code,
        key: js_number(limit),
        "note": SAFE_NOTE,
        "origin": "int",
        "inclusive": true,
    })))
}

fn address(
    text: &str,
    host: Option<&Pattern>,
    protocol: Option<&Pattern>,
) -> (Option<String>, Vec<Issue>) {
    let trimmed = text.trim_matches(is_space);
    let wrong = |note: Option<&str>, pattern: Option<&Pattern>| {
        let mut issue = json!({ "code": "invalid_format", "format": "url" });
        if let Some(note) = note {
            issue["note"] = note.into();
        }
        if let Some(pattern) = pattern {
            issue["pattern"] = pattern.source().into();
        }
        Issue::new(issue)
    };
    let is_web = protocol.is_some_and(|protocol| protocol.source() == "^https?$");
    let start = trimmed.to_ascii_lowercase();
    if is_web
        && !["http://", "https://"]
            .iter()
            .any(|own| start.starts_with(own))
    {
        return (None, vec![wrong(Some("Invalid URL format"), None)]);
    }
    let Ok(url) = Url::parse(trimmed) else {
        return (None, vec![wrong(None, None)]);
    };
    let mut issues = Vec::new();
    if let Some(host) = host
        && !host.test(url.host_str().unwrap_or_default())
    {
        issues.push(wrong(Some("Invalid hostname"), Some(host)));
    }
    if let Some(protocol) = protocol
        && !protocol.test(url.scheme())
    {
        issues.push(wrong(Some("Invalid protocol"), Some(protocol)));
    }
    (Some(trimmed.replace(['\t', '\n', '\r'], "")), issues)
}
