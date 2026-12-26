use std::collections::BTreeMap;

use oxc::ast::ast::{
    Argument, CallExpression, Expression, IfStatement, Statement, StaticMemberExpression,
};
use oxc::semantic::SymbolId;
use oxc::span::{GetSpan, Span};
use serde_json::Value;

use super::{
    Kind, Mode, Part, Result, Term, Translator,
    callbacks::only_expressions,
    constant_call,
    members::{PARSED, REFINEMENT},
    part, stop,
    values::bare,
};
use crate::{
    graph::{Graph, Item, NodeIndex},
    project::{FileId, Project, Resolved},
    schemas::{
        can_be_missing, holds_date, holds_strict_date, index_of, is_changed, is_date, keys,
        part_of, problem, schema_of,
    },
};

const ERRORS: &[(&str, &str, Kind)] = &[
    ("flattenError", "flatten_error", Kind::Owned),
    ("formatError", "format_error", Kind::Owned),
    ("prettifyError", "prettify_error", Kind::Scalar),
    ("treeifyError", "treeify_error", Kind::Owned),
];

pub fn is_zod(package: &str, name: &str) -> bool {
    package == "zod" || package.starts_with("zod/") || package == "payload" && name == "z"
}

pub fn error_value(term: &Term) -> Term {
    Term::new(format!("{}.error_json()", term.code), Kind::Owned)
}

pub fn environment_guards(project: &Project<'_>, file: FileId) -> Vec<Span> {
    let own = &project.files[file];
    let checks_result = |guard: &IfStatement<'_>| {
        let Expression::UnaryExpression(test) = guard.test.get_inner_expression() else {
            return false;
        };
        let Expression::StaticMemberExpression(member) = test.argument.get_inner_expression()
        else {
            return false;
        };
        let Expression::Identifier(result) = member.object.get_inner_expression() else {
            return false;
        };
        let scoping = own.semantic.scoping();
        let symbol = scoping.get_reference(result.reference_id()).symbol_id();
        let result = symbol.and_then(|symbol| own.initializer(symbol));
        member.property.name == "success"
            && result
                .is_some_and(|result| checked_values(project, file, result, "safeParse").is_some())
    };
    let statements = own.program.body.iter();
    let guards = statements.filter_map(|statement| match statement {
        Statement::IfStatement(guard) if checks_result(guard) => Some(guard.span),
        _ => None,
    });
    guards.collect()
}

fn environment_check<'a>(
    project: &Project<'a>,
    file: FileId,
    symbol: SymbolId,
) -> Option<(&'a Expression<'a>, &'a Expression<'a>)> {
    let own = &project.files[file];
    let value = own.initializer(symbol)?.get_inner_expression();
    if let Expression::StaticMemberExpression(member) = value
        && member.property.name == "data"
        && let Expression::Identifier(result) = member.object.get_inner_expression()
    {
        let scoping = own.semantic.scoping();
        let result = scoping.get_reference(result.reference_id()).symbol_id()?;
        return checked_values(project, file, own.initializer(result)?, "safeParse");
    }
    checked_values(project, file, value, "parse")
}

fn checked_values<'a>(
    project: &Project<'a>,
    file: FileId,
    value: &'a Expression<'a>,
    method: &str,
) -> Option<(&'a Expression<'a>, &'a Expression<'a>)> {
    let Expression::CallExpression(call) = value.get_inner_expression() else {
        return None;
    };
    let Expression::StaticMemberExpression(callee) = call.callee.get_inner_expression() else {
        return None;
    };
    let [Argument::StaticMemberExpression(_) | Argument::ObjectExpression(_)] =
        call.arguments.as_slice()
    else {
        return None;
    };
    let values = call.arguments[0].as_expression()?;
    let is_read = project.reads_environment(file, values.span());
    (callee.property.name == method && is_read).then_some((&callee.object, values))
}

pub fn checked_environment(
    project: &Project<'_>,
    graph: &Graph,
    file: FileId,
    symbol: SymbolId,
) -> Option<(String, Value)> {
    let (schema, values) = environment_check(project, file, symbol)?;
    let mut translator = Translator::new(project, graph, file, "args", Mode::default());
    let schema = translator.value(schema).ok()?;
    let values = match project.files[file].is_environment(values) {
        true => "environment()".into(),
        false => {
            let values = translator.value(values).ok()?;
            translator.by_reference(&values).ok()?
        }
    };
    let is_known = schema.kind == Kind::Schema
        && translator.functions.is_empty()
        && translator.first.is_empty();
    is_known.then(|| {
        (
            format!("{}.parse_or_exit({values})", schema.code),
            schema.constant,
        )
    })
}

pub fn variables(project: &Project<'_>, graph: &Graph) -> BTreeMap<String, String> {
    let mut variables = project.variables();
    for (file, own) in project.files.iter().enumerate() {
        let scoping = own.semantic.scoping();
        for symbol in scoping.symbol_ids() {
            let Some((_, schema)) = checked_environment(project, graph, file, symbol) else {
                continue;
            };
            let at = scoping.symbol_span(symbol).start;
            for name in keys(graph, &schema) {
                let location = || project.line(file, at);
                variables.entry(name.into()).or_insert_with(location);
            }
        }
    }
    variables
}

impl<'a> Translator<'_, 'a> {
    pub fn environment_place(&self, file: FileId, symbol: SymbolId) -> Option<Term> {
        let (_, schema) = checked_environment(self.project, self.graph, file, symbol)?;
        let call = constant_call(0, &Resolved::Local(file, symbol))?;
        Some(self.with_dates(Term::place(call, Kind::Item), &schema))
    }

    pub fn schema_place(&self, index: NodeIndex, place: &Resolved) -> Result<Option<Term>> {
        let Some(schema) = schema_of(self.graph, index) else {
            return Ok(None);
        };
        if let Some(problem) = problem(self.project, self.graph, schema) {
            return stop(problem);
        }
        Ok(constant_call(index, place).map(|call| Term {
            constant: schema.clone(),
            ..Term::place(call, Kind::Schema)
        }))
    }

    pub fn inline_schema(&self, span: Span) -> Result<Option<Term>> {
        let Some(site) = self.project.schema_site(self.file, span) else {
            return Ok(None);
        };
        let mut schemas = self.graph.schemas.iter();
        let found = schemas.find(|(own, _)| *own == site);
        match found.and_then(|(_, value)| index_of(self.graph, value)) {
            Some(index) => self.schema_place(index, &Resolved::Default(self.file)),
            None => Ok(None),
        }
    }

    pub fn known_schema(&self, value: &Value) -> Result<Option<Term>> {
        match self.graph.item(value) {
            Item::Node(index, _) => self.schema_place(index, &Resolved::Default(self.file)),
            _ => Ok(None),
        }
    }

    pub fn zod_name(&self, callee: &Expression<'a>) -> Option<String> {
        if let Some((package, name)) = self.imported(callee) {
            return is_zod(&package, &name).then_some(name);
        }
        let Expression::StaticMemberExpression(member) = callee.get_inner_expression() else {
            return None;
        };
        let (package, name) = self.imported(&member.object)?;
        let is_all = matches!(&*name, "*" | "default" | "z");
        (is_all && is_zod(&package, &name)).then(|| member.property.name.to_string())
    }

    pub fn zod_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let Some(name) = self.zod_name(&call.callee) else {
            return Ok(None);
        };
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let error = ERRORS.iter().find(|(own, ..)| *own == name);
        match (error, arguments.as_slice()) {
            (Some((_, method, kind)), [error]) => {
                let error = self.value(error)?;
                match error.kind {
                    Kind::Error | Kind::SchemaError => {
                        Ok(Some(Term::new(format!("{}.{method}()", error.code), *kind)))
                    }
                    _ => stop(format!("calls {}", self.snippet(&call.callee))),
                }
            }
            (None, [schema, value]) => {
                let schema = self.value(schema)?;
                match schema.kind {
                    Kind::Schema => self.checked_with(&schema, &name, value),
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    pub fn schema_method(
        &mut self,
        object: &Term,
        method: &str,
        call: &CallExpression<'a>,
    ) -> Result<Option<Term>> {
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        match (object.kind, method, arguments.as_slice()) {
            (Kind::Schema, _, [value]) => self.checked_with(object, method, value),
            (Kind::Error | Kind::SchemaError, "flatten" | "format", []) => Ok(Some(Term::new(
                format!("{}.{method}_error()", object.code),
                Kind::Owned,
            ))),
            (Kind::Error | Kind::SchemaError, "flatten" | "format", _) => {
                stop("changes the messages of zod")
            }
            _ => Ok(None),
        }
    }

    pub fn zod_constant(&self, member: &StaticMemberExpression<'a>) -> Option<Term> {
        let is_code = |name: Option<String>| name.is_some_and(|name| name == "ZodIssueCode");
        let is_never = || {
            let (package, name) = self.imported(&member.object)?;
            (is_zod(&package, &name) && member.property.name == "NEVER").then_some(())
        };
        match is_code(self.zod_name(&member.object)) {
            true => Some(Term::constant(member.property.name.as_str().into())),
            false => is_never().map(|()| Term::undefined()),
        }
    }

    pub fn holds_issues(&mut self, list: &Expression<'a>) -> bool {
        let Some(Part::Static(member)) = part(list) else {
            return false;
        };
        let is_named = member.property.name == "issues";
        is_named
            && matches!(self.value(&member.object), Ok(args) if args.kind == Kind::Fields(REFINEMENT))
    }

    pub fn schema_effect(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let (Some(Part::Static(callee)), [value]) = (part(&call.callee), arguments.as_slice())
        else {
            return Ok(None);
        };
        let Ok(object) = self.value(&callee.object) else {
            return Ok(None);
        };
        let method = match (object.kind, callee.property.name.as_str()) {
            (Kind::Fields(REFINEMENT), "addIssue") => "add_issue",
            (Kind::Refinement, "push") => "push_issue",
            _ => "",
        };
        match object {
            args if !method.is_empty() => {
                let issue = self.value(value)?;
                let issue = self.json(&issue, false)?;
                Ok(Some(format!("{}.{method}(json!({issue}));", args.code)))
            }
            schema if schema.kind == Kind::Schema => {
                let code = self.check_call(&schema, &callee.property.name, value)?;
                Ok(code.map(|code| format!("{code};")))
            }
            _ => Ok(None),
        }
    }

    fn checked_with(
        &mut self,
        schema: &Term,
        method: &str,
        value: &Expression<'a>,
    ) -> Result<Option<Term>> {
        let Some(code) = self.check_call(schema, method, value)? else {
            return Ok(None);
        };
        Ok(Some(match code.ends_with('?') {
            true => self.with_dates(Term::new(code, Kind::Owned), &schema.constant),
            false => Term {
                constant: schema.constant.clone(),
                ..Term::new(code, Kind::Fields(PARSED))
            },
        }))
    }

    fn check_call(
        &mut self,
        schema: &Term,
        method: &str,
        value: &Expression<'a>,
    ) -> Result<Option<String>> {
        let throws = match method {
            "parse" | "parseAsync" => true,
            "safeParse" | "safeParseAsync" => false,
            _ => return Ok(None),
        };
        let term = self.value(value)?;
        let value = match term.kind {
            Kind::Dated => self.reference(&term)?,
            _ => self.by_reference(&term)?,
        };
        if value.contains("iso") && holds_strict_date(self.graph, &schema.constant) {
            return stop("checks a date with zod");
        }
        if !throws {
            return Ok(Some(format!("{}.safe_parse({value})", schema.code)));
        }
        self.must_throw()?;
        Ok(Some(format!("{}.parse({value})?", schema.code)))
    }

    pub fn with_dates(&self, term: Term, schema: &Value) -> Term {
        if is_date(self.project, self.graph, schema) && !can_be_missing(self.graph, schema) {
            return self.date_of(&term);
        }
        match holds_date(self.project, self.graph, schema) {
            true => Term {
                kind: Kind::Dated,
                constant: schema.clone(),
                ..term
            },
            false => term,
        }
    }

    pub fn date_of(&self, term: &Term) -> Term {
        let code = match term.code.ends_with(')') || !term.is_place {
            true => bare(&term.code).to_string(),
            false => format!("&{}", term.code),
        };
        Term::new(format!("time_of({code})"), Kind::Date)
    }

    pub fn dated_member(&self, object: &Term, key: &str) -> Result<Term> {
        if is_date(self.project, self.graph, &object.constant) {
            return stop(format!("reads `{key}` of a date"));
        }
        if is_changed(self.graph, &object.constant) {
            return stop(format!("reads `{key}` of a changed value with dates"));
        }
        let term = Term {
            is_place: object.is_place,
            ..Term::new(
                format!("{}.prop({})", object.code, crate::rust::quote(key)),
                Kind::Json,
            )
        };
        Ok(match part_of(self.graph, &object.constant, key) {
            Some(part) => self.with_dates(term, part),
            None if key == "length" => return stop("reads the length of a list with dates"),
            None => term,
        })
    }

    pub fn is_checked(&self, term: &Term) -> bool {
        self.checked.is_some() && matches!(term.code.as_str(), "value" | "args.value")
    }

    pub fn holds_date(&self, term: &Term) -> bool {
        holds_date(self.project, self.graph, &term.constant)
    }

    pub fn is_optional_date(&self, term: &Term) -> bool {
        term.kind == Kind::Dated && is_date(self.project, self.graph, &term.constant)
    }

    pub fn as_date(&self, term: Term) -> Term {
        match self.is_optional_date(&term) {
            true => self.date_of(&term),
            false => term,
        }
    }
}
