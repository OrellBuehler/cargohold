use cargohold_contracts::{Document, DocumentExt, Value};
use indexmap::IndexMap;
use jiff::Timestamp;

use crate::Answer;

const SESSION_KEYS: [&str; 6] = ["exp", "iat", "lockUntil", "sessions", "sid", "token"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Read,
    Write { since: Timestamp },
}

#[derive(Debug, PartialEq)]
pub struct Difference {
    pub place: String,
    pub original: String,
    pub ported: String,
}

fn short(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return "nothing".into();
    };
    let text = value.to_string();
    match text.char_indices().nth(120) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

fn is_generated_id(text: &str) -> bool {
    let is_hex = |text: &str| text.bytes().all(|byte| byte.is_ascii_hexdigit());
    let is_uuid = || {
        let lengths: Vec<_> = text.split('-').map(str::len).collect();
        lengths == [8, 4, 4, 4, 12] && text.split('-').all(is_hex)
    };
    (text.len() == 24 && is_hex(text)) || is_uuid()
}

fn is_since(text: &str, since: Timestamp) -> bool {
    text.parse::<Timestamp>().is_ok_and(|time| time >= since)
}

fn is_session_key(key: &str) -> bool {
    let name = key.rsplit('_').next().unwrap_or(key);
    SESSION_KEYS.contains(&name)
}

fn related_id(value: &Value) -> Option<String> {
    let own = value.as_object()?;
    match own.get("relationTo") {
        Some(collection) => Some(format!("{collection} {}", own.get("value")?.get("id")?)),
        None => Some(own.get("id")?.to_string()),
    }
}

fn in_order_of(original: &[Value], ported: &[Value]) -> Option<Vec<Value>> {
    let mut rest: Vec<_> = ported.iter().collect();
    let sorted = original.iter().map(|one| {
        let id = related_id(one)?;
        let index = rest
            .iter()
            .position(|other| related_id(other).as_ref() == Some(&id))?;
        Some(rest.remove(index).clone())
    });
    sorted.collect()
}

struct Comparison {
    phase: Phase,
    found: Vec<Difference>,
}

impl Comparison {
    fn is_same_text(&self, original: &str, ported: &str) -> bool {
        let Phase::Write { since } = self.phase else {
            return original == ported;
        };
        original == ported
            || (is_generated_id(original) && is_generated_id(ported))
            || (is_since(original, since) && is_since(ported, since))
    }

    fn add(&mut self, place: &str, original: Option<&Value>, ported: Option<&Value>) {
        self.found.push(Difference {
            place: place.into(),
            original: short(original),
            ported: short(ported),
        });
    }

    fn objects(&mut self, place: &str, original: &Document, ported: &Document) {
        let ids = [original, ported].map(|page| {
            let docs = page.get("docs")?.as_array()?.iter();
            let ids = docs.map(|doc| Some(doc.as_object()?.id()?.to_string()));
            Some(ids.collect::<Option<Vec<_>>>()?.join(", "))
        });
        if let [Some(one), Some(other)] = ids
            && one != other
            && self.phase == Phase::Read
        {
            self.found.push(Difference {
                place: format!("{place} documents").trim_start().into(),
                original: one,
                ported: other,
            });
            return;
        }
        let is_page = original.contains_key("docs");
        let own = ported.keys().filter(|key| !original.contains_key(*key));
        for key in original.keys().chain(own) {
            let inner = match place {
                "" => key.clone(),
                place => format!("{place}.{key}"),
            };
            match (original.get(key), ported.get(key)) {
                (Some(_), Some(_)) if is_session_key(key) => {}
                (Some(one), Some(other)) => self.values(&inner, one, other),
                (None, Some(other)) if key == "limit" && is_page && *other == 0 => {}
                (one, other) => self.add(&inner, one, other),
            }
        }
    }

    fn values(&mut self, place: &str, original: &Value, ported: &Value) {
        match (original, ported) {
            (Value::Object(one), Value::Object(other)) => self.objects(place, one, other),
            (Value::Array(one), Value::Array(other)) if one.len() == other.len() => {
                let is_loaded_by_graphql = place.starts_with("data.") && !place.ends_with(".docs");
                let sorted = is_loaded_by_graphql.then(|| in_order_of(one, other));
                let sorted = sorted.flatten();
                let other = sorted.as_ref().unwrap_or(other);
                for (index, (one, other)) in one.iter().zip(other).enumerate() {
                    self.values(&format!("{place}[{index}]"), one, other);
                }
            }
            (Value::Array(one), Value::Array(other)) => self.found.push(Difference {
                place: place.into(),
                original: format!("{} items", one.len()),
                ported: format!("{} items", other.len()),
            }),
            (Value::String(one), Value::String(other)) if self.is_same_text(one, other) => {}
            (one, other) if one == other => {}
            (one, other) => self.add(place, Some(one), Some(other)),
        }
    }
}

impl Answer {
    pub fn is_failure(&self) -> bool {
        let errors = self.body.as_ref().and_then(|body| body.get("errors"));
        let errors = errors.and_then(Value::as_array).into_iter().flatten();
        let mut statuses = errors.map(|error| &error["extensions"]["statusCode"]);
        self.status >= 500 || statuses.any(|status| *status == 500)
    }
}

pub fn compare(phase: Phase, original: &Answer, ported: &Answer) -> Vec<Difference> {
    let mut comparison = Comparison {
        phase,
        found: Vec::new(),
    };
    for (place, one, other) in [
        (
            "content type",
            original.content_type.clone(),
            ported.content_type.clone(),
        ),
        ("address", original.path.clone(), ported.path.clone()),
    ] {
        if one != other {
            comparison.found.push(Difference {
                place: format!("the {place}"),
                original: one,
                ported: other,
            });
        }
    }
    if original.status != ported.status {
        let first = |answer: &Answer| {
            let errors = answer.body.as_ref().and_then(|body| body.get("errors"));
            let message = errors.and_then(|errors| errors.get(0)?["message"].as_str());
            format!("{} {}", answer.status, message.unwrap_or_default())
        };
        return vec![Difference {
            place: "the status".into(),
            original: first(original).trim_end().into(),
            ported: first(ported).trim_end().into(),
        }];
    }
    match (&original.body, &ported.body) {
        (Some(one), Some(other)) => comparison.values("", one, other),
        (None, None) if original.bytes != ported.bytes => comparison.found.push(Difference {
            place: "the content".into(),
            original: format!("{} bytes", original.bytes.len()),
            ported: format!("{} bytes", ported.bytes.len()),
        }),
        (None, None) => {}
        (one, other) => comparison.add("the content", one.as_ref(), other.as_ref()),
    }
    comparison.found
}

pub fn without_indexes(place: &str) -> String {
    let mut parts = place.split('[');
    let mut general = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        general.push_str(part.split_once(']').map_or(part, |(_, rest)| rest));
    }
    general
}

#[derive(Debug)]
pub struct Kind {
    pub request: String,
    pub difference: Difference,
    pub count: usize,
}

#[derive(Default)]
pub struct Report {
    pub kinds: IndexMap<(String, String), Kind>,
    pub failures: IndexMap<String, usize>,
    pub ignored: usize,
    pub requests: usize,
}

impl Report {
    pub fn add(
        &mut self,
        group: &str,
        request: &str,
        only_original_fails: bool,
        found: Vec<Difference>,
        ignored: &IndexMap<String, String>,
    ) {
        self.requests += 1;
        if only_original_fails {
            *self.failures.entry(group.to_owned()).or_default() += 1;
            return;
        }
        for difference in found {
            let place = without_indexes(&difference.place);
            let line = format!("{group}: {place}");
            if ignored.keys().any(|part| line.contains(part.as_str())) {
                self.ignored += 1;
                continue;
            }
            let kind = self.kinds.entry((group.to_owned(), place));
            kind.or_insert_with(|| Kind {
                request: request.to_owned(),
                difference,
                count: 0,
            })
            .count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    fn answer(status: u16, body: Value) -> Answer {
        Answer {
            status,
            content_type: "application/json".into(),
            path: "/api/posts".into(),
            body: Some(body),
            bytes: Vec::new(),
        }
    }

    fn places(phase: Phase, original: Value, ported: Value) -> Vec<String> {
        let found = compare(phase, &answer(200, original), &answer(200, ported));
        found.into_iter().map(|one| one.place).collect()
    }

    #[test]
    fn finds_changed_missing_and_extra_values() {
        let original = json!({ "a": 1, "b": { "c": [1, 2] }, "only": true });
        let ported = json!({ "a": 2, "b": { "c": [1, 3] }, "extra": true });
        let found = places(Phase::Read, original, ported);
        assert_eq!(found, ["a", "b.c[1]", "only", "extra"]);
    }

    #[test]
    fn names_the_documents_that_are_not_on_both_pages() {
        let page = |ids: [i64; 2]| json!({ "docs": ids.map(|id| json!({ "id": id })) });
        let [one, other] = [page([1, 2]), page([1, 3])].map(|page| answer(200, page));
        let found = compare(Phase::Read, &one, &other);
        assert_eq!(found[0].original, "1, 2");
        assert_eq!(found[0].ported, "1, 3");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn an_empty_page_may_leave_out_that_it_has_no_limit() {
        let original = json!({ "docs": [], "totalDocs": 0 });
        let page = |limit: i64| json!({ "docs": [], "totalDocs": 0, "limit": limit });
        assert!(places(Phase::Read, original.clone(), page(0)).is_empty());
        assert_eq!(places(Phase::Read, original, page(10)), ["limit"]);
        let found = places(Phase::Read, json!({}), json!({ "limit": 0 }));
        assert_eq!(found, ["limit"]);
    }

    #[test]
    fn related_documents_of_graphql_may_come_in_another_order() {
        let page = |ids: [i64; 2]| {
            let tags = ids.map(|id| json!({ "id": id, "value": id }));
            json!({ "data": { "Posts": { "docs": [{ "tags": tags }] } } })
        };
        assert!(places(Phase::Read, page([1, 2]), page([2, 1])).is_empty());
        let found = places(Phase::Read, page([1, 2]), page([1, 3]));
        assert_eq!(
            found,
            [
                "data.Posts.docs[0].tags[1].id",
                "data.Posts.docs[0].tags[1].value"
            ]
        );
        let docs = |ids: [i64; 2]| json!({ "data": { "Posts": { "docs": ids.map(|id| json!({ "id": id })) } } });
        assert_eq!(places(Phase::Read, docs([1, 2]), docs([2, 1])).len(), 1);
    }

    #[test]
    fn shows_the_errors_of_different_statuses() {
        let refused = answer(403, json!({ "errors": [{ "message": "No." }] }));
        let found = compare(Phase::Read, &refused, &answer(200, json!({ "docs": [] })));
        assert_eq!(found[0].place, "the status");
        assert_eq!(found[0].original, "403 No.");
        assert_eq!(found[0].ported, "200");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn new_times_and_ids_are_equal_after_a_write() {
        let since = "2026-01-02T00:00:00Z".parse().expect("time");
        let doc = |id: &str, time: &str| json!({ "row": id, "time": time });
        let original = doc("6b2f433d9d5958311811f6aa", "2026-01-02T00:00:01.000Z");
        let ported = doc("6b2f46313391cddc43bda02c", "2026-01-02T00:00:02.000Z");
        let old = doc("6b2f46313391cddc43bda02c", "2026-01-01T00:00:00.000Z");
        let write = Phase::Write { since };
        assert!(places(write, original.clone(), ported.clone()).is_empty());
        assert_eq!(places(write, original.clone(), old), ["time"]);
        assert_eq!(places(Phase::Read, original, ported), ["row", "time"]);
    }

    #[test]
    fn sums_up_the_same_difference_and_leaves_out_ignored_ones() {
        let ignored = IndexMap::from([("GET /files: ".to_owned(), "other bytes".to_owned())]);
        let mut report = Report::default();
        let found = |place: &str| {
            vec![Difference {
                place: place.into(),
                original: "1".into(),
                ported: "2".into(),
            }]
        };
        report.add(
            "GET /posts",
            "first",
            false,
            found("docs[0].title"),
            &ignored,
        );
        report.add(
            "GET /posts",
            "second",
            false,
            found("docs[1].title"),
            &ignored,
        );
        report.add("GET /files", "third", false, found("the content"), &ignored);
        report.add("GET /access", "fourth", true, found("the status"), &ignored);
        assert_eq!(report.requests, 4);
        assert_eq!(report.ignored, 1);
        assert_eq!(report.failures["GET /access"], 1);
        assert_eq!(report.kinds.len(), 1);
        let kind = &report.kinds[&("GET /posts".to_owned(), "docs.title".to_owned())];
        assert_eq!((kind.count, kind.request.as_str()), (2, "first"));
    }
}
