use oxc::ast::AstKind;
use serde_json::Value;

use crate::{
    graph::{Graph, Item, NodeIndex},
    project::Project,
    translate::is_whole,
};

const CHECKED_BY_CODE: &[&str] = &[
    "base64",
    "base64url",
    "cidrv6",
    "credit_card",
    "iban",
    "ipv6",
    "jwt",
];

pub fn schema_of(graph: &Graph, index: NodeIndex) -> Option<&Value> {
    graph.nodes[index].schema.as_ref()
}

pub fn problem(project: &Project<'_>, graph: &Graph, schema: &Value) -> Option<String> {
    if graph.holds_environment(&graph.json(schema)) {
        return Some("reads the environment in a schema of zod".into());
    }
    problem_of(project, graph, schema)
}

fn function_of<'a>(
    project: &Project<'a>,
    graph: &Graph,
    function: &Value,
) -> Option<(bool, usize)> {
    let Item::Node(_, node) = graph.item(function) else {
        return None;
    };
    match project.kind(node.site?) {
        AstKind::ArrowFunctionExpression(own) => Some((own.r#async, own.params.items.len())),
        AstKind::Function(own) => Some((own.r#async, own.params.items.len())),
        _ => None,
    }
}

pub fn has_context(project: &Project<'_>, graph: &Graph, owner: &Value, key: &str) -> bool {
    let function = graph.get(owner, key);
    let function = function.and_then(|function| function_of(project, graph, function));
    function.is_some_and(|(_, parameters)| parameters > 1)
}

fn waits(project: &Project<'_>, graph: &Graph, owner: &Value) -> bool {
    let mut functions = ["change", "pushes", "refines", "test"]
        .iter()
        .filter_map(|key| function_of(project, graph, graph.get(owner, key)?));
    functions.any(|(is_async, _)| is_async)
}

fn problem_of(project: &Project<'_>, graph: &Graph, schema: &Value) -> Option<String> {
    let form = graph.text(schema, "form").unwrap_or("schema");
    let unusual = || Some(format!("checks with an unusual `{form}` of zod"));
    let inner = |keys: &[&str]| {
        keys.iter()
            .filter_map(|key| graph.get(schema, key))
            .find_map(|inner| problem_of(project, graph, inner))
    };
    let all = |key: &str| {
        let items = graph.get(schema, key).and_then(|items| graph.array(items));
        items
            .unwrap_or_default()
            .iter()
            .find_map(|item| problem_of(project, graph, item))
    };
    if changes(graph, schema, "message") {
        return Some("computes a message of zod".into());
    }
    let own = match form {
        "any" | "boolean" | "custom" | "date" | "never" | "null" | "number" | "string"
        | "undefined" | "unknown" | "void" => None,
        "array" => inner(&["item"]),
        "catch" | "default" | "prefault" => {
            let other = graph.get(schema, "other");
            let is_known = other.is_some_and(|other| {
                let value = graph.get(other, "value");
                value.is_some_and(|value| graph.plain(value, 0).is_some())
                    || form == "catch" && graph.get(other, "missing").is_some()
            });
            match is_known {
                true => inner(&["inner"]),
                false => Some("computes a default of zod".into()),
            }
        }
        "enum" | "literal" => {
            let values = graph.get(schema, "values");
            let values = values.and_then(|values| graph.plain(values, 0));
            match values {
                Some(_) => None,
                None => unusual(),
            }
        }
        "intersection" => inner(&["left", "right"]),
        "lazy" | "nonoptional" | "nullable" | "optional" | "readonly" => inner(&["inner"]),
        "recursive" => {
            let to = graph.get(schema, "to").and_then(|to| index_of(graph, to));
            match to.and_then(|to| schema_of(graph, to)) {
                Some(to) if holds_date(project, graph, to) => {
                    Some("checks dates in a schema that holds itself".into())
                }
                Some(_) => None,
                None => unusual(),
            }
        }
        "object" => inner(&["others"]).or_else(|| {
            let parts = graph.get(schema, "parts")?;
            let mut parts = graph.array(parts)?.iter();
            parts.find_map(|part| problem_of(project, graph, graph.array(part)?.get(1)?))
        }),
        "pipe" => {
            let part = |key: &str| graph.get(schema, key).unwrap_or(&Value::Null);
            let (first, next) = (part("inner"), part("next"));
            if waits(project, graph, first) || waits(project, graph, next) {
                return Some("changes a value with a function that waits".into());
            }
            let unclear = [first, next]
                .iter()
                .any(|part| is_change(graph, part) && date_change(project, graph, part).is_none());
            if unclear {
                return Some("changes a value to a date or something else".into());
            }
            if holds_date(project, graph, first) && holds_strict_date(graph, next) {
                return Some("turns a value into a date before zod checks it".into());
            }
            let checked = [first, next].into_iter();
            checked
                .filter(|part| !is_change(graph, part))
                .find_map(|part| problem_of(project, graph, part))
        }
        "record" if graph.text(schema, "mode") == Some("loose") => unusual(),
        "record" => inner(&["key", "value"]),
        "tuple" => all("items").or_else(|| inner(&["rest"])),
        "union" if graph.get(schema, "fallback").is_some() => unusual(),
        "union" => all("options"),
        "zod 3" => Some("uses zod 3, move the app to zod 4 first".into()),
        _ => unusual(),
    };
    own.or_else(|| {
        let checks = graph.get(schema, "checks");
        let checks = checks.and_then(|checks| graph.array(checks));
        checks
            .unwrap_or_default()
            .iter()
            .find_map(|check| match waits(project, graph, check) {
                true => Some("checks with a function that waits".into()),
                false
                    if graph.get(check, "pushes").is_some()
                        && holds_date(project, graph, schema) =>
                {
                    Some("checks dates with a function that adds issues".into())
                }
                false => check_problem(graph, check),
            })
    })
}

fn is_change(graph: &Graph, schema: &Value) -> bool {
    graph.text(schema, "form") == Some("transform")
}

fn date_change(project: &Project<'_>, graph: &Graph, schema: &Value) -> Option<bool> {
    let text = match graph.get(schema, "change").map(|change| graph.item(change)) {
        Some(Item::Node(_, node)) => node.site.map_or("", |site| project.text(site)),
        _ => "",
    };
    let result = text.rsplit("=>").next().unwrap_or_default().trim();
    let created = result.strip_prefix("new Date(");
    let created = created.and_then(|rest| rest.strip_suffix(')'));
    let ends = [".toISOString()", ".getTime()", ".getFullYear()"];
    match created {
        Some(inner) if is_whole(inner) => Some(true),
        _ if !text.contains("Date") => Some(false),
        _ => ends
            .iter()
            .any(|end| result.ends_with(end))
            .then_some(false),
    }
}

fn changes(graph: &Graph, value: &Value, key: &str) -> bool {
    graph
        .get(value, key)
        .is_some_and(|value| graph.get(value, "changes").is_some())
}

fn check_problem(graph: &Graph, check: &Value) -> Option<String> {
    let rule = graph.text(check, "rule").unwrap_or("check");
    let has = |key: &str| graph.get(check, key).is_some();
    if changes(graph, check, "message") {
        return Some("computes a message of zod".into());
    }
    let is_known = match rule {
        "custom" if !has("test") => has("refines") || has("pushes"),
        "custom" => {
            let path = graph.get(check, "path");
            let path = path.and_then(|path| graph.plain(path, 0));
            let is_plain = path.is_none_or(|path| {
                path.as_array()
                    .is_some_and(|path| path.iter().all(Value::is_string))
            });
            is_plain && !has("when") && !has("params")
        }
        "greater_than" | "less_than" if graph.get(check, "changes") == Some(&Value::Bool(true)) => {
            return Some("compares with the time when the app starts".into());
        }
        "greater_than" | "length_equals" | "less_than" | "max_length" | "min_length"
        | "multiple_of" => graph.get(check, "limit").is_some_and(Value::is_number),
        "number_format" => graph.text(check, "format") == Some("safeint"),
        "overwrite" => has("change"),
        "string_format" => match graph.text(check, "format").unwrap_or_default() {
            "includes" | "starts_with" | "ends_with" => has("part"),
            "url" => !has("normalizes"),
            format => !has("test") && has("pattern") && !CHECKED_BY_CODE.contains(&format),
        },
        _ => false,
    };
    (!is_known).then(|| match graph.text(check, "format") {
        Some(format) => format!("checks the format `{format}` of zod"),
        None => format!("checks with the unusual rule `{rule}` of zod"),
    })
}

pub fn is_date(project: &Project<'_>, graph: &Graph, schema: &Value) -> bool {
    let part = |key: &str| {
        let part = graph.get(schema, key);
        part.is_some_and(|part| is_date(project, graph, part))
    };
    match graph.text(schema, "form") {
        Some("date") => true,
        Some(
            "catch" | "default" | "lazy" | "nonoptional" | "nullable" | "optional" | "prefault"
            | "readonly",
        ) => part("inner"),
        Some("pipe") => part("next"),
        Some("transform") => date_change(project, graph, schema) == Some(true),
        _ => false,
    }
}

pub fn can_be_missing(graph: &Graph, schema: &Value) -> bool {
    match graph.text(schema, "form") {
        Some("nullable" | "optional") => true,
        Some("catch" | "default" | "lazy" | "prefault" | "readonly") => {
            let inner = graph.get(schema, "inner");
            inner.is_some_and(|inner| can_be_missing(graph, inner))
        }
        _ => false,
    }
}

pub fn holds_date(project: &Project<'_>, graph: &Graph, schema: &Value) -> bool {
    is_date(project, graph, schema)
        || parts(graph, schema, &["inner", "next"])
            .into_iter()
            .any(|part| holds_date(project, graph, part))
}

pub fn holds_strict_date(graph: &Graph, schema: &Value) -> bool {
    let is_strict = graph.get(schema, "coerced").is_none();
    graph.text(schema, "form") == Some("date") && is_strict
        || parts(graph, schema, &["inner"])
            .into_iter()
            .any(|part| holds_strict_date(graph, part))
}

fn parts<'g>(graph: &'g Graph, schema: &'g Value, own: &[&str]) -> Vec<&'g Value> {
    let keys = ["item", "left", "others", "rest", "right", "value"];
    let mut found: Vec<&Value> = own
        .iter()
        .chain(&keys)
        .filter_map(|key| graph.get(schema, key))
        .collect();
    for key in ["items", "options"] {
        let list = graph.get(schema, key).and_then(|list| graph.array(list));
        found.extend(list.unwrap_or_default());
    }
    let named = graph.get(schema, "parts");
    let named = named.and_then(|parts| graph.array(parts));
    let named = named.unwrap_or_default().iter();
    found.extend(named.filter_map(|part| graph.array(part)?.get(1)));
    found
}

pub fn is_changed(graph: &Graph, schema: &Value) -> bool {
    let part = |key: &str| {
        let part = graph.get(schema, key);
        part.is_some_and(|part| is_changed(graph, part))
    };
    match graph.text(schema, "form") {
        Some(
            "catch" | "default" | "lazy" | "nonoptional" | "nullable" | "optional" | "prefault"
            | "readonly",
        ) => part("inner"),
        Some("pipe") => part("next"),
        Some("transform") => true,
        _ => false,
    }
}

pub fn part_of<'g>(graph: &'g Graph, schema: &'g Value, key: &str) -> Option<&'g Value> {
    match graph.text(schema, "form")? {
        "object" => {
            let parts = graph.array(graph.get(schema, "parts")?)?;
            let part = parts.iter().filter_map(|part| graph.array(part));
            part.filter(|part| part.first().is_some_and(|own| own == key))
                .find_map(|part| part.get(1))
        }
        "catch" | "default" | "lazy" | "nonoptional" | "nullable" | "optional" | "prefault"
        | "readonly" => part_of(graph, graph.get(schema, "inner")?, key),
        "pipe" => part_of(graph, graph.get(schema, "next")?, key),
        _ => None,
    }
}

pub fn keys<'g>(graph: &'g Graph, schema: &'g Value) -> Vec<&'g str> {
    let inner = ["inner", "left", "next", "right"].iter();
    let inner = inner.filter_map(|key| graph.get(schema, key));
    let mut found: Vec<&str> = inner.flat_map(|part| keys(graph, part)).collect();
    let parts = graph.get(schema, "parts");
    let parts = parts.and_then(|parts| graph.array(parts));
    let parts = parts.unwrap_or_default().iter();
    found.extend(parts.filter_map(|part| graph.array(part)?.first()?.as_str()));
    found
}

pub fn index_of(graph: &Graph, value: &Value) -> Option<NodeIndex> {
    match graph.item(value) {
        Item::Node(index, _) => Some(index),
        _ => None,
    }
}
