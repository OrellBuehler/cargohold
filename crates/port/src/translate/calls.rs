use oxc::ast::ast::{
    Argument, ArrowFunctionBody, BindingPattern, BindingProperty, CallExpression, Expression,
    FormalParameters, ObjectExpression, ObjectPattern, Statement,
};
use serde_json::Value;

use super::{
    Body, HashMap, HashSet, Kind, Mode, NodeKind, Output, Part, Result, Source, Stop, Term,
    Translator,
    conditions::{Condition, variant},
    part, passed, source,
    statements::branch,
    stop,
    values::{Property, bare, constant_code},
};
use crate::{graph::Item, json, project::Resolved, rust::quote};

const MAX_DEPTH: usize = 5;

impl<'a> Translator<'_, 'a> {
    pub fn call_condition(&mut self, call: &CallExpression<'a>) -> Result<Option<Condition>> {
        let first = call.arguments.first().and_then(Argument::as_expression);
        match (&call.callee, first) {
            (Expression::Identifier(name), Some(first))
                if name.name == "Boolean" && self.is_global(&call.callee) =>
            {
                return self.condition(first).map(Some);
            }
            (Expression::Identifier(_), _) => {
                let names = self.names.clone();
                return match self.inline(call)? {
                    Some(Inlined::Condition(condition)) => Ok(Some(condition)),
                    _ => {
                        self.names = names;
                        Ok(None)
                    }
                };
            }
            _ => {}
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if let Expression::Identifier(object) = callee.object.get_inner_expression()
            && self.is_global(&callee.object)
        {
            return match (object.name.as_str(), method, first) {
                ("Array", "isArray", Some(first)) => {
                    let term = self.value(first)?;
                    Ok(Some(Condition::new(format!(
                        "{}.is_array()",
                        self.reference(&term)?
                    ))))
                }
                _ => Ok(None),
            };
        }
        if method == "call"
            && self.snippet(&callee.object) == "`Object.prototype.hasOwnProperty`"
            && let [object, key] = call.arguments.as_slice()
            && let (Some(object), Some(key)) = (object.as_expression(), key.as_expression())
        {
            let object = self.value(object)?;
            let key = self.value(key)?;
            let Value::String(key) = &key.constant else {
                return stop("reads a property by a computed name");
            };
            return Ok(Some(Condition::new(format!(
                "{}.has({})",
                self.reference(&object)?,
                quote(key)
            ))));
        }
        if method == "test" {
            let object = self.value(&callee.object)?;
            return match object.kind {
                Kind::Pattern => self.tested(&object, call).map(Some),
                _ => Ok(None),
            };
        }
        if let ("some" | "every", Some(first)) = (method, first) {
            let object = self.value(&callee.object)?;
            return self.any_or_all(&object, first, method == "every").map(Some);
        }
        let (Some(first), true) = (
            first,
            matches!(method, "endsWith" | "has" | "includes" | "startsWith")
                && call.arguments.len() == 1,
        ) else {
            return Ok(None);
        };
        let object = self.value(&callee.object)?;
        let item = self.value(first)?;
        let method = match (method, object.kind) {
            ("has", Kind::Headers) => {
                let Value::String(name) = &item.constant else {
                    return stop("reads a header by a computed name");
                };
                return Ok(Some(Condition::new(format!(
                    "{}.contains_key({})",
                    object.code,
                    quote(&name.to_ascii_lowercase())
                ))));
            }
            ("has", Kind::Cookies | Kind::Query) => {
                let term = self.web_value(&object, "get", first)?;
                return Ok(term.map(|term| Condition::new(format!("{}.is_some()", term.code))));
            }
            ("has", _) => return Ok(None),
            ("includes", Kind::Constant) if object.constant.is_array() => {
                return self.one_of(&object.constant, &item).map(Some);
            }
            ("includes", _) => "includes",
            ("startsWith", _) => "starts_with",
            _ => "ends_with",
        };
        let object = self.reference(&object)?;
        let item = self.by_reference(&item)?;
        Ok(Some(Condition::new(format!("{object}.{method}({item})"))))
    }

    fn one_of(&mut self, items: &Value, item: &Term) -> Result<Condition> {
        let items = items.as_array().map(Vec::as_slice).unwrap_or_default();
        if let Kind::Enumeration(name, is_optional) = item.kind {
            let variants: Vec<String> = items
                .iter()
                .filter_map(|value| variant(name, value))
                .map(|variant| match is_optional {
                    true => format!("Some({name}::{variant})"),
                    false => format!("{name}::{variant}"),
                })
                .collect();
            return Ok(match variants.is_empty() {
                true => Condition::constant(false),
                false => {
                    Condition::new(format!("matches!({}, {})", item.code, variants.join(" | ")))
                }
            });
        }
        let own = self.reference(item)?;
        if let [only] = items {
            return Ok(Condition::new(format!("{own}.is({})", constant_code(only))));
        }
        let is_same = items.iter().all(Value::is_string);
        if !is_same {
            return stop("searches a list of different values");
        }
        let items: Vec<String> = items.iter().map(constant_code).collect();
        Ok(Condition::new(format!(
            "[{}].iter().any(|item| {own}.is(item))",
            items.join(", ")
        )))
    }

    fn any_or_all(
        &mut self,
        object: &Term,
        callback: &Expression<'a>,
        is_all: bool,
    ) -> Result<Condition> {
        if let Value::Array(items) = &object.constant {
            let mut all = Condition::constant(is_all);
            for item in items {
                let own = self.test(callback, Term::constant(item.clone()))?;
                all = match is_all {
                    true => all.and(own),
                    false => all.or(own),
                };
            }
            return Ok(all);
        }
        let name = self.name(parameter_name(callback));
        let kind = match object.kind {
            Kind::Documents => Kind::Object,
            _ => Kind::Item,
        };
        let test = self.inside_callback(|own| own.test(callback, Term::place(&*name, kind)));
        self.names.remove(&name);
        let test = test?;
        let method = if is_all { "all" } else { "any" };
        if object.kind == Kind::Documents {
            return Ok(Condition::new(format!(
                "{}.iter().{method}(|{name}| {})",
                object.code,
                test.into_code()
            )));
        }
        Ok(Condition::new(format!(
            "{}.list().is_some_and(|items| items.iter().{method}(|{name}| {}))",
            self.reference(object)?,
            test.into_code()
        )))
    }

    fn test(&mut self, callback: &Expression<'a>, item: Term) -> Result<Condition> {
        if matches!(callback, Expression::Identifier(name) if name.name == "Boolean") {
            return self.truthy(&item);
        }
        let (parameters, body) = self.callback(callback)?;
        self.bind_callback(parameters, item);
        self.condition(body)
    }

    fn callback<'e>(
        &self,
        callback: &'e Expression<'a>,
    ) -> Result<(&'e FormalParameters<'a>, &'e Expression<'a>)> {
        let Expression::ArrowFunctionExpression(arrow) = callback.get_inner_expression() else {
            return stop(format!("calls a list with {}", self.snippet(callback)));
        };
        let body = match &arrow.body {
            ArrowFunctionBody::FunctionBody(body) => match body.statements.as_slice() {
                [Statement::ReturnStatement(statement)] => statement.argument.as_ref(),
                _ => None,
            },
            body => body.as_expression(),
        };
        match (body, arrow.params.items.len()) {
            (Some(body), 0 | 1) => Ok((&arrow.params, body)),
            _ => stop(format!("calls a list with {}", self.snippet(callback))),
        }
    }

    fn bind_callback(&mut self, parameters: &FormalParameters<'a>, item: Term) {
        if let Some(parameter) = parameters.items.first() {
            self.bind(&parameter.pattern, Ok(item));
        }
    }

    pub fn inside_callback<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let is_in_callback = std::mem::replace(&mut self.is_in_callback, true);
        let result = work(self);
        self.is_in_callback = is_in_callback;
        result
    }

    fn documents(
        &mut self,
        object: &Term,
        method: &str,
        callback: &Expression<'a>,
    ) -> Result<Term> {
        let name = self.name(parameter_name(callback));
        self.names.remove(&name);
        let item = Term::place(&*name, Kind::Object);
        if method == "map" {
            if let Some(source) = self.function_at(callback)
                && (source.is_async || self.callback(callback).is_err())
            {
                return self.mapped(object, &source);
            }
            let (parameters, body) = self.callback(callback)?;
            self.bind_callback(parameters, item);
            let term = self.inside_callback(|own| own.value(body))?;
            let value = self.json_option(&term, false)?;
            return Ok(Term::new(
                format!(
                    "{}.iter().map(|{name}| {}).collect::<Value>()",
                    object.code,
                    passed(bare(&value), &name)
                ),
                Kind::Item,
            ));
        }
        let test = self
            .inside_callback(|own| own.test(callback, item))?
            .into_code();
        let test = passed(&test, &name);
        let iter = if object.is_place { "iter" } else { "into_iter" };
        Ok(match (method, object.is_place) {
            ("find", _) => Term::new(
                format!("{}.{iter}().find(|{name}| {test})", object.code),
                Kind::Optional,
            ),
            (_, true) => Term::new(
                format!(
                    "{}.iter().filter(|{name}| {test}).cloned().collect::<Vec<_>>()",
                    object.code
                ),
                Kind::Documents,
            ),
            (_, false) => Term::new(
                format!(
                    "{}.into_iter().filter(|{name}| {test}).collect::<Vec<_>>()",
                    object.code
                ),
                Kind::Documents,
            ),
        })
    }

    fn list(&mut self, object: &Term, method: &str, callback: &Expression<'a>) -> Result<Term> {
        let name = self.name(parameter_name(callback));
        self.names.remove(&name);
        let item = Term::place(&*name, Kind::Item);
        let (code, kind) = match method {
            "map" => {
                if let Some(source) = self.function_at(callback)
                    && (source.is_async || self.callback(callback).is_err())
                {
                    return self.mapped(object, &source);
                }
                let (parameters, body) = self.callback(callback)?;
                self.bind_callback(parameters, item);
                let term = self.inside_callback(|own| own.value(body))?;
                let value = self.json_option(&term, true)?;
                let value = passed(bare(&value), &name);
                (
                    format!("map(|items| items.iter().map(|{name}| {value}).collect::<Value>())"),
                    Kind::Owned,
                )
            }
            _ => {
                let test = self
                    .inside_callback(|own| own.test(callback, item))?
                    .into_code();
                let test = passed(&test, &name);
                match method {
                    "find" => (
                        format!("and_then(|items| items.iter().find(|{name}| {test}))"),
                        Kind::Json,
                    ),
                    _ => (
                        format!(
                            "map(|items| items.iter().filter(|{name}| {test}).cloned().collect::<Value>())"
                        ),
                        Kind::Owned,
                    ),
                }
            }
        };
        Ok(Term::new(
            format!("{}.list().{code}", self.reference(object)?),
            kind,
        ))
    }

    pub fn package_function(&self, expression: &Expression<'a>) -> Option<String> {
        let Expression::Identifier(identifier) = expression.get_inner_expression() else {
            return None;
        };
        let scoping = self.project.files[self.file].semantic.scoping();
        let symbol = scoping
            .get_reference(identifier.reference_id())
            .symbol_id()?;
        match self.project.resolve(self.file, symbol) {
            Resolved::Package(package, name)
                if matches!(
                    &*package,
                    "crypto" | "next/cache" | "node:crypto" | "payload"
                ) || package.starts_with("payload/") =>
            {
                Some(name)
            }
            _ => None,
        }
    }

    pub fn is_global(&self, expression: &Expression<'a>) -> bool {
        let Expression::Identifier(identifier) = expression.get_inner_expression() else {
            return false;
        };
        let scoping = self.project.files[self.file].semantic.scoping();
        scoping
            .get_reference(identifier.reference_id())
            .symbol_id()
            .is_none()
    }

    pub fn call(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        if let Some(condition) = self.call_condition(call)? {
            return Ok(super::values::boolean(condition.into_code()));
        }
        if let Some(term) = self.web_call(call)? {
            return Ok(term);
        }
        let first = call.arguments.first().and_then(Argument::as_expression);
        let unknown = |own: &Self| stop(format!("calls {}", own.snippet(&call.callee)));
        if let Expression::Identifier(name) = &call.callee {
            if self.package_function(&call.callee).as_deref() == Some("wait")
                && let Some(first) = first
            {
                let time = self.value(first)?;
                return self.sleep_for(&time);
            }
            if !self.is_global(&call.callee) {
                if self.package_function(&call.callee).as_deref() == Some("randomUUID") {
                    return Ok(Term::new("random_uuid()", Kind::Text));
                }
                if self.is_translate(&call.callee)
                    && let Some(first) = first
                {
                    let object = self.value(&call.callee)?;
                    return self.translated(&object, call, first);
                }
                if let Ok(callee) = self.value(&call.callee)
                    && callee.kind == Kind::InlineTask
                {
                    return self.run_inline_task(&callee, call);
                }
                return match self.inline(call) {
                    Ok(Some(Inlined::Value(term))) => Ok(term),
                    Ok(Some(Inlined::Condition(condition))) => {
                        Ok(super::values::boolean(condition.into_code()))
                    }
                    Ok(None) => self.own_value(call),
                    Err(stop) => Err(stop),
                };
            }
            if let Some(term) = self.global_function(name.name.as_str(), call)? {
                return Ok(term);
            }
            return match (name.name.as_str(), first) {
                ("String", Some(first)) => {
                    let term = self.value(first)?;
                    match term.kind {
                        Kind::Text => Ok(term),
                        _ => Ok(Term::new(self.text(&term)?, Kind::Text)),
                    }
                }
                ("encodeURIComponent", Some(first)) => {
                    let term = self.value(first)?;
                    let code = self.by_reference(&term)?;
                    Ok(Term::new(
                        format!("encode_uri_component({code})"),
                        Kind::Text,
                    ))
                }
                ("Number", Some(first)) => {
                    let term = self.value(first)?;
                    Ok(Term::new(self.number(&term)?, Kind::Number))
                }
                _ => unknown(self),
            };
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return unknown(self);
        };
        let method = callee.property.name.as_str();
        if self.is_global(&callee.object) {
            let name = self.snippet(&callee.object);
            let name = format!("{}.{method}", name.trim_matches('`'));
            if let Some(term) = self.global_function(&name, call)? {
                return Ok(term);
            }
            return match (self.snippet(&callee.object).as_str(), method, first) {
                ("`Promise`", "resolve", Some(first)) => self.value(first),
                ("`Promise`", "resolve", None) => Ok(Term::undefined()),
                ("`Promise`", "all", Some(first)) => self.all_of(first),
                ("`Date`", "now", None) => Ok(Term::new("now_ms()", Kind::Number)),
                ("`JSON`", "stringify", Some(first)) if call.arguments.len() == 1 => {
                    let term = self.value(first)?;
                    let code = self.by_reference(&term)?;
                    Ok(Term::new(format!("stringify({code})"), Kind::Text))
                }
                ("`JSON`", "parse", Some(first)) if call.arguments.len() == 1 => {
                    self.must_throw()?;
                    let term = self.value(first)?;
                    let code = self.by_reference(&term)?;
                    Ok(Term::new(format!("parse_json({code})?"), Kind::Item))
                }
                ("`Object`", "entries" | "keys" | "values", Some(first)) => {
                    let term = self.value(first)?;
                    let code = self.by_reference(&term)?;
                    Ok(Term::new(format!("{method}({code})"), Kind::Item))
                }
                ("`Math`", "ceil" | "floor" | "abs", Some(first)) => {
                    let term = self.value(first)?;
                    Ok(Term::new(
                        format!("{}.{method}()", self.number(&term)?),
                        Kind::Number,
                    ))
                }
                _ => unknown(self),
            };
        }
        let object = self.value(&callee.object)?;
        if let Some(term) = self.text_method(&object, method, call)? {
            return Ok(term);
        }
        if let Some(first) = first
            && let Some(term) = self.web_value(&object, method, first)?
        {
            return Ok(term);
        }
        match (object.kind, method, first) {
            (Kind::Fetched, "json" | "text", None) => self.fetched(&object, method),
            (Kind::Request, "json", None) => {
                self.wait(&format!("read_json(&{})", object.code), Kind::Item)
            }
            (Kind::Request, "text", None) => {
                self.wait(&format!("read_text(&{})", object.code), Kind::Text)
            }
            (Kind::Cms, "sendEmail", Some(message)) => self.send_email(&object, message),
            (Kind::Cms | Kind::Jobs, _, _) => self.local_api(&object, method, call),
            (Kind::Tasks, slug, _) => self.run_task(&object, slug, call),
            (Kind::Documents, "filter" | "find" | "map", Some(callback)) => {
                self.documents(&object, method, callback)
            }
            (Kind::Integer, "toString", None) => Ok(Term::new(
                format!("{}.to_string()", object.code),
                Kind::Text,
            )),
            (Kind::Json | Kind::Owned | Kind::Item, "join", _) if call.arguments.len() <= 1 => {
                let separator = match first {
                    Some(first) => self.value(first)?.constant,
                    None => ",".into(),
                };
                let Some(separator) = separator.as_str() else {
                    return stop("joins a list with a computed text");
                };
                Ok(Term::new(
                    format!("{}.join({})", self.reference(&object)?, quote(separator)),
                    Kind::Scalar,
                ))
            }
            (Kind::Request | Kind::I18n, "t", Some(first)) => {
                let object = self.member(&object, "t")?;
                self.translated(&object, call, first)
            }
            (Kind::Text, "toString", None) => Ok(object),
            (Kind::Json | Kind::Owned | Kind::Item, "filter" | "find" | "map", Some(callback)) => {
                self.list(&object, method, callback)
            }
            (Kind::Documents | Kind::Json | Kind::Owned | Kind::Item, "reduce", Some(callback)) => {
                match call.arguments.get(1).and_then(Argument::as_expression) {
                    Some(start) => self.reduced(&object, callback, start),
                    None => unknown(self),
                }
            }
            (
                Kind::Header
                | Kind::Item
                | Kind::Json
                | Kind::Number
                | Kind::Owned
                | Kind::Scalar
                | Kind::Text,
                "toUpperCase" | "toLowerCase" | "trim" | "toString",
                None,
            ) => {
                let code = self.reference(&object)?;
                Ok(match method {
                    "toUpperCase" => Term::new(format!("{code}.upper_case()"), Kind::Scalar),
                    "toLowerCase" => Term::new(format!("{code}.lower_case()"), Kind::Scalar),
                    "trim" => Term::new(format!("{code}.trimmed()"), Kind::Scalar),
                    _ => Term::new(format!("{code}.to_text()"), Kind::Text),
                })
            }
            _ => unknown(self),
        }
    }

    fn is_translate(&mut self, callee: &Expression<'a>) -> bool {
        matches!(
            self.value(callee),
            Ok(Term {
                kind: Kind::Translate,
                ..
            })
        )
    }

    fn translated(
        &mut self,
        object: &Term,
        call: &CallExpression<'a>,
        key: &Expression<'a>,
    ) -> Result<Term> {
        let key = self.value(key)?;
        let (Some(key), 1) = (key.constant.as_str(), call.arguments.len()) else {
            return stop("translates a computed text");
        };
        Ok(Term::new(
            format!("{}.t({})", object.code, quote(key)),
            Kind::Text,
        ))
    }

    fn inline(&mut self, call: &CallExpression<'a>) -> Result<Option<Inlined>> {
        let Expression::Identifier(name) = &call.callee else {
            return Ok(None);
        };
        let is_given = matches!(
            self.value(&call.callee),
            Ok(Term {
                kind: Kind::InlineTask | Kind::Translate,
                ..
            })
        );
        if is_given || self.is_global(&call.callee) || self.package_function(&call.callee).is_some()
        {
            return Ok(None);
        }
        let (mut inner, source) = self.helper(call)?;
        if !inner.first.is_empty() {
            return Ok(None);
        }
        let result = match (single(source.body), source.body) {
            (Some(body), _) if inner.is_boolean(body) => {
                inner.condition(body).map(Inlined::Condition)
            }
            (Some(body), _) => inner.value(body).map(Inlined::Value),
            (None, Body::Statements(statements)) => match inner.guarded(statements)? {
                Some(condition) => Ok(Inlined::Condition(condition)),
                None => return Ok(None),
            },
            (None, _) => return Ok(None),
        };
        match result {
            Ok(result) => Ok(Some(result)),
            Err(Stop::Reason(reason)) => stop(format!("calls `{}`, which {reason}", name.name)),
            Err(stop) => Err(stop),
        }
    }

    pub fn has_steps(&mut self, call: &CallExpression<'a>) -> bool {
        matches!(&call.callee, Expression::Identifier(_))
            && self.try_out(|own| matches!(own.inline(call), Ok(None)) && own.helper(call).is_ok())
    }

    pub fn body(&mut self, body: Body<'a>, output: Output) -> Result<String> {
        match body {
            Body::Statements(statements) => self.block(statements, Some(output)),
            Body::Value(value) => self.output(value, output),
        }
    }

    pub fn delegated(&mut self, call: &CallExpression<'a>, output: Output) -> Result<String> {
        let (mut inner, source) = self.helper(call)?;
        let code = inner
            .body(source.body, output)
            .map_err(|stop| self.inside_of(call, stop))?;
        let code = inner.with_first(code);
        self.changes |= inner.changes;
        self.changed.extend(inner.changed);
        self.filled.extend(inner.filled);
        Ok(format!("{{\n{code}\n}}"))
    }

    pub fn inside_of(&self, call: &CallExpression<'a>, stop: Stop) -> Stop {
        match (stop, &call.callee) {
            (Stop::Reason(reason), Expression::Identifier(name)) => {
                Stop::Reason(format!("calls `{}`, which {reason}", name.name))
            }
            (stop, _) => stop,
        }
    }

    fn own_value(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        let (mut inner, source) = self.helper(call)?;
        let throws = std::mem::replace(&mut inner.mode.throws, false);
        inner.mode.fills_output = false;
        let mut code = inner.body(source.body, Output::FieldValue);
        if let Err(Stop::Fills(place)) = code {
            return stop(format!("sets a property of `{place}` and returns a value"));
        }
        let waits = !inner.first.is_empty() || matches!(&code, Ok(code) if super::waits(code));
        let can_fail = waits || matches!(code, Err(Stop::Throws));
        if can_fail {
            if !throws {
                return Err(Stop::Throws);
            }
            (inner, _) = self.helper(call)?;
            inner.mode.fills_output = false;
            code = inner.body(source.body, Output::FieldValue);
        }
        let code = code.map_err(|stop| self.inside_of(call, stop))?;
        let code = inner.with_first(code);
        self.changes |= inner.changes;
        self.changed.extend(inner.changed);
        if waits || super::waits(&code) {
            return self.wait(&format!("run_async(async {{\n{code}\n}})"), Kind::Owned);
        }
        Ok(Term::new(
            match can_fail {
                true => format!("run(|| -> Result<_> {{\n{code}\n}})?"),
                false => format!("run(|| {{\n{code}\n}})"),
            },
            Kind::Owned,
        ))
    }

    pub fn helper(&mut self, call: &CallExpression<'a>) -> Result<(Self, Source<'a>)> {
        let callee = self.snippet(&call.callee);
        let unknown = || stop(format!("calls {callee}"));
        let Expression::Identifier(name) = &call.callee else {
            return unknown();
        };
        let Some((_, value)) = self
            .environment
            .iter()
            .find(|(own, _)| *own == name.name.as_str())
        else {
            return unknown();
        };
        let Item::Node(_, node) = self.graph.item(value) else {
            return unknown();
        };
        let (Some(site), NodeKind::Function { environment, .. }) = (node.site, &node.kind) else {
            return unknown();
        };
        let Some(source) = source(self.project, site) else {
            return unknown();
        };
        if self.depth >= MAX_DEPTH {
            return unknown();
        }
        let mut inner = Translator {
            project: self.project,
            graph: self.graph,
            file: self.project.sites[site].file,
            environment,
            locals: HashMap::new(),
            root: self.root,
            names: self.names.clone(),
            variables: HashSet::new(),
            changed: HashSet::new(),
            captures: None,
            filled: self.filled.clone(),
            first: Vec::new(),
            mode: Mode {
                owns_job: false,
                ..self.mode.clone()
            },
            changes: self.changes,
            ran_task: false,
            is_in_loop: false,
            is_in_callback: self.is_in_callback,
            depth: self.depth + 1,
        };
        for (at, parameter) in source.parameters.items.iter().enumerate() {
            let argument = match call.arguments.get(at).map(Argument::as_expression) {
                Some(Some(argument)) => Some(argument),
                Some(None) => return unknown(),
                None => None,
            };
            if let BindingPattern::ObjectPattern(pattern) = &parameter.pattern
                && let Some(Expression::ObjectExpression(object)) =
                    argument.map(Expression::get_inner_expression)
                && self.bind_properties(&mut inner, pattern, object)
            {
                continue;
            }
            let term = match argument {
                Some(argument) => self.value(argument),
                None => Ok(Term::undefined()),
            };
            let term = match &parameter.initializer {
                Some(default) => term.and_then(|term| inner.with_default(term, default)),
                None => term,
            };
            let term = inner.once(&parameter.pattern, term);
            inner.bind(&parameter.pattern, term);
        }
        Ok((inner, source))
    }

    fn once(&mut self, pattern: &BindingPattern<'a>, term: Result<Term>) -> Result<Term> {
        let is_used_once = match pattern {
            BindingPattern::BindingIdentifier(name) => {
                let semantic = &self.project.files[self.file].semantic;
                semantic.symbol_references(name.symbol_id()).count() < 2
            }
            _ => false,
        };
        match term {
            Ok(term) if !is_used_once && super::waits(&term.code) => {
                let mut first = std::mem::take(&mut self.first);
                let term = self.declare(pattern, Ok(term), &mut first);
                self.first = first;
                term
            }
            term => term,
        }
    }

    pub fn with_first(&self, code: String) -> String {
        match self.first.is_empty() {
            true => code,
            false => format!("{}\n{code}", self.first.join("\n")),
        }
    }

    fn bind_properties(
        &mut self,
        inner: &mut Self,
        pattern: &ObjectPattern<'a>,
        object: &ObjectExpression<'a>,
    ) -> bool {
        let Ok(properties) = self.properties(object) else {
            return false;
        };
        let has_spread = |property: &Property| matches!(property, Property::Spread(_));
        let is_known = |property: &BindingProperty| json::key(&property.key).is_some();
        if pattern.rest.is_some()
            || properties.iter().any(has_spread)
            || !pattern.properties.iter().all(is_known)
        {
            return false;
        }
        for property in &pattern.properties {
            let key = json::key(&property.key);
            let value = properties.iter().rev().find_map(|property| match property {
                Property::Value(own, value) if Some(own) == key.as_ref() => Some(*value),
                _ => None,
            });
            let term = match value {
                Some(value) => self.value(value),
                None => Ok(Term::undefined()),
            };
            let term = inner.once(&property.value, term);
            inner.bind(&property.value, term);
        }
        true
    }
}

fn parameter_name<'e>(callback: &'e Expression<'_>) -> &'e str {
    let pattern = match callback.get_inner_expression() {
        Expression::ArrowFunctionExpression(arrow) => arrow.params.items.first(),
        _ => None,
    };
    match pattern.map(|parameter| &parameter.pattern) {
        Some(BindingPattern::BindingIdentifier(name)) => name.name.as_str(),
        _ => "item",
    }
}

impl<'a> Translator<'_, 'a> {
    fn guarded(&mut self, statements: &'a [Statement<'a>]) -> Result<Option<Condition>> {
        let (Some(first), rest) = (statements.first(), statements.get(1..).unwrap_or_default())
        else {
            return Ok(None);
        };
        match first {
            Statement::ReturnStatement(statement) => match &statement.argument {
                Some(value) if self.is_boolean(value) => self.condition(value).map(Some),
                _ => Ok(None),
            },
            Statement::IfStatement(statement) => {
                let test = self.condition(&statement.test)?;
                let yes = self.guarded(branch(&statement.consequent))?;
                let no = match &statement.alternate {
                    Some(alternate) => self.guarded(branch(alternate))?,
                    None => self.guarded(rest)?,
                };
                Ok(yes.zip(no).map(|(yes, no)| test.choose(yes, no)))
            }
            _ => Ok(None),
        }
    }
}

enum Inlined {
    Condition(Condition),
    Value(Term),
}

pub fn single<'a>(body: Body<'a>) -> Option<&'a Expression<'a>> {
    match body {
        Body::Value(value) => Some(value),
        Body::Statements([Statement::ReturnStatement(statement)]) => statement.argument.as_ref(),
        Body::Statements(_) => None,
    }
}
