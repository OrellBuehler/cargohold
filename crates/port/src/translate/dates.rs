use oxc::{
    ast::ast::{AssignmentExpression, CallExpression, Expression},
    syntax::operator::AssignmentOperator,
};

use super::{
    Kind, Part, Result, Term, Translator, callbacks::only_expressions, part, stop, values::bare,
};
use crate::rust::snake;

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

impl<'a> Translator<'_, 'a> {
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
