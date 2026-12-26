use cargohold_js::zod;
use serde_json::Value;

use super::{Emitter, FilterKind, ModuleId, Scope, reference};
use crate::{
    graph::{Item, NodeKind},
    project::{FileId, Site},
    rust::{json, quote},
    schemas::{has_context, index_of},
    shapes::{
        SCHEMA_CHANGE, SCHEMA_CHANGE_WITH, SCHEMA_MESSAGE, SCHEMA_REFINE, SCHEMA_TEST, Signature,
    },
    translate::{Constant, pattern_code},
};

fn number(value: &Value) -> String {
    match value.as_i64().and_then(|value| i32::try_from(value).ok()) {
        Some(number) => number.to_string(),
        None => format!("{:?}", value.as_f64().unwrap_or_default()),
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::Bool(value) => value.to_string(),
        Value::String(text) => quote(text),
        Value::Number(_) => number(value),
        value => format!("json!({})", json(value)),
    }
}

fn join(codes: impl Iterator<Item = String>) -> String {
    codes.collect::<Vec<_>>().join(", ")
}

impl<'e> Emitter<'e, '_> {
    pub(super) fn schema_name(
        &self,
        constant: &Constant,
        value: &Value,
    ) -> Option<(String, u32, FileId)> {
        if constant.symbol.is_some() {
            return None;
        }
        let mut inline = self.graph.schemas.iter();
        let Some((site, _)) = inline.find(|(_, own)| own == value) else {
            return self.part_name(value);
        };
        let Site { file, span, .. } = self.project.sites[*site];
        let name = self.project.binding(*site).map(|binding| binding.name);
        Some((name.unwrap_or_else(|| "schema".into()), span.start, file))
    }

    fn part_name(&self, value: &Value) -> Option<(String, u32, FileId)> {
        self.graph.nodes.iter().find_map(|node| {
            let NodeKind::Object { properties } = &node.kind else {
                return None;
            };
            let (key, _) = properties.iter().find(|(_, part)| part == value)?;
            let Site { file, span, .. } = self.project.sites[node.site?];
            let name = self.project.binding(node.site?)?.name;
            Some((format!("{name}_{key}"), span.start, file))
        })
    }

    pub(super) fn schema(
        &mut self,
        module: ModuleId,
        at: u32,
        name: &str,
        schema: &'e Value,
    ) -> String {
        let scope = Scope {
            module,
            at,
            entity: None,
            field: None,
            job: None,
            filter: FilterKind::Relation,
        };
        self.schema_code(&scope, name, schema)
    }

    fn schema_code(&mut self, scope: &Scope, name: &str, schema: &'e Value) -> String {
        let graph = self.graph;
        let form = graph.text(schema, "form").unwrap_or_default();
        let form_of = |key: &str| {
            let part = graph.get(schema, key);
            part.and_then(|part| graph.text(part, "form"))
        };
        let values = || {
            let values = graph.get(schema, "values").map(|values| graph.json(values));
            match values {
                Some(Value::Array(values)) => values,
                _ => Vec::new(),
            }
        };
        let mut code = match form {
            "array" => format!(
                "zod::array({})",
                self.schema_part(scope, name, schema, "item")
            ),
            "catch" | "default" | "prefault" => {
                let inner = self.schema_part(scope, name, schema, "inner");
                let other = graph.get(schema, "other");
                let other = other.and_then(|other| graph.get(other, "value"));
                match other {
                    Some(other) => format!("{inner}.{form}({})", plain(&graph.json(other))),
                    None => format!("{inner}.catch_missing()"),
                }
            }
            "enum" | "literal" => {
                let values = values();
                let is_text = values.iter().all(Value::is_string);
                let codes = values.iter().map(|value| match is_text {
                    true => plain(value),
                    false => format!("json!({})", json(value)),
                });
                match values.as_slice() {
                    [only] => format!("zod::literal({})", plain(only)),
                    _ => format!("zod::one_of([{}])", join(codes)),
                }
            }
            "intersection" => {
                let left = self.schema_part(scope, name, schema, "left");
                let right = self.schema_part(scope, name, schema, "right");
                format!("zod::intersection({left}, {right})")
            }
            "nonoptional" | "nullable" | "optional" => {
                let inner = self.schema_part(scope, name, schema, "inner");
                format!("{inner}.{form}()")
            }
            "lazy" | "readonly" => self.schema_part(scope, name, schema, "inner"),
            "recursive" => format!("zod::lazy({})", self.recursive_schema(scope, schema)),
            "object" => {
                let parts = graph
                    .get(schema, "parts")
                    .and_then(|parts| graph.array(parts));
                let mut codes = Vec::new();
                for part in parts.unwrap_or_default() {
                    if let Some([key, part]) = graph.array(part) {
                        let key = key.as_str().unwrap_or_default();
                        let own = self.schema_code(scope, &format!("{name}_{key}"), part);
                        codes.push(format!("({}, {own})", quote(key)));
                    }
                }
                let others = match form_of("others") {
                    None => String::new(),
                    Some("never") => ".strict()".into(),
                    Some("any" | "unknown") => ".loose()".into(),
                    Some(_) => {
                        let others = self.schema_part(scope, name, schema, "others");
                        format!(".catchall({others})")
                    }
                };
                format!("zod::object([{}]){others}", codes.join(", "))
            }
            "pipe" => match (form_of("inner"), form_of("next")) {
                (Some("transform"), _) => {
                    let (end, change) = self.schema_change(scope, name, schema, "inner", None);
                    let next = self.schema_part(scope, name, schema, "next");
                    format!("zod::preprocess{end}({change}, {next})")
                }
                (_, Some("transform")) => {
                    let inner = self.schema_part(scope, name, schema, "inner");
                    let given = graph.get(schema, "inner");
                    let (end, change) = self.schema_change(scope, name, schema, "next", given);
                    format!("{inner}.transform{end}({change})")
                }
                _ => {
                    let inner = self.schema_part(scope, name, schema, "inner");
                    let next = self.schema_part(scope, name, schema, "next");
                    format!("{inner}.pipe({next})")
                }
            },
            "record" => {
                let function = match graph.get(schema, "partial") {
                    Some(Value::Bool(true)) => "partial_record",
                    _ => "record",
                };
                let key = self.schema_part(scope, name, schema, "key");
                let value = self.schema_part(scope, name, schema, "value");
                format!("zod::{function}({key}, {value})")
            }
            "tuple" => {
                let items = self.schema_parts(scope, name, schema, "items");
                let rest = match graph.get(schema, "rest") {
                    Some(rest) => format!(".rest({})", self.schema_code(scope, name, rest)),
                    None => String::new(),
                };
                format!("zod::tuple([{items}]){rest}")
            }
            "union" => {
                let options = self.schema_parts(scope, name, schema, "options");
                match graph.text(schema, "discriminator") {
                    Some(key) => format!("zod::discriminated_union({}, [{options}])", quote(key)),
                    None => format!("zod::union([{options}])"),
                }
            }
            "void" => "zod::undefined()".into(),
            "custom" | "unknown" => "zod::any()".into(),
            form => format!("zod::{form}()"),
        };
        if graph.get(schema, "coerced").is_some() {
            code.push_str(".coerced()");
        }
        code.push_str(&self.schema_message(scope, name, schema));
        let checks = graph.get(schema, "checks").and_then(|own| graph.array(own));
        for check in checks.unwrap_or_default() {
            code.push_str(&self.schema_check(scope, name, schema, check));
            code.push_str(&self.schema_message(scope, name, check));
            if graph.get(check, "aborts") == Some(&Value::Bool(true)) {
                code.push_str(".abort()");
            }
        }
        code
    }

    fn recursive_schema(&mut self, scope: &Scope, schema: &Value) -> String {
        let to = self.graph.get(schema, "to");
        let Some(index) = to.and_then(|to| index_of(self.graph, to)) else {
            return String::new();
        };
        let known = self.constants.iter().filter(|(own, _)| own.index == index);
        if let Some((module, name)) = known.map(|(_, place)| place).min() {
            return reference(*module, name);
        }
        let mut near = self.constants.iter();
        let near = near.find(|(_, (module, _))| *module == scope.module);
        let (module, name) = self.constant(Constant {
            index,
            file: near.map_or(0, |(own, _)| own.file),
            symbol: None,
        });
        self.keep_constants(&[(module, name.clone())], None);
        reference(module, &name)
    }

    fn schema_part(&mut self, scope: &Scope, name: &str, schema: &'e Value, key: &str) -> String {
        match self.graph.get(schema, key) {
            Some(part) => self.schema_code(scope, name, part),
            None => "zod::any()".into(),
        }
    }

    fn schema_parts(&mut self, scope: &Scope, name: &str, schema: &'e Value, key: &str) -> String {
        let parts = self.graph.get(schema, key);
        let parts = parts.and_then(|parts| self.graph.array(parts));
        let parts = parts.unwrap_or_default().iter();
        join(parts.map(|part| self.schema_code(scope, name, part)))
    }

    fn schema_change(
        &mut self,
        scope: &Scope,
        name: &str,
        schema: &'e Value,
        key: &str,
        given: Option<&'e Value>,
    ) -> (&'static str, String) {
        let Some(part) = self.graph.get(schema, key) else {
            return ("", "|_| None".into());
        };
        let (end, signature) = match has_context(self.project, self.graph, part, "change") {
            true => ("_with", &SCHEMA_CHANGE_WITH),
            false => ("", &SCHEMA_CHANGE),
        };
        let code = self.schema_function(scope, name, ("change", part), signature, given);
        (end, code)
    }

    fn schema_function(
        &mut self,
        scope: &Scope,
        name: &str,
        (key, owner): (&str, &'e Value),
        signature: &'static Signature,
        given: Option<&'e Value>,
    ) -> String {
        let function = self.graph.get(owner, key);
        if let Some(code) = function.and_then(|function| self.native(signature, function)) {
            return code;
        }
        let name = format!("{name}_{key}");
        self.checked = given;
        let code = function.and_then(|function| self.function(scope, &name, signature, function));
        self.checked = None;
        code.unwrap_or_else(|| format!("|_| {}", signature.fallback.unwrap_or_default()))
    }

    fn native(&self, signature: &Signature, function: &Value) -> Option<String> {
        let Item::Node(_, node) = self.graph.item(function) else {
            return None;
        };
        let NodeKind::Function { name, .. } = &node.kind else {
            return None;
        };
        let value = match (name.as_str(), node.site) {
            ("Boolean", None) => "value.is_truthy()",
            ("Number", None) => "value.to_number()",
            ("String", None) => "value.to_text()",
            _ => return None,
        };
        let is_change = std::ptr::eq(signature, &SCHEMA_CHANGE);
        let end = if is_change { ".to_json()" } else { "" };
        Some(format!("|value: {}| {value}{end}", signature.args))
    }

    fn schema_message(&mut self, scope: &Scope, name: &str, owner: &'e Value) -> String {
        match self.graph.get(owner, "message") {
            Some(Value::String(text)) => format!(".message({})", quote(text)),
            Some(_) => {
                let given = ("message", owner);
                let choose = self.schema_function(scope, name, given, &SCHEMA_MESSAGE, None);
                format!(".message_by({choose})")
            }
            None => String::new(),
        }
    }

    fn schema_check(
        &mut self,
        scope: &Scope,
        name: &str,
        schema: &'e Value,
        check: &'e Value,
    ) -> String {
        let graph = self.graph;
        let form = graph.text(schema, "form").unwrap_or_default();
        let rule = graph.text(check, "rule").unwrap_or_default();
        let limit = graph.get(check, "limit").cloned().unwrap_or_default();
        let includes = graph.get(check, "includes") == Some(&Value::Bool(true));
        let text = |key: &str| quote(graph.text(check, key).unwrap_or_default());
        let pattern = |key: &str| {
            let pattern = graph.get(check, key).map(|pattern| graph.json(pattern));
            pattern.and_then(|pattern| pattern_code(pattern.as_str()?))
        };
        let bound = || match form {
            "date" => {
                let date = cargohold_js::iso_date(limit.as_f64().unwrap_or_default());
                format!("time_of({})", quote(&date.unwrap_or_default()))
            }
            _ => number(&limit),
        };
        match rule {
            "custom" if graph.get(check, "test").is_none() => {
                let given = Some(schema);
                let key = match graph.get(check, "refines") {
                    Some(_) => "refines",
                    None => "pushes",
                };
                let refine = self.schema_function(scope, name, (key, check), &SCHEMA_REFINE, given);
                format!(".refine_with({refine})")
            }
            "custom" => {
                let given = Some(schema);
                let test = self.schema_function(scope, name, ("test", check), &SCHEMA_TEST, given);
                let path = graph.get(check, "path").map(|path| graph.json(path));
                let path: Vec<String> = match &path {
                    Some(Value::Array(path)) => path.iter().map(plain).collect(),
                    _ => Vec::new(),
                };
                match path.as_slice() {
                    [] => format!(".refine({test})"),
                    path => format!(".refine({test}).path([{}])", path.join(", ")),
                }
            }
            "greater_than" if includes => format!(".min({})", bound()),
            "greater_than" => format!(".gt({})", bound()),
            "less_than" if includes => format!(".max({})", bound()),
            "less_than" => format!(".lt({})", bound()),
            "length_equals" => format!(".of_length({limit})"),
            "max_length" => format!(".max({limit})"),
            "min_length" => format!(".min({limit})"),
            "multiple_of" => format!(".multiple_of({})", number(&limit)),
            "number_format" => ".int()".into(),
            "overwrite" => format!(".{}()", graph.text(check, "change").unwrap_or_default()),
            _ => match graph.text(check, "format").unwrap_or_default() {
                "ends_with" => format!(".ending_with({})", text("part")),
                "includes" => format!(".including({})", text("part")),
                "starts_with" => format!(".starting_with({})", text("part")),
                "regex" => format!(".regex({})", pattern("pattern").unwrap_or_default()),
                "url" => {
                    let part = |method: &str, key: &str| {
                        pattern(key).map_or(String::new(), |own| format!(".{method}({own})"))
                    };
                    let (host, protocol) = (part("host", "hostname"), part("protocol", "protocol"));
                    format!(".url(){host}{protocol}")
                }
                format => {
                    let own = graph.get(check, "pattern").map(|own| graph.json(own));
                    let own = own.as_ref().and_then(Value::as_str).unwrap_or_default();
                    match zod::known_format(format, own) {
                        Some(method) => format!(".{method}()"),
                        None => {
                            let pattern = pattern("pattern").unwrap_or_default();
                            format!(".format({}, {pattern})", quote(format))
                        }
                    }
                }
            },
        }
    }
}
