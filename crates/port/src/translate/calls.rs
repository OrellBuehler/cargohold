use oxc::ast::ast::{Argument, CallExpression, Expression, Statement};
use serde_json::Value;

use super::{
    Body, HashMap, Kind, NodeKind, Part, Result, Stop, Term, Translator, conditions::Condition,
    conditions::variant, part, source, statements::branch, stop, values::constant_code,
};
use crate::{graph::Item, rust::quote};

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
                return match self.inline(call)? {
                    Some(Inlined::Condition(condition)) => Ok(Some(condition)),
                    _ => Ok(None),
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
        let (Some(first), true) = (
            first,
            matches!(method, "endsWith" | "has" | "includes" | "startsWith"),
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

    fn is_global(&self, expression: &Expression<'a>) -> bool {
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
        let first = call.arguments.first().and_then(Argument::as_expression);
        let unknown = |own: &Self| stop(format!("calls {}", own.snippet(&call.callee)));
        if let Expression::Identifier(name) = &call.callee {
            if !self.is_global(&call.callee) {
                if name.name == "randomUUID" {
                    return stop("calls `randomUUID`");
                }
                if self.is_translate(&call.callee)
                    && let Some(first) = first
                {
                    let object = self.value(&call.callee)?;
                    return self.translated(&object, call, first);
                }
                return match self.inline(call)? {
                    Some(Inlined::Value(term)) => Ok(term),
                    _ => unknown(self),
                };
            }
            return match (name.name.as_str(), first) {
                ("String", Some(first)) => {
                    let term = self.value(first)?;
                    match term.kind {
                        Kind::Text => Ok(term),
                        _ => Ok(Term::new(self.text(&term)?, Kind::Text)),
                    }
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
            return match (self.snippet(&callee.object).as_str(), method, first) {
                ("`Promise`", "resolve", Some(first)) => self.value(first),
                _ => unknown(self),
            };
        }
        let object = self.value(&callee.object)?;
        match (object.kind, method, first) {
            (Kind::Headers, "get", Some(first)) => {
                let name = self.value(first)?;
                let Value::String(name) = &name.constant else {
                    return stop("reads a header by a computed name");
                };
                Ok(Term::new(
                    format!(
                        "{}.header({})",
                        object.code,
                        quote(&name.to_ascii_lowercase())
                    ),
                    Kind::Header,
                ))
            }
            (Kind::Request | Kind::I18n, "t", Some(first)) => {
                let object = self.member(&object, "t")?;
                self.translated(&object, call, first)
            }
            (Kind::Text, "toISOString", None) if object.code == "now_iso()" => Ok(object),
            (
                Kind::Json | Kind::Owned | Kind::Item | Kind::Scalar | Kind::Text | Kind::Header,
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
        if self.is_global(&call.callee) || self.is_translate(&call.callee) {
            return Ok(None);
        }
        let unknown = || stop(format!("calls `{}`", name.name));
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
        let mut terms = Vec::new();
        for argument in &call.arguments {
            let Some(argument) = argument.as_expression() else {
                return unknown();
            };
            terms.push(self.value(argument));
        }
        let mut inner = Translator {
            project: self.project,
            graph: self.graph,
            file: self.project.sites[site].file,
            environment,
            locals: HashMap::new(),
            names: self.names.clone(),
            throws: self.throws,
            changes: self.changes,
            depth: self.depth + 1,
        };
        let mut terms = terms.into_iter();
        for parameter in &source.parameters.items {
            let term = terms.next().unwrap_or_else(|| Ok(Term::undefined()));
            let term = match &parameter.initializer {
                Some(default) => term.and_then(|term| inner.with_default(term, default)),
                None => term,
            };
            inner.bind(&parameter.pattern, term);
        }
        let result = match (single(source.body), source.body) {
            (Some(body), _) if inner.is_boolean(body) => {
                inner.condition(body).map(Inlined::Condition)
            }
            (Some(body), _) => inner.value(body).map(Inlined::Value),
            (None, Body::Statements(statements)) => match inner.guarded(statements)? {
                Some(condition) => Ok(Inlined::Condition(condition)),
                None => return unknown(),
            },
            (None, _) => return unknown(),
        };
        match result {
            Ok(result) => Ok(Some(result)),
            Err(Stop::Reason(reason)) => stop(format!("calls `{}`, which {reason}", name.name)),
            Err(stop) => Err(stop),
        }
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

fn single<'a>(body: Body<'a>) -> Option<&'a Expression<'a>> {
    match body {
        Body::Value(value) => Some(value),
        Body::Statements([Statement::ReturnStatement(statement)]) => statement.argument.as_ref(),
        Body::Statements(_) => None,
    }
}
