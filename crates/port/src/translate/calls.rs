use oxc::{
    allocator::CloneIn,
    ast::ast::{
        Argument, BindingPattern, BindingProperty, CallExpression, Expression, ObjectExpression,
        ObjectPattern, Statement,
    },
    syntax::operator::LogicalOperator,
};
use serde_json::Value;

use super::{
    BTreeMap, BTreeSet, Body, HashMap, HashSet, Jumps, Kind, Local, MAYBE_PARAMS, Mode, OpenCall,
    Output, Part, Prepared, Result, Sink, Source, Span, Stop, Term, Translator, big_ints,
    callbacks::only_expressions,
    conditions::{Condition, variant},
    definitions::digest,
    fmt,
    intl::intl_name,
    lost::NOTHING,
    part,
    responses::Answers,
    several::{Several, with_parts},
    statements::branch,
    stop,
    values::{Property, bare, constant_code, constant_text},
    waits,
};
use crate::{
    json,
    project::{FileId, Resolved},
    rust::quote,
};

pub const MAX_DEPTH: usize = 5;
pub const ONE_NAME: &str = "uses two values with one name of the function around it";
pub const VALIDATORS: [&str; 10] = [
    "checkbox", "code", "date", "email", "number", "password", "point", "text", "textarea",
    "username",
];
const SPECIAL_CASES: [&str; 4] = ["az", "el", "lt", "tr"];

pub fn is_optional(callee: &Expression<'_>) -> bool {
    match part(callee) {
        Some(Part::Static(member)) => member.optional || is_optional(&member.object),
        _ => false,
    }
}

impl<'t, 'a> Translator<'t, 'a> {
    pub fn known(&self, name: &str) -> Option<&'t Value> {
        let own = self.environment.iter().find(|(own, _)| own == name);
        match own {
            Some((_, value)) => Some(value),
            None => self.graph.known(self.file, name),
        }
    }

    pub fn outside(&self, file: FileId, environment: &'t [(String, Value)]) -> Self {
        Self {
            project: self.project,
            graph: self.graph,
            file,
            environment,
            checked: None,
            locals: HashMap::new(),
            aliases: HashMap::new(),
            stored: HashSet::new(),
            functions: self.functions.clone(),
            states: self.states.clone(),
            root: self.root,
            request: self.request.clone(),
            owner: None,
            chosen: None,
            is_entry: self.is_entry,
            decides_user: self.decides_user,
            owns_file: self.owns_file,
            names: self.names.clone(),
            lent: self.names.clone(),
            given: self.given.clone(),
            variables: HashSet::new(),
            copies: self.copies.clone(),
            origins: self.origins.clone(),
            begun: HashSet::new(),
            reassigned: HashSet::new(),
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
            is_in_loop: self.is_in_loop,
            dropping: None,
            is_in_callback: self.is_in_callback,
            again: None,
            is_nested: false,
            keeps_values: false,
            sink: None,
            made: self.made.clone(),
            moved: self.moved.clone(),
            parts: self.parts.clone(),
            jumps: Jumps::default(),
            answers: Answers::default(),
            depth: self.depth + 1,
            tries: self.tries,
            tried: HashMap::new(),
            open_call: None,
        }
    }
}

pub fn is_written_here(callee: &Expression) -> bool {
    matches!(
        callee.get_inner_expression(),
        Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
    )
}

pub fn is_plain(callee: &Expression) -> bool {
    matches!(callee, Expression::Identifier(_)) || is_written_here(callee)
}

impl<'a> Translator<'_, 'a> {
    pub fn call_condition(
        &mut self,
        call: &CallExpression<'a>,
        is_test: bool,
    ) -> Result<Option<Condition>> {
        if let Some(condition) = self.package_condition(call)? {
            return Ok(Some(condition));
        }
        if let Some(code) = self.is_same_secret(call)? {
            return Ok(Some(Condition::new(code)));
        }
        if let Some(Part::Static(callee)) = part(&call.callee)
            && let name @ ("isDirectory" | "isFile") = callee.property.name.as_str()
            && let Ok(term) = self.value(&callee.object)
            && term.kind == Kind::Fields(super::members::STATS)
        {
            let code = format!("{}.{}", term.code, super::snake(name));
            return Ok(Some(Condition::new(code)));
        }
        let first = call.arguments.first().and_then(Argument::as_expression);
        match (&call.callee, first) {
            (Expression::Identifier(name), Some(first))
                if name.name == "Boolean" && self.is_global(&call.callee) =>
            {
                return self.condition(first).map(Some);
            }
            _ if is_plain(&call.callee) || self.is_own_member(&call.callee) => {
                let names = self.names.clone();
                return match self.inline(call, is_test) {
                    Ok(Some(Inlined::Condition(condition))) => Ok(Some(condition)),
                    Err(own) if !self.may_give_several(call) => Err(own),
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
        self.check_search(call)?;
        let method = callee.property.name.as_str();
        let given = only_expressions(&call.arguments).unwrap_or_default();
        let owned = match (method, self.snippet(&callee.object).as_str(), &*given) {
            ("call", "`Object.prototype.hasOwnProperty`", [object, key])
            | ("hasOwn", "`Object`", [object, key]) => Some((*object, *key)),
            ("hasOwnProperty", _, [key]) => Some((&callee.object, *key)),
            _ => None,
        };
        if let Some((object, key)) = owned {
            let object = self.value(object)?;
            let key = self.key(key)?;
            let object = self.reference(&object)?;
            return Ok(Some(Condition::new(format!("{object}.has({key})"))));
        }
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
                ("URL", "canParse", Some(first)) => {
                    let address = self.value(first)?;
                    let address = self.by_reference(&address)?;
                    Ok(Some(Condition::new(format!("Url::is_known({address})"))))
                }
                _ => Ok(None),
            };
        }
        if method == "test" {
            let object = self.value(&callee.object)?;
            return match object.kind {
                Kind::Pattern => self.tested(&object, call).map(Some),
                _ => Ok(None),
            };
        }
        if let ("delete" | "has", Some(first)) = (method, first)
            && let Ok(object) = self.value(&callee.object)
            && let Some(condition) = self.is_in_collection(&object, method, first)?
        {
            return Ok(Some(condition));
        }
        if let ("some" | "every", Some(first)) = (method, first) {
            let object = self.value(&callee.object)?;
            return self.any_or_all(&object, first, method == "every").map(Some);
        }
        if let ("has", Some([name, value])) = (method, only_expressions(&call.arguments).as_deref())
            && let Ok(object) = self.value(&callee.object)
            && matches!(object.kind, Kind::LinkParams | Kind::Params)
        {
            let (name, value) = (self.value(name)?, self.value(value)?);
            let name = self.by_reference(&name)?;
            let value = match value.constant.as_str() {
                Some(value) => quote(value),
                None => self.text(&value)?,
            };
            let params = object
                .code
                .strip_suffix(MAYBE_PARAMS)
                .unwrap_or(&object.code);
            return Ok(Some(Condition::new(format!(
                "{params}{MAYBE_PARAMS}.all({name}).includes({value})"
            ))));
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
                let name = match &item.constant {
                    Value::String(name) => quote(&name.to_ascii_lowercase()),
                    _ => self.name_text(&item)?,
                };
                let name = match name.strip_prefix('&') {
                    Some(own) if own.ends_with(')') => own,
                    _ => &name,
                };
                let code = format!("{}.contains_key({name})", object.code);
                return Ok(Some(Condition::new(code)));
            }
            ("has", Kind::Cookies | Kind::LinkParams | Kind::Params | Kind::Query) => {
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
            let items = Term::constant(items.into());
            let (items, item) = (self.reference(&items)?, self.by_reference(item)?);
            return Ok(Condition::new(format!("{items}.includes({item})")));
        }
        let items: Vec<String> = items.iter().map(constant_code).collect();
        let name = self.name("item");
        self.names.remove(&name);
        Ok(Condition::new(format!(
            "[{}].iter().any(|{name}| {own}.is({name}))",
            items.join(", ")
        )))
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
                    "crypto"
                        | "next/cache"
                        | "next/server"
                        | "node:crypto"
                        | "node:timers/promises"
                        | "payload"
                        | "timers/promises"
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

    pub fn is_skipped(&mut self, call: &CallExpression<'a>) -> bool {
        call.optional
            && matches!(self.try_out(|own| own.value(&call.callee)),
                Ok(term) if term.kind == Kind::Undefined && term.code == Term::undefined().code)
    }

    pub fn call(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        if self.is_skipped(call) {
            return Ok(Term::undefined());
        }
        if let Some(chosen) = self.chosen_call(call) {
            return self.call(&chosen);
        }
        self.check_given(call)?;
        self.check_returned(call)?;
        self.check_search(call)?;
        self.check_gap_search(call)?;
        if let Some(items) = self.present_items(call)? {
            return Ok(items);
        }
        let term = self.poured(None, |own| {
            own.while_called(call, |own| own.call_result(call))
        })?;
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(term);
        };
        let is_known = !matches!(
            term.kind,
            Kind::Bool | Kind::Integer | Kind::Number | Kind::Text
        );
        if is_known || !is_optional(&call.callee) {
            return Ok(term);
        }
        let object = self.try_out(|own| own.value(&callee.object))?;
        if matches!(object.kind, Kind::MaybeMap | Kind::MaybeSet) {
            let code = term.code.replace(".is_some_and(", ".map(");
            return Ok(Term::new(code, Kind::Scalar));
        }
        let can_be_missing = matches!(
            object.kind,
            Kind::Entry
                | Kind::Header
                | Kind::Item
                | Kind::Json
                | Kind::Optional
                | Kind::Owned
                | Kind::Scalar
        );
        if !can_be_missing {
            return Ok(term);
        }
        if waits(&term.code) || term.code.contains('?') || !term.code.contains(&object.code) {
            return stop("calls a method of a value that can be missing");
        }
        let name = self.try_out(|own| own.name("value"));
        let code = term.code.replace(&object.code, &name);
        let code = format!("{}.if_present(|{name}| {})", object.code, bare(&code));
        Ok(Term::new(code, Kind::Scalar))
    }

    pub fn chosen_call(&mut self, call: &CallExpression<'a>) -> Option<CallExpression<'a>> {
        let Expression::LogicalExpression(own) = call.callee.get_inner_expression() else {
            return None;
        };
        if own.operator == LogicalOperator::And {
            return None;
        }
        let is_function =
            self.function_called(&own.left).is_some() || self.given_term(&own.left).is_some();
        let callee = match is_function {
            true => &own.left,
            false if self.value(&own.left).is_ok_and(|own| own.is_nothing()) => &own.right,
            false => return None,
        };
        let allocator = self.project.allocator;
        let mut chosen = call.clone_in_with_semantic_ids(allocator);
        chosen.callee = callee.clone_in_with_semantic_ids(allocator);
        Some(chosen)
    }

    fn default_validator(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let name = match part(&call.callee) {
            Some(Part::Static(member))
                if self.package_function(&member.object).as_deref() == Some("validations") =>
            {
                member.property.name.to_string()
            }
            _ => match self.package_function(&call.callee) {
                Some(name) => name,
                None => return Ok(None),
            },
        };
        if !VALIDATORS.contains(&name.as_str()) {
            return Ok(None);
        }
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let [value, options] = arguments.as_slice() else {
            return stop(format!("calls `{name}` without its options"));
        };
        let options = self.value(options)?;
        let is_own = matches!(options.kind, Kind::Fields(fields)
            if fields.iter().any(|(name, ..)| *name == "previousValue"));
        if !is_own {
            return stop(format!("calls `{name}` with other options"));
        }
        let value = self.value(value)?;
        let value = self.by_reference(&value)?;
        Ok(Some(Term::new(
            format!("{}.valid_{name}({value})", options.code),
            Kind::Item,
        )))
    }

    fn call_result(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        if let Some(name) = self.project.global_behind(self.file, &call.callee, 0) {
            return self.global_call(&name, call);
        }
        if let Some(term) = self.schedule_call(call)? {
            return Ok(term);
        }
        if let Some(term) = self.call_choice(call)? {
            return Ok(term);
        }
        if let Some(condition) = self.call_condition(call, false)? {
            return Ok(super::values::boolean(condition.into_code()));
        }
        if let Some(term) = self.inline_schema(call.span)? {
            return Ok(term);
        }
        if let Some(term) = self.zod_call(call)? {
            return Ok(term);
        }
        if let Some(term) = self.package_call(call)? {
            return Ok(term);
        }
        if let Some(term) = self.default_validator(call)? {
            return Ok(term);
        }
        if let Some(term) = self.web_call(call)? {
            return Ok(term);
        }
        if let Some(term) = self.stripe_call(call)? {
            return Ok(term);
        }
        if let Some(term) = self.sql_call(call)? {
            return Ok(term);
        }
        if let Some(term) = self.big_int_function(call)? {
            return Ok(term);
        }
        if let Some(term) = self.transaction_call(call)? {
            return Ok(term);
        }
        if let Some(function) = self.given_term(&call.callee) {
            let Some(arguments) = only_expressions(&call.arguments) else {
                return stop("spreads a list");
            };
            let given = arguments.into_iter().map(|argument| self.value(argument));
            let given = given.collect::<Result<Vec<_>>>()?;
            return self.call_given_function(function, &given);
        }
        if is_written_here(&call.callee)
            || self.is_own_member(&call.callee)
            || self.is_made(&call.callee)
        {
            return self.call_named(call);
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
                if self.package_function(&call.callee).as_deref() == Some("setTimeout")
                    && let Some(first) = first
                {
                    return self.slept(
                        first,
                        call.arguments.get(1).and_then(Argument::as_expression),
                    );
                }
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
                return self.call_named(call);
            }
            return self.global_call(name.name.as_str(), call);
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return unknown(self);
        };
        let method = callee.property.name.as_str();
        if let Some(name) = intl_name(&call.callee) {
            return self.intl(name, &call.arguments);
        }
        if self.is_global(&callee.object) {
            let name = self.snippet(&callee.object);
            let name = format!("{}.{method}", name.trim_matches('`'));
            return self.global_call(&name, call);
        }
        if let ("catch", Some(handler)) = (method, first) {
            return self.rescued(&callee.object, handler);
        }
        if let ("then", Some(next)) = (method, first)
            && call.arguments.len() == 1
        {
            return self.continued(&callee.object, next);
        }
        if let ("finally", Some(last)) = (method, first) {
            return self.finished(&callee.object, last);
        }
        let mut object = self.value(&callee.object)?;
        if object.kind == Kind::Constant && object.constant.is_array() && method != "toString" {
            let list = self.reference(&object)?;
            object = Term::new(list, Kind::Item);
        }
        object = self.as_date(object);
        let (object, term) = self.kept_date(object, method, call)?;
        if let Some(term) = term {
            return Ok(term);
        }
        if let Some(term) = self.schema_method(&object, method, call)? {
            return Ok(term);
        }
        if let Some(arguments) = only_expressions(&call.arguments) {
            if let Some(term) = self.collection_method(&object, method, &arguments)? {
                return Ok(term);
            }
            if let Some(term) = self.taken(&callee.object, &object, method, &arguments)? {
                return Ok(term);
            }
        }
        if let Some(term) = self.text_method(&object, method, call)? {
            return Ok(term);
        }
        if let Some(first) = first
            && let Some(term) = self.web_value(&object, method, first)?
        {
            return Ok(term);
        }
        match (object.kind, method, first) {
            (Kind::Fetched, "arrayBuffer" | "bytes" | "json" | "text", None) => {
                self.fetched(&object, method)
            }
            (Kind::Entry, "arrayBuffer" | "bytes" | "text", None) => {
                self.must_throw()?;
                Ok(match method {
                    "text" => Term::new(format!("{}.text()?", object.code), Kind::Text),
                    _ => Term::new(format!("{}.bytes()?", object.code), Kind::Raw),
                })
            }
            (Kind::Request, "formData", None) => {
                self.wait(&format!("read_form(&{})", object.code), Kind::Form)
            }
            (Kind::Request, "json", None) => {
                self.wait(&format!("read_json(&{})", object.code), Kind::Item)
            }
            (Kind::Request, "text", None) => {
                self.wait(&format!("read_text(&{})", object.code), Kind::Text)
            }
            (Kind::Cms, "sendEmail", Some(message)) => self.send_email(&object, message),
            (Kind::Cms | Kind::Jobs, _, _) => self.local_api(&object, method, call),
            (Kind::KeyValues, _, _)
                if let Some(term) = self.key_value_call(&object, method, call)? =>
            {
                Ok(term)
            }
            (Kind::Database, _, _)
                if let Some(term) = self.database_call(&object, method, call)? =>
            {
                Ok(term)
            }
            (Kind::Tasks, slug, _) => self.run_task(&object, slug, call),
            (Kind::McpItems, "filter", Some(test)) => self.some_mcp_items(&object, test),
            (Kind::Data, "flatMap" | "map", Some(callback)) => self.list(&object, method, callback),
            (
                Kind::Documents | Kind::Json | Kind::Owned | Kind::Item,
                "filter" | "find" | "findIndex" | "findLast" | "flatMap" | "map",
                Some(callback),
            ) => {
                let term = self.list(&object, method, callback)?;
                if term.kind != Kind::Item
                    || object.kind == Kind::Documents
                    || !object.is_place
                    || !is_optional(&call.callee)
                {
                    return Ok(term);
                }
                let list = self.reference(&object)?;
                Ok(Term::new(
                    format!(
                        "if {list}.is_nullish() {{ None }} else {{ Some({}) }}",
                        term.code
                    ),
                    Kind::Owned,
                ))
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
            (Kind::Constant, "toString", None) => {
                Ok(Term::constant(constant_text(&object.constant).into()))
            }
            (
                Kind::Data | Kind::Documents | Kind::Json | Kind::Owned | Kind::Item,
                "reduce",
                Some(callback),
            ) => match call.arguments.get(1).and_then(Argument::as_expression) {
                Some(start) => self.reduced(&object, callback, start),
                None => unknown(self),
            },
            (
                Kind::Constant
                | Kind::Entry
                | Kind::Header
                | Kind::Item
                | Kind::Json
                | Kind::Number
                | Kind::Owned
                | Kind::Scalar
                | Kind::Text,
                "toLocaleLowerCase" | "toLocaleUpperCase" | "toLowerCase" | "toString"
                | "toUpperCase" | "trim" | "trimEnd" | "trimStart",
                locale,
            ) if (locale.is_none() || method.starts_with("toLocale"))
                && (object.kind != Kind::Constant || object.constant.is_string()) =>
            {
                let code = self.reference(&object)?;
                if let Some(locale) = locale {
                    let locale = self.value(locale)?;
                    let language = locale.constant.as_str().map(|own| own.get(..2));
                    if !matches!(language, Some(Some(own)) if !SPECIAL_CASES.contains(&own)) {
                        let locale = self.by_reference(&locale)?;
                        let change = match method == "toLocaleUpperCase" {
                            true => "upper_case_in",
                            false => "lower_case_in",
                        };
                        let code = format!("{code}.{change}({locale})");
                        return Ok(Term::new(code, Kind::Scalar));
                    }
                }
                Ok(match method {
                    "toLocaleUpperCase" | "toUpperCase" => {
                        Term::new(format!("{code}.upper_case()"), Kind::Scalar)
                    }
                    "toLocaleLowerCase" | "toLowerCase" => {
                        Term::new(format!("{code}.lower_case()"), Kind::Scalar)
                    }
                    "trim" => Term::new(format!("{code}.trimmed()"), Kind::Scalar),
                    "trimEnd" => Term::new(format!("{code}.trimmed_end()"), Kind::Scalar),
                    "trimStart" => Term::new(format!("{code}.trimmed_start()"), Kind::Scalar),
                    _ => Term::new(format!("{code}.to_text()"), Kind::Text),
                })
            }
            _ => unknown(self),
        }
    }

    fn global_call(&mut self, name: &str, call: &CallExpression<'a>) -> Result<Term> {
        if let Some(term) = self.global_function(name, call)? {
            return Ok(term);
        }
        let first = call.arguments.first().and_then(Argument::as_expression);
        let unknown = |own: &Self| stop(format!("calls {}", own.snippet(&call.callee)));
        match (name, first) {
            ("fetch", Some(address)) => {
                let options = call.arguments.get(1).and_then(Argument::as_expression);
                self.fetch(address, options)
            }
            ("setTimeout", _) => self.timer(call, false),
            ("setInterval", _) => self.timer(call, true),
            ("String", Some(first)) => {
                let term = self.value(first)?;
                match term.kind {
                    Kind::Text => Ok(term),
                    _ => Ok(Term::new(self.text(&term)?, Kind::Text)),
                }
            }
            ("Number", Some(first)) => {
                let term = self.value(first)?;
                if term.kind == Kind::BigInt {
                    return Ok(big_ints::number(&term));
                }
                Ok(Term::new(self.number(&term)?, Kind::Number))
            }
            ("Promise.resolve", Some(first)) => self.value(first),
            ("Promise.resolve", None) => Ok(Term::undefined()),
            ("Promise.all", Some(first)) => self.all_of(first),
            ("Promise.race", Some(first)) => self.race(call, first),
            ("Promise.allSettled", Some(first)) => self.all_settled(first),
            ("Date.now", None) => Ok(Term::new("now_ms()", Kind::Number)),
            ("JSON.stringify", Some(first)) if call.arguments.len() == 1 => {
                let code = self.poured(Some(Sink::Json), |own| {
                    let term = own.value(first)?;
                    own.by_reference(&term)
                })?;
                Ok(Term::new(format!("stringify({code})"), Kind::Text))
            }
            ("JSON.stringify", Some(first)) => {
                let arguments = only_expressions(&call.arguments).unwrap_or_default();
                let [_, rules, indent] = arguments.as_slice() else {
                    return unknown(self);
                };
                let rules = self.value(rules)?;
                if !rules.constant.is_null()
                    || !matches!(rules.kind, Kind::Constant | Kind::Undefined)
                {
                    return stop("chooses what `JSON.stringify` writes");
                }
                let indent = self.value(indent)?;
                let indent = self.by_reference(&indent)?;
                let code = self.poured(Some(Sink::Json), |own| {
                    let term = own.value(first)?;
                    own.by_reference(&term)
                })?;
                Ok(Term::new(
                    format!("stringify_with({code}, {indent})"),
                    Kind::Text,
                ))
            }
            ("JSON.parse", Some(first)) if call.arguments.len() == 1 => {
                self.must_throw()?;
                let term = self.value(first)?;
                let code = self.by_reference(&term)?;
                Ok(Term::new(format!("parse_json({code})?"), Kind::Item))
            }
            ("Object.entries" | "Object.keys" | "Object.values", Some(first)) => {
                let term = self.value(first)?;
                let code = self.by_reference(&term)?;
                Ok(Term::new(format!("{}({code})", &name[7..]), Kind::Item))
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

    fn call_named(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        if let Some(term) = self.call_own(call)? {
            return Ok(term);
        }
        match self.inline(call, false) {
            Ok(Some(Inlined::Value(term))) => Ok(term),
            Ok(Some(Inlined::Condition(condition))) => {
                Ok(super::values::boolean(condition.into_code()))
            }
            Ok(None) => self.own_value(call),
            Err(Stop::Reason(reason)) if self.may_give_several(call) => {
                match self.own_steps(call, Output::Several) {
                    Err(Stop::Reason(_)) => stop(reason),
                    term => term,
                }
            }
            Err(stop) => Err(stop),
        }
    }

    fn may_give_several(&mut self, call: &CallExpression<'a>) -> bool {
        self.try_out(|own| match own.helper(call) {
            Ok((inner, source)) => {
                matches!(single(source.body), Some(body)
                    if matches!(body.get_inner_expression(), Expression::ObjectExpression(_)))
                    && own
                        .own_outputs(inner.file, &source)
                        .contains(&Output::Several)
            }
            Err(_) => false,
        })
    }

    fn inline(&mut self, call: &CallExpression<'a>, is_test: bool) -> Result<Option<Inlined>> {
        let is_made = self.is_made(&call.callee);
        if !is_plain(&call.callee) && !self.is_own_member(&call.callee) && !is_made {
            return Ok(None);
        }
        let is_given = !is_made
            && self.chosen.is_none()
            && matches!(
                self.value(&call.callee),
                Ok(Term {
                    kind: Kind::Choice | Kind::Function(_) | Kind::InlineTask | Kind::Translate,
                    ..
                })
            );
        if is_given
            || self.is_global(&call.callee)
            || self.package_function(&call.callee).is_some()
            || self.package_of(&call.callee).is_some()
            || self.is_own_call(call)
        {
            return Ok(None);
        }
        let (inner, source) = self.helper(call)?;
        if !inner.first.is_empty() {
            return Ok(None);
        }
        let place = inner.place(source.span, (self.snippet(&call.callee), is_test));
        match self.recalled(place) {
            Some(Err(known)) => return Err(known),
            Some(Ok(_)) => return Ok(None),
            None => {}
        }
        self.remembered(
            place,
            |own| own.inlined(call, (inner, source), is_test),
            |result| match result {
                Err(stop) => Some(Err(stop.clone())),
                Ok(None) => Some(Ok(false)),
                Ok(Some(_)) => None,
            },
        )
    }

    fn inlined(
        &mut self,
        call: &CallExpression<'a>,
        (mut inner, source): (Self, Source<'a>),
        is_test: bool,
    ) -> Result<Option<Inlined>> {
        let result = match (single(source.body), source.body) {
            (Some(body), _) if inner.gives_boolean(body, is_test) => {
                inner.condition(body).map(Inlined::Condition)
            }
            (Some(body), _) => inner.any_value(body).map(Inlined::Value),
            (None, Body::Statements(statements)) => match inner.guarded(statements, is_test)? {
                Some(condition) => Ok(Inlined::Condition(condition)),
                None => return Ok(None),
            },
            (None, _) => return Ok(None),
        };
        match result {
            Ok(result) => {
                self.absorb(inner);
                Ok(Some(result))
            }
            Err(stop) => Err(self.inside_of(call, stop)),
        }
    }

    pub fn has_steps(&mut self, call: &CallExpression<'a>, output: Output) -> bool {
        (is_plain(&call.callee) || self.is_own_member(&call.callee) || self.is_made(&call.callee))
            && (!self.is_own_call(call) || !output.is_plain() && self.is_shared_call(call))
            && self.try_out(|own| {
                matches!(own.inline(call, false), Ok(None)) && own.helper(call).is_ok()
            })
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
        self.absorb(inner);
        Ok(format!("{{\n{code}\n}}"))
    }

    pub fn inside_of(&self, call: &CallExpression<'a>, stop: Stop) -> Stop {
        match stop {
            Stop::Reason(reason) => {
                Stop::Reason(reason.through(format!("calls {}", self.snippet(&call.callee))))
            }
            stop => stop,
        }
    }

    fn own_value(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        let gives_response = self.try_out(|own| {
            matches!(own.helper(call), Ok((inner, source))
                if own.mentions_response(inner.file, &source))
        });
        if gives_response {
            let answer = self.own_steps(call, Output::Answer);
            return match answer {
                Err(Stop::Reason(reason)) => match self.own_json(call) {
                    Err(Stop::Reason(_)) => stop(reason),
                    value => value,
                },
                answer => answer,
            };
        }
        let makes_set = self.try_out(|own| {
            matches!(own.helper(call), Ok((inner, source)) if own.makes_set(inner.file, &source))
        });
        if makes_set {
            match self.own_steps(call, Output::Set) {
                Err(Stop::Reason(_)) => {}
                term => return term,
            }
        }
        match self.own_json(call) {
            Err(Stop::Reason(reason)) => {
                let outputs = self.try_out(|own| match own.helper(call) {
                    Ok((inner, source)) => own.own_outputs(inner.file, &source),
                    Err(_) => Vec::new(),
                });
                for output in outputs {
                    match self.own_steps(call, output) {
                        Err(Stop::Reason(_)) => {}
                        term => return term,
                    }
                }
                stop(reason)
            }
            term => term,
        }
    }

    fn own_json(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        if self.mentions_dates(call) {
            match self.own_steps(call, Output::Date) {
                Ok(term) => {
                    return Ok(Term {
                        kind: Kind::Date,
                        ..term
                    });
                }
                Err(Stop::Throws) => return Err(Stop::Throws),
                Err(_) => {}
            }
        }
        if self.gives_text(call) {
            match self.own_steps(call, Output::String) {
                Ok(term) => {
                    return Ok(Term {
                        kind: Kind::Text,
                        ..term
                    });
                }
                Err(Stop::Throws) => return Err(Stop::Throws),
                Err(_) => {}
            }
        }
        self.own_steps(call, Output::FieldValue)
    }

    fn gives_text(&mut self, call: &CallExpression<'a>) -> bool {
        self.try_out(|own| {
            matches!(own.helper(call), Ok((inner, source))
                if own.shared_outputs(inner.file, &source).contains(&Output::String))
        })
    }

    fn mentions_dates(&mut self, call: &CallExpression<'a>) -> bool {
        self.try_out(|own| match own.helper(call) {
            Ok((inner, source)) => {
                let text = source
                    .span
                    .source_text(own.project.files[inner.file].source);
                text.contains("Date")
            }
            Err(_) => false,
        })
    }

    pub fn own_steps(&mut self, call: &CallExpression<'a>, output: Output) -> Result<Term> {
        let (inner, source) = self.helper(call)?;
        let place = inner.place(source.span, (output, self.snippet(&call.callee)));
        self.unless_failed(place, |own| own.new_steps(call, output, (inner, source)))
    }

    pub fn unless_failed<T>(
        &mut self,
        place: u64,
        work: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        if let Some(Err(known)) = self.recalled(place) {
            return Err(known);
        }
        self.remembered(place, work, |result| {
            Some(Err(result.as_ref().err()?.clone()))
        })
    }

    pub fn recalled(&mut self, place: u64) -> Option<Result<bool>> {
        self.project.definitions.known(place, &mut self.functions)
    }

    pub fn remembered<T>(
        &mut self,
        place: u64,
        work: impl FnOnce(&mut Self) -> T,
        known: impl Fn(&T) -> Option<Result<bool>>,
    ) -> T {
        let definitions = &self.project.definitions;
        let before = self.functions.clone();
        let start = definitions.start();
        let result = work(self);
        definitions.finish(start, place, None, (&before, &before), known(&result));
        result
    }

    pub fn place(&self, span: Span, what: impl fmt::Debug) -> u64 {
        fn sorted<T: Ord>(items: impl IntoIterator<Item = T>) -> BTreeSet<T> {
            items.into_iter().collect()
        }
        let locals: BTreeMap<_, _> = self.locals.iter().collect();
        let given: BTreeMap<_, _> = self.given.iter().collect();
        let aliases: BTreeMap<_, _> = self.aliases.iter().collect();
        let names = [
            &self.variables,
            &self.copies,
            &self.reassigned,
            &self.filled,
        ];
        let place = (self.file, span, what, self.root, self.depth);
        let state = (self.state_now(), self.is_in_loop, self.changes, &self.mode);
        let owner = (&self.request, &self.owner, &self.origins, &self.captures);
        let names = (names.map(sorted), sorted(&self.stored));
        digest((place, state, owner, names, locals, given, aliases))
    }

    fn new_steps(
        &mut self,
        call: &CallExpression<'a>,
        output: Output,
        (mut inner, source): (Self, Source<'a>),
    ) -> Result<Term> {
        let throws = std::mem::replace(&mut inner.mode.throws, false);
        inner.mode.fills_output = false;
        let mut parts = Several::new();
        if output == Output::Several {
            let (mut first, _) = self.helper(call)?;
            first.mode.throws = true;
            first.mode.fills_output = false;
            first.body(source.body, output)?;
            parts = first.answers.parts;
        }
        inner.answers.parts.clone_from(&parts);
        let mut code = inner.body(source.body, output);
        if let Err(Stop::Fills(place)) = code {
            return stop(format!("sets a property of `{place}` and returns a value"));
        }
        let waits = inner.first.iter().any(|line| super::waits(line))
            || matches!(&code, Ok(code) if super::waits(code));
        let can_fail = waits
            || inner.first.iter().any(|line| line.contains('?'))
            || matches!(code, Err(Stop::Throws));
        if can_fail {
            if !throws {
                return Err(Stop::Throws);
            }
            (inner, _) = self.helper(call)?;
            inner.mode.fills_output = false;
            inner.answers.parts.clone_from(&parts);
            code = inner.body(source.body, output);
        }
        let code = code.map_err(|stop| self.inside_of(call, stop))?;
        let mut code = inner.with_first(code);
        if (output, source.gives()) == (Output::FieldValue, Output::Unit)
            && let Some(start) = code.rfind("None")
        {
            code.replace_range(start..start + 4, NOTHING);
        }
        let answers = std::mem::take(&mut inner.answers);
        self.absorb(inner);
        let kind = match (output, answers.key.is_some(), answers.is_whole) {
            (Output::Answer, false, false) => return stop("gives no response"),
            (Output::Answer, true, true) => return stop("returns responses in two ways"),
            (Output::Answer, ..) => Kind::Answer,
            (Output::BigInt, ..) => Kind::BigInt,
            (Output::Error, ..) => Kind::Error,
            (Output::Drizzle, ..) => Kind::Drizzle,
            (Output::Date, ..) => Kind::Date,
            (Output::Fetched, ..) => Kind::Fetched,
            (Output::Link, ..) => Kind::Link,
            (Output::Map, ..) => Kind::Map,
            (Output::MaybeDate(nothing), ..) => Kind::MaybeDate(nothing),
            (Output::MaybeLink, ..) => Kind::MaybeLink,
            (Output::Raw, ..) => Kind::Raw,
            (Output::Set, ..) => Kind::Set,
            (Output::MaybeDrizzle, ..) => Kind::MaybeDrizzle,
            (Output::MaybeSql, ..) => Kind::MaybeSql,
            (Output::Sql, ..) => Kind::Sql,
            _ => Kind::Owned,
        };
        let with_key = |term: Term| match output {
            Output::Several => with_parts(term, &parts),
            _ => Term {
                constant: answers.key.map_or(Value::Null, Value::from),
                ..term
            },
        };
        if waits || super::waits(&code) {
            if output == Output::String {
                return stop("waits for a text");
            }
            let term = self.wait(&format!("run_async(async {{\n{code}\n}})"), kind)?;
            return Ok(with_key(term));
        }
        Ok(with_key(Term::new(
            match (can_fail, output) {
                (true, Output::String) => format!("run(|| -> Result<String> {{\n{code}\n}})?"),
                (true, _) => format!("run(|| -> Result<_> {{\n{code}\n}})?"),
                (false, Output::String) => format!("run(|| -> String {{\n{code}\n}})"),
                (false, _) => format!("run(|| {{\n{code}\n}})"),
            },
            kind,
        )))
    }

    pub fn helper(&mut self, call: &CallExpression<'a>) -> Result<(Self, Source<'a>)> {
        let state = self.state_now();
        let is_try = self.tries > 0;
        let is_called = |own: &OpenCall| own.call == call.span;
        let called = self.open_call.as_ref().filter(|own| is_called(own));
        let known = called.and_then(|own| own.inner.clone());
        if let Some(known) = known.filter(|own| own.state == state && own.is_try <= is_try) {
            self.names.extend(known.names.iter().cloned());
            let mut inner = known.inner.clone();
            inner.tries = self.tries;
            inner.know_functions_of(self);
            return Ok((inner, known.source));
        }
        let (mut inner, source) = self.prepared(call)?;
        inner.know_functions_of(self);
        if let Some(called) = self.open_call.as_mut().filter(|own| is_called(own)) {
            let prepared = Prepared {
                inner: inner.clone(),
                source,
                names: self.names.clone(),
                state,
                is_try,
            };
            called.inner = Some(prepared.into());
        }
        Ok((inner, source))
    }

    fn know_functions_of(&mut self, outer: &Self) {
        let known = outer.functions.iter();
        self.functions
            .extend(known.map(|(key, own)| (*key, own.clone())));
    }

    pub fn prepared(&mut self, call: &CallExpression<'a>) -> Result<(Self, Source<'a>)> {
        self.prepared_for(call, false)
    }

    pub fn prepared_for(
        &mut self,
        call: &CallExpression<'a>,
        gives_options: bool,
    ) -> Result<(Self, Source<'a>)> {
        self.note_unclear(call);
        let callee = self.snippet(&call.callee);
        let unknown = || stop(format!("calls {callee}"));
        let (mut inner, source) = match self.function_at(&call.callee) {
            Some(source) if self.depth < MAX_DEPTH => (self.nested(), source),
            Some(_) => return unknown(),
            None if self.is_made(&call.callee) => self.made_by(&call.callee)?,
            None => self.helper_at(&call.callee)?,
        };
        self.uses_all(call, (inner.file, &source))?;
        if let Some(rest) = &source.parameters.rest {
            let start = source.parameters.items.len().min(call.arguments.len());
            let mut lists = Vec::new();
            for argument in &call.arguments[start..] {
                lists.push(match argument {
                    Argument::SpreadElement(list) => {
                        let list = self.value(&list.argument)?;
                        self.json_option(&list, false)?
                    }
                    argument => {
                        let term = self.value(argument.to_expression())?;
                        format!("Some(json!([{}]))", self.json(&term, false)?)
                    }
                });
            }
            let list = Term::new(format!("join_lists([{}])", lists.join(", ")), Kind::Item);
            let mut first = std::mem::take(&mut inner.first);
            let list = inner.declare_as("others", list, &mut first);
            inner.first = first;
            inner.bind(&rest.rest.argument, Ok(list));
        }
        for (at, parameter) in source.parameters.items.iter().enumerate() {
            self.lend_captures(&mut inner)?;
            let argument = match call.arguments.get(at).map(Argument::as_expression) {
                Some(Some(argument)) => Some(argument),
                Some(None) => return unknown(),
                None => None,
            };
            let result = single(source.body).filter(|_| gives_options);
            if self.project.takes_options(inner.file, parameter, result)
                && argument.is_none_or(|argument| self.are_given_options(argument))
            {
                self.bind_options(&mut inner, parameter, argument)?;
                continue;
            }
            if let BindingPattern::ObjectPattern(pattern) = &parameter.pattern
                && let Some(Expression::ObjectExpression(object)) =
                    argument.map(Expression::get_inner_expression)
                && self.literal(object.span).is_none()
                && self.bind_properties(&mut inner, pattern, object)?
            {
                continue;
            }
            if let BindingPattern::ObjectPattern(pattern) = &parameter.pattern
                && let Some(argument) = argument
                && self.bind_known_parts(&mut inner, pattern, argument)?
            {
                continue;
            }
            if let Some(name) = parameter.pattern.get_binding_identifier()
                && let Some(argument) = argument
                && let Some(keys) = self.project.parts_of(inner.file, parameter)
                && let Some(parts) = self.given_parts(&mut inner, keys, argument)?
            {
                inner.bind_parts(name.symbol_id(), parts);
                continue;
            }
            if inner.is_nested
                && let Some(source) = argument.and_then(|argument| self.function_at(argument))
                && let Some(name) = parameter.pattern.get_binding_identifier()
            {
                let function = Local::Function(source);
                inner.locals.insert(name.symbol_id(), function);
                continue;
            }
            let term = match argument {
                Some(argument) => self
                    .value_for((inner.file, Some(&parameter.pattern)), argument)
                    .map_err(Stop::outside),
                None => Ok(Term::undefined()),
            };
            let term = match &parameter.initializer {
                Some(default) => {
                    term.and_then(|term| inner.with_default(term, default, &parameter.pattern))
                }
                None => term,
            };
            let term = match argument {
                Some(argument) => self.unless_lost((&inner, &parameter.pattern), argument, term)?,
                None => term,
            };
            let term = term.and_then(|term| inner.once(&parameter.pattern, term));
            inner.bind(&parameter.pattern, term);
            if let (Some(argument), BindingPattern::BindingIdentifier(name)) =
                (argument, &parameter.pattern)
                && inner.is_changed(name.symbol_id())
                && let Ok(target) = self.target_of(argument, Vec::new())
            {
                inner.follow(name.symbol_id(), target);
            }
        }
        self.lend_captures(&mut inner)?;
        Ok((inner, source))
    }

    fn lend_captures(&self, inner: &mut Self) -> Result<()> {
        let Some(captures) = self.captures.as_ref().filter(|_| inner.is_nested) else {
            return Ok(());
        };
        let taken = &mut inner.captures.get_or_insert_default().taken;
        for (name, capture) in &captures.taken {
            match taken.get(name) {
                Some(own) if own.code != capture.code => return stop(ONE_NAME),
                Some(_) => {}
                None => {
                    inner.names.insert(name.clone());
                    taken.insert(name.clone(), capture.clone());
                }
            }
        }
        Ok(())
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
    ) -> Result<bool> {
        let Ok(properties) = self.properties(object) else {
            return Ok(false);
        };
        let has_spread = |property: &Property| matches!(property, Property::Spread(_));
        let is_known = |property: &BindingProperty| json::key(&property.key).is_some();
        if pattern.rest.is_some()
            || properties.iter().any(has_spread)
            || !pattern.properties.iter().all(is_known)
        {
            return Ok(false);
        }
        for property in &pattern.properties {
            let key = json::key(&property.key);
            let value = properties.iter().rev().find_map(|property| match property {
                Property::Value(own, value) if Some(own) == key.as_ref() => Some(*value),
                _ => None,
            });
            if inner.is_nested
                && let Some(source) = value.and_then(|value| self.function_at(value))
                && let Some(name) = property.value.get_binding_identifier()
            {
                let function = Local::Function(source);
                inner.locals.insert(name.symbol_id(), function);
                continue;
            }
            let term = match value {
                Some(value) => {
                    let term = self.value(value);
                    self.unless_lost((inner, &property.value), value, term)?
                }
                None => Ok(Term::undefined()),
            };
            let term = term.and_then(|term| inner.once(&property.value, term));
            inner.bind(&property.value, term);
        }
        Ok(true)
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn guarded(
        &mut self,
        statements: &'a [Statement<'a>],
        is_test: bool,
    ) -> Result<Option<Condition>> {
        let (Some(first), rest) = (statements.first(), statements.get(1..).unwrap_or_default())
        else {
            return Ok(None);
        };
        match first {
            Statement::ReturnStatement(statement) => match &statement.argument {
                Some(value) if self.gives_boolean(value, is_test) => {
                    self.condition(value).map(Some)
                }
                _ => Ok(None),
            },
            Statement::IfStatement(statement) => {
                let test = self.condition(&statement.test)?;
                let yes = self.guarded(branch(&statement.consequent), is_test)?;
                let no = match &statement.alternate {
                    Some(alternate) => self.guarded(branch(alternate), is_test)?,
                    None => self.guarded(rest, is_test)?,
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
