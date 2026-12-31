use oxc::{
    ast::{
        AstKind,
        ast::{
            AssignmentExpression, CallExpression, Expression, FormalParameter, TSPropertySignature,
            TSSignature, TSType, TSTypeName,
        },
    },
    semantic::SymbolId,
    syntax::operator::{AssignmentOperator, LogicalOperator},
};

use super::{
    Kind, Nothing, Part, Result, Term, Translator,
    callbacks::only_expressions,
    can_fail,
    maybe::{first_of, optional},
    part, stop,
    values::bare,
};
use crate::{
    json,
    project::{FileId, Project},
    rust::snake,
};

const MAX_STEPS: usize = 8;

const PARTS: &[(&str, usize)] = &[
    ("Date", 1),
    ("FullYear", 3),
    ("Hours", 4),
    ("Milliseconds", 1),
    ("Minutes", 3),
    ("Month", 2),
    ("Seconds", 2),
];

fn part_of(method: &str, verb: &str) -> Option<usize> {
    let name = method.strip_prefix(verb)?;
    let name = name.strip_prefix("UTC").unwrap_or(name);
    let (_, count) = PARTS.iter().find(|(own, _)| *own == name)?;
    Some(*count)
}

pub fn is_date(term: &Term) -> bool {
    matches!(term.kind, Kind::Date | Kind::MaybeDate(_))
}

pub fn is_kept(term: &Term) -> bool {
    matches!(
        term.kind,
        Kind::Entry | Kind::Item | Kind::Json | Kind::Optional | Kind::Owned | Kind::Scalar
    )
}

pub fn certain(date: &Term) -> Term {
    Term::new(format!("{}.unwrap_or(f64::NAN)", date.code), Kind::Date)
}

pub fn is_fixed_date(value: &Expression) -> bool {
    let Expression::NewExpression(new) = value.get_inner_expression() else {
        return false;
    };
    let is_date = matches!(&new.callee, Expression::Identifier(name) if name.name == "Date");
    is_date
        && !new.arguments.is_empty()
        && new.arguments.iter().all(|argument| {
            matches!(
                argument
                    .as_expression()
                    .map(Expression::get_inner_expression),
                Some(Expression::NumericLiteral(_) | Expression::StringLiteral(_))
            )
        })
}

fn needs_date(method: &str) -> bool {
    part_of(method, "get").is_some()
        || matches!(
            method,
            "getDay"
                | "getTime"
                | "getTimezoneOffset"
                | "getUTCDay"
                | "toDateString"
                | "toISOString"
                | "toLocaleDateString"
                | "toLocaleTimeString"
                | "toUTCString"
        )
}

fn date_type(own: &TSType) -> Option<Kind> {
    match own {
        TSType::TSTypeReference(own) => match &own.type_name {
            TSTypeName::IdentifierReference(name) if name.name == "Date" => Some(Kind::Date),
            _ => None,
        },
        TSType::TSParenthesizedType(own) => date_type(&own.type_annotation),
        TSType::TSUnionType(own) => {
            let (mut can_be_null, mut can_be_undefined, mut date) = (false, false, None);
            for one in &own.types {
                match one {
                    TSType::TSNullKeyword(_) => can_be_null = true,
                    TSType::TSUndefinedKeyword(_) => can_be_undefined = true,
                    one => date = Some(date_type(one)?),
                }
            }
            let date = date?;
            Some(match (can_be_null, can_be_undefined) {
                (true, true) => Kind::MaybeDate(Nothing::Either),
                (true, false) => Kind::MaybeDate(Nothing::Null),
                (false, true) => Kind::MaybeDate(Nothing::Undefined),
                (false, false) => date,
            })
        }
        _ => None,
    }
}

fn or_undefined(kind: Kind) -> Kind {
    match kind {
        Kind::MaybeDate(Nothing::Null) => Kind::MaybeDate(Nothing::Either),
        Kind::Date => Kind::MaybeDate(Nothing::Undefined),
        kind => kind,
    }
}

impl<'a> Project<'a> {
    pub fn date_given(
        &self,
        file: FileId,
        given: &'a FormalParameter<'a>,
        key: Option<&str>,
    ) -> Option<Kind> {
        let own = &given.type_annotation.as_ref()?.type_annotation;
        let Some(key) = key else {
            let kind = date_type(own)?;
            return Some(if given.optional {
                or_undefined(kind)
            } else {
                kind
            });
        };
        let member = self.member_type(file, own, key, 0)?;
        let kind = date_type(&member.type_annotation.as_ref()?.type_annotation)?;
        Some(if member.optional {
            or_undefined(kind)
        } else {
            kind
        })
    }

    fn member_type(
        &self,
        file: FileId,
        own: &'a TSType<'a>,
        key: &str,
        steps: usize,
    ) -> Option<&'a TSPropertySignature<'a>> {
        let find = |members: &'a [TSSignature<'a>]| {
            members.iter().find_map(|member| match member {
                TSSignature::TSPropertySignature(own) if json::key(&own.key)? == key => {
                    Some(&**own)
                }
                _ => None,
            })
        };
        match own {
            TSType::TSTypeLiteral(own) => find(&own.members),
            TSType::TSParenthesizedType(own) => {
                self.member_type(file, &own.type_annotation, key, steps)
            }
            TSType::TSIntersectionType(own) => {
                let mut types = own.types.iter();
                types.find_map(|own| self.member_type(file, own, key, steps))
            }
            TSType::TSTypeReference(own) if steps < MAX_STEPS => {
                let TSTypeName::IdentifierReference(name) = &own.type_name else {
                    return None;
                };
                let semantic = &self.files[file].semantic;
                let scoping = semantic.scoping();
                let symbol = scoping.get_reference(name.reference_id()).symbol_id()?;
                match semantic.nodes().kind(scoping.symbol_declaration(symbol)) {
                    AstKind::TSTypeAliasDeclaration(own) => {
                        self.member_type(file, &own.type_annotation, key, steps + 1)
                    }
                    AstKind::TSInterfaceDeclaration(own) => find(&own.body.body),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

fn maybe_date(term: &Term) -> bool {
    is_date(term) || term.is_nothing() || term.kind == Kind::Constant && term.constant.is_null()
}

fn makes_date(value: &Expression) -> bool {
    match value.get_inner_expression() {
        Expression::NewExpression(new) => {
            matches!(&new.callee, Expression::Identifier(name) if name.name == "Date")
        }
        _ => false,
    }
}

pub fn is_nothing(value: &Expression) -> bool {
    match value.get_inner_expression() {
        Expression::NullLiteral(_) => true,
        Expression::Identifier(name) => name.name == "undefined",
        _ => false,
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn date_variable(&self, symbol: SymbolId, first: &Term) -> Option<Kind> {
        optional(first).filter(|_| maybe_date(first))?;
        let semantic = &self.project.files[self.file].semantic;
        let node = semantic.scoping().symbol_declaration(symbol);
        let AstKind::VariableDeclarator(own) = semantic.nodes().kind(node) else {
            return None;
        };
        if let Some(declared) = &own.type_annotation {
            let kind = date_type(&declared.type_annotation)?;
            return match (kind, first.kind) {
                (Kind::Date, Kind::Date) => None,
                (Kind::Date, _) => Some(Kind::MaybeDate(Nothing::Undefined)),
                _ => Some(kind),
            };
        }
        let mut kinds = Vec::new();
        for reference in semantic.symbol_references(symbol) {
            if !reference.is_write() {
                continue;
            }
            let AstKind::AssignmentExpression(assignment) =
                semantic.nodes().parent_kind(reference.node_id())
            else {
                return None;
            };
            if !makes_date(&assignment.right) && !is_nothing(&assignment.right) {
                return None;
            }
            kinds.push(makes_date(&assignment.right));
        }
        let nothing = match first.kind {
            Kind::Constant => Nothing::Null,
            Kind::Undefined => Nothing::Undefined,
            _ => Nothing::Either,
        };
        let is_date = is_date(first) || kinds.contains(&true);
        let is_missing = !(first.kind == Kind::Date) || kinds.contains(&false);
        (is_date && is_missing).then_some(Kind::MaybeDate(nothing))
    }

    pub fn compared_date(
        &mut self,
        symbol: SymbolId,
        init: &Expression<'a>,
    ) -> Result<Option<Term>> {
        let Expression::LogicalExpression(logical) = init.get_inner_expression() else {
            return Ok(None);
        };
        if logical.operator != LogicalOperator::And || !makes_date(&logical.right) {
            return Ok(None);
        }
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let is_compared = semantic.symbol_references(symbol).any(|reference| {
            matches!(nodes.parent_kind(reference.node_id()), AstKind::BinaryExpression(own)
                if own.operator.is_compare() || own.operator.is_arithmetic())
        });
        if !is_compared {
            return Ok(None);
        }
        let test = self.condition(&logical.left)?.into_code();
        let date = self.value(&logical.right)?;
        let code = format!(
            "(if {test} {{ Some({}) }} else {{ None }})",
            bare(&date.code)
        );
        Ok(Some(Term::new(code, Kind::MaybeDate(Nothing::Either))))
    }

    pub fn set_date_or_nothing(
        &mut self,
        own: &Term,
        assignment: &AssignmentExpression<'a>,
    ) -> Result<String> {
        let mut value = self.value(&assignment.right)?;
        match assignment.operator {
            AssignmentOperator::Assign => {}
            AssignmentOperator::LogicalNullish | AssignmentOperator::LogicalOr => {
                value = match first_of(own, &value) {
                    Some(value) => value,
                    None => return stop("keeps a value in place of a date"),
                };
            }
            _ => return stop(format!("changes the variable `{}`", own.code)),
        }
        let Some(value) = optional(&value).filter(|_| maybe_date(&value)) else {
            return stop("keeps a value in place of a date");
        };
        self.changed.insert(own.code.clone());
        Ok(format!("{} = {value};", own.code))
    }

    pub fn kept_date(
        &mut self,
        object: Term,
        method: &str,
        call: &CallExpression<'a>,
    ) -> Result<(Term, Option<Term>)> {
        let is_kept = is_kept(&object) && needs_date(method);
        if !is_kept && !matches!(object.kind, Kind::MaybeDate(_)) {
            return Ok((object, None));
        }
        let is_optional = matches!(part(&call.callee), Some(Part::Static(own)) if own.optional);
        if !is_optional {
            let date = match is_kept {
                true => {
                    let code = format!("time_of({})", self.by_reference(&object)?);
                    Term::new(code, Kind::Date)
                }
                false => certain(&object),
            };
            return Ok((date, None));
        }
        let date = match is_kept {
            true => format!("date_of({})", self.by_reference(&object)?),
            false => object.code.clone(),
        };
        let own = Term::new("own", Kind::Date);
        let Some(term) = self.text_method(&own, method, call)? else {
            return stop(format!("calls `{method}` of a date that can be missing"));
        };
        let code = self.reference(&term)?;
        let code = match code.strip_suffix("(own)?") {
            Some(name) => format!("{date}.map({name}).transpose()?"),
            None if can_fail(&code) => return stop("calls a method that can fail in a chain"),
            None if code == "own" => date,
            None => match code.strip_suffix("(own)") {
                Some("iso_date") => format!("{date}.and_then(iso_date)"),
                Some(name) => format!("{date}.map({name})"),
                None => format!("{date}.map(|own| {code})"),
            },
        };
        Ok((object, Some(Term::new(code, Kind::Scalar))))
    }

    pub fn date_of_parts(&mut self, function: &str, parts: &[&Expression<'a>]) -> Result<Term> {
        Ok(Term::new(
            format!("{function}({})", self.numbers(parts)?),
            Kind::Date,
        ))
    }

    pub fn numbers(&mut self, values: &[&Expression<'a>]) -> Result<String> {
        let mut numbers = Vec::new();
        for value in values {
            let term = self.value(value)?;
            let number = self.number(&term)?;
            numbers.push(bare(&number).to_string());
        }
        Ok(format!("[{}]", numbers.join(", ")))
    }

    pub fn date_method(
        &mut self,
        date: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let code = &date.code;
        let is_part = part_of(method, "get").is_some()
            || matches!(method, "getDay" | "getTimezoneOffset" | "getUTCDay");
        if is_part && arguments.is_empty() {
            let name = snake(method);
            return Ok(Some(Term::new(
                format!("{name}({})", bare(code)),
                Kind::Number,
            )));
        }
        let written = match method {
            "toDateString" => Some("date_text"),
            "toGMTString" | "toUTCString" => Some("utc_text"),
            _ => None,
        };
        if let Some(name) = written {
            let code = format!("{name}({})", bare(code));
            return Ok(Some(Term::new(code, Kind::Scalar)));
        }
        if method.starts_with("toLocale") {
            return self.intl_method(date, method, arguments);
        }
        if date.is_place || arguments.is_empty() {
            return Ok(None);
        }
        self.date_with(date, method, arguments)
    }

    fn date_with(
        &mut self,
        date: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        if let ("setTime", [time]) = (method, arguments) {
            let time = self.value(time)?;
            let code = format!("time_of({})", self.by_reference(&time)?);
            return Ok(Some(Term::new(code, Kind::Date)));
        }
        let Some(count) = part_of(method, "set") else {
            return Ok(None);
        };
        let given = &arguments[..arguments.len().min(count)];
        let values = self.numbers(given)?;
        let code = format!("{}({}, {values})", snake(method), bare(&date.code));
        Ok(Some(Term::new(code, Kind::Date)))
    }

    pub fn date_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let (Some(Part::Static(callee)), Some(arguments)) =
            (part(&call.callee), only_expressions(&call.arguments))
        else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if !method.starts_with("set") || arguments.is_empty() {
            return Ok(None);
        }
        let date = match self.value(&callee.object) {
            Ok(term) if term.kind == Kind::Date && term.is_place => term,
            _ => return Ok(None),
        };
        let Some(changed) = self.date_with(&date, method, &arguments)? else {
            return Ok(None);
        };
        self.changed.insert(date.code.clone());
        Ok(Some(format!("{} = {};", date.code, changed.code)))
    }

    pub fn set_date_variable(
        &mut self,
        own: &Term,
        assignment: &AssignmentExpression<'a>,
    ) -> Result<String> {
        let value = self.value(&assignment.right)?;
        if assignment.operator != AssignmentOperator::Assign || value.kind != Kind::Date {
            return stop(format!("changes the variable `{}`", own.code));
        }
        self.changed.insert(own.code.clone());
        Ok(format!("{} = {};", own.code, bare(&value.code)))
    }
}
