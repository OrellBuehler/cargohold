use oxc::{
    ast::ast::{Argument, BindingPattern, Expression},
    span::GetSpan,
};
use serde_json::Value;

use super::{
    Body, Kind, Output, Result, Source, Stop, Term, Translator,
    calls::single,
    conditions::Condition,
    mentions, passed, statement_end, stop,
    values::{bare, boolean},
    waits::WAITS_IN_CALLBACK,
};

pub struct Items {
    name: String,
    shown: String,
    index: Option<String>,
}

impl Items {
    pub fn counted(&self) -> &'static str {
        match self.index {
            Some(_) => ".zip(0i64..)",
            None => "",
        }
    }

    fn pattern(&self) -> String {
        match &self.index {
            Some(index) => format!("({}, {index})", self.shown),
            None => self.shown.clone(),
        }
    }

    pub fn borrowed(&self, is_owned: bool) -> String {
        match (&self.index, is_owned) {
            (Some(index), true) if self.shown != "_" => format!("&(ref {}, {index})", self.name),
            (Some(index), _) => format!("&({}, {index})", self.shown),
            (None, _) => self.shown.clone(),
        }
    }

    pub fn alone(&self) -> String {
        match self.index {
            Some(_) => format!(".map(|({0}, _)| {0})", self.name),
            None => String::new(),
        }
    }
}

pub const FAILS_IN_CALLBACK: &str = "calls something that can fail inside of a list callback";

pub fn can_fail(code: &str) -> bool {
    let mut rest = code;
    while let Some(at) = rest.find(['"', '?', '(']) {
        let (before, after) = rest.split_at(at);
        rest = &after[1..];
        let end = match after.as_bytes()[0] {
            b'?' => return true,
            b'"' if before.ends_with("r#") => rest.find("\"#").map(|end| end + 2),
            b'"' => {
                let mut is_escaped = false;
                let end = rest.bytes().position(|letter| {
                    let ends = letter == b'"' && !is_escaped;
                    is_escaped = letter == b'\\' && !is_escaped;
                    ends
                });
                end.map(|end| end + 1)
            }
            _ if before.ends_with("run") => Some(statement_end(rest)),
            _ => Some(0),
        };
        rest = &rest[end.unwrap_or(rest.len())..];
    }
    false
}

impl<'a> Translator<'_, 'a> {
    pub fn visited(
        &mut self,
        callback: &Expression<'a>,
        kind: Kind,
        all: &Term,
        work: impl FnOnce(&mut Self, &[Term]) -> Result<String>,
    ) -> Result<(String, Items)> {
        let name = self.name(parameter_name(
            self.function_at(callback).as_ref(),
            0,
            "item",
        ));
        let index = self.name(parameter_name(
            self.function_at(callback).as_ref(),
            1,
            "index",
        ));
        let terms = [
            Term::place(&*name, kind),
            Term::place(&*index, Kind::Integer),
            all.clone(),
        ];
        let code = self.inside_callback(|own| work(own, &terms));
        self.names.remove(&name);
        self.names.remove(&index);
        let code = passed(bare(&code?), &name);
        if can_fail(&code) {
            return stop(FAILS_IN_CALLBACK);
        }
        let index = mentions(&code, &index).then_some(index);
        let shown = match mentions(&code, &name) {
            true => name.clone(),
            false => "_".into(),
        };
        Ok((code, Items { name, shown, index }))
    }

    pub fn called<T>(
        &mut self,
        callback: &Expression<'a>,
        given: &[Term],
        work: impl FnOnce(&mut Self, &Source<'a>) -> Result<T>,
    ) -> Result<T> {
        let unknown = |own: &Self| stop(format!("calls a list with {}", own.snippet(callback)));
        if let Some(source) = self.function_at(callback) {
            self.bind_given(&source, given)?;
            return work(self, &source);
        }
        if self.is_global(callback) || self.package_function(callback).is_some() {
            return unknown(self);
        }
        let (mut inner, source) = match self.is_made(callback) {
            true => self.made_by(callback)?,
            false => self.helper_at(callback)?,
        };
        if !inner.first.is_empty() {
            return unknown(self);
        }
        inner.bind_given(&source, given)?;
        let result = work(&mut inner, &source)?;
        self.absorb(inner);
        Ok(result)
    }

    fn bind_given(&mut self, source: &Source<'a>, given: &[Term]) -> Result<()> {
        if source.is_async || source.parameters.rest.is_some() {
            return stop("calls a list with an unusual function");
        }
        for (at, parameter) in source.parameters.items.iter().enumerate() {
            let term = given.get(at).cloned().unwrap_or_else(Term::undefined);
            let term = match &parameter.initializer {
                Some(default) => self.with_default(term, default, &parameter.pattern),
                None => Ok(term),
            };
            self.bind(&parameter.pattern, term);
        }
        Ok(())
    }

    pub fn steps(&mut self, source: &Source<'a>, output: Output) -> Result<String> {
        let mode = self.mode.clone();
        self.mode.throws = false;
        self.mode.fills_output = false;
        let names = self.names.clone();
        let lent = std::mem::replace(&mut self.lent, names);
        let code = self.body(source.body, output);
        self.lent = lent;
        self.mode = mode;
        Ok(format!("{{\n{}\n}}", code?))
    }

    fn tried(&mut self, object: &Term, method: &str, callback: &Expression<'a>) -> Result<Term> {
        self.must_throw()?;
        let (function, kind) = match method {
            "every" => ("try_all", Kind::Bool),
            "filter" => ("try_filter", Kind::Owned),
            "find" => ("try_find", Kind::Owned),
            "findIndex" => ("try_find_index", Kind::Integer),
            "some" => ("try_any", Kind::Bool),
            _ => return stop(FAILS_IN_CALLBACK),
        };
        let list = self.listed(object);
        let list = self.reference(&list)?;
        let source = self.function_at(callback);
        let name = self.name(parameter_name(source.as_ref(), 0, "item"));
        let index = self.name(parameter_name(source.as_ref(), 1, "index"));
        let given = [
            Term::place(&*name, Kind::Item),
            Term::place(&*index, Kind::Integer),
        ];
        let is_longer = source.is_some_and(|source| single(source.body).is_none());
        let mode = self.mode.clone();
        let code = self.inside_callback(|own| match is_longer {
            true => own.called(callback, &given, |own, source| {
                own.mode.fills_output = false;
                let names = own.names.clone();
                let lent = std::mem::replace(&mut own.lent, names);
                let code = own.body(source.body, Output::Condition);
                own.lent = lent;
                Ok(format!("{{\n{}\n}}", code?))
            }),
            false => Ok(format!("Ok({})", own.test(callback, &given)?.into_code())),
        });
        self.mode = mode;
        self.names.remove(&name);
        self.names.remove(&index);
        let code = passed(&code?, &name);
        let shown = |own: &str| match mentions(&code, own) {
            true => own.to_string(),
            false => "_".into(),
        };
        let (name, index) = (shown(&name), shown(&index));
        Ok(Term::new(
            format!("{list}.{function}(|{name}, {index}| {code})?"),
            kind,
        ))
    }

    pub fn test(&mut self, callback: &Expression<'a>, given: &[Term]) -> Result<Condition> {
        if self.is_global(callback) || self.is_global_member(callback) {
            let test = self.converted(callback, given)?;
            return self.truthy(&test);
        }
        if self.is_own_function(callback) {
            let term = self.call_with(callback, given)?;
            return self.truthy(&term);
        }
        self.called(callback, given, |own, source| {
            if let Some(body) = single(source.body) {
                return own.condition(body);
            }
            if let Body::Statements(statements) = source.body
                && let Some(condition) = own.guarded(statements, true)?
            {
                return Ok(condition);
            }
            own.steps(source, Output::Condition).map(Condition::new)
        })
    }

    pub fn converted(&mut self, callback: &Expression<'a>, given: &[Term]) -> Result<Term> {
        if self.is_global(callback) || self.is_global_member(callback) {
            let item = &self.with_item_count(given[0].clone(), callback)?;
            let name = self.snippet(callback);
            return match name.as_str() {
                "`encodeURIComponent`" | "`parseFloat`" => {
                    let item = self.by_reference(item)?;
                    let (function, kind) = match name.as_str() {
                        "`parseFloat`" => ("parse_float", Kind::Number),
                        _ => ("encode_uri_component", Kind::Text),
                    };
                    Ok(Term::new(format!("{function}({item})"), kind))
                }
                "`Boolean`" => Ok(boolean(self.truthy(item)?.into_code())),
                "`Number`" => Ok(Term::new(self.number(item)?, Kind::Number)),
                "`String`" => Ok(Term::new(self.text(item)?, Kind::Text)),
                "`isFinite`" | "`isNaN`" | "`Number.isFinite`" | "`Number.isInteger`"
                | "`Number.isNaN`" => self.number_test(name.trim_matches('`'), item),
                _ => stop(format!("calls a list with {}", self.snippet(callback))),
            };
        }
        if self.is_own_function(callback) {
            return self.call_with(callback, given);
        }
        self.called(callback, given, |own, source| match single(source.body) {
            Some(body) => own.value(body),
            None => {
                let code = own.steps(source, Output::FieldValue)?;
                Ok(Term::new(code, Kind::Owned))
            }
        })
    }

    pub fn sorted(&mut self, list: &str, order: &Expression<'a>) -> Result<String> {
        let names = self.names.clone();
        match self.compared_by(order, Kind::Item, false) {
            Err(stop) if self.can_try(&stop) => {
                self.names = names;
                self.must_throw()?;
                let order = self.compared_by(order, Kind::Item, true)?;
                Ok(format!("{list}.try_sorted({order})?"))
            }
            order => Ok(format!("{list}.sorted({})", order?)),
        }
    }

    pub fn sorted_documents(&mut self, list: &str, order: &Expression<'a>) -> Result<String> {
        let names = self.names.clone();
        match self.compared_by(order, Kind::Object, false) {
            Err(stop) if self.can_try(&stop) => {
                self.names = names;
                self.must_throw()?;
                let order = self.compared_by(order, Kind::Object, true)?;
                Ok(format!("try_sort_documents(&mut {list}, {order})?;"))
            }
            order => Ok(format!("sort_documents(&mut {list}, {});", order?)),
        }
    }

    fn compared_by(
        &mut self,
        order: &Expression<'a>,
        kind: Kind,
        can_throw: bool,
    ) -> Result<String> {
        let source = self.function_at(order);
        let one = self.name(parameter_name(source.as_ref(), 0, "one"));
        let two = self.name(parameter_name(source.as_ref(), 1, "two"));
        let given = [Term::place(&*one, kind), Term::place(&*two, kind)];
        if let Expression::StaticMemberExpression(member) = order.get_inner_expression()
            && member.property.name == "compare"
            && let Ok(collator) = self.value(&member.object)
            && collator.kind == Kind::Collator
        {
            return Ok(format!(
                "|{one}, {two}| {}.compare({one}, {two})",
                collator.code
            ));
        }
        let code = self.inside_callback(|own| {
            own.called(order, &given, |own, source| {
                if can_throw {
                    own.mode.fills_output = false;
                    let names = own.names.clone();
                    let lent = std::mem::replace(&mut own.lent, names);
                    let code = own.body(source.body, Output::Number);
                    own.lent = lent;
                    return match single(source.body) {
                        Some(_) => code,
                        None => Ok(format!("{{\n{}\n}}", code?)),
                    };
                }
                if single(source.body).is_none() {
                    return own.steps(source, Output::Number);
                }
                let mode = std::mem::take(&mut own.mode);
                let code = own.body(source.body, Output::Number);
                own.mode = mode;
                code
            })
        });
        self.names.remove(&one);
        self.names.remove(&two);
        let code = passed(&passed(bare(&code?), &one), &two);
        if can_fail(&code) && !can_throw {
            return stop(FAILS_IN_CALLBACK);
        }
        Ok(format!("|{one}, {two}| {code}"))
    }

    fn or_tried(
        &mut self,
        object: &Term,
        method: &str,
        callback: &Expression<'a>,
        work: impl FnOnce(&mut Self) -> Result<Term>,
    ) -> Result<Term> {
        let names = self.names.clone();
        match work(self) {
            Err(stop) if self.can_try(&stop) => {
                self.names = names;
                self.tried(object, method, callback)
            }
            result => result,
        }
    }

    fn can_try(&self, stop: &Stop) -> bool {
        match stop {
            Stop::Reason(reason) => reason.text == FAILS_IN_CALLBACK,
            Stop::Throws => self.mode.throws,
            _ => false,
        }
    }

    pub fn any_or_all(
        &mut self,
        object: &Term,
        callback: &Expression<'a>,
        is_all: bool,
    ) -> Result<Condition> {
        let method = if is_all { "every" } else { "some" };
        let names = self.names.clone();
        match self.any_or_all_simply(object, callback, is_all) {
            Err(stop) if self.can_try(&stop) => {
                self.names = names;
                let term = self.tried(object, method, callback)?;
                self.truthy(&term)
            }
            result => result,
        }
    }

    fn any_or_all_simply(
        &mut self,
        object: &Term,
        callback: &Expression<'a>,
        is_all: bool,
    ) -> Result<Condition> {
        let items = match &object.constant {
            Value::Array(items) => Some(items.iter().cloned().map(Term::constant).collect()),
            _ => match self.known_items(object) {
                Some(items) => Some(items.into_iter().collect::<Result<Vec<_>>>()?),
                None => None,
            },
        };
        if let Some(items) = items {
            let mut all = Condition::constant(is_all);
            for (at, item) in items.into_iter().enumerate() {
                let given = [item, Term::constant(at.into()), object.clone()];
                let own = self.test(callback, &given)?;
                all = match is_all {
                    true => all.and(own),
                    false => all.or(own),
                };
            }
            return Ok(all);
        }
        let method = if is_all { "all" } else { "any" };
        let is_documents = object.kind == Kind::Documents;
        let (kind, all) = match is_documents {
            true => (Kind::Object, object.clone()),
            false => (Kind::Item, Term::place("items", Kind::Item)),
        };
        let (test, items) = self.visited(callback, kind, &all, |own, given| {
            Ok(own.test(callback, given)?.into_code())
        })?;
        let (counted, pattern) = (items.counted(), items.pattern());
        Ok(Condition::new(match is_documents {
            true => format!(
                "{}.iter(){counted}.{method}(|{pattern}| {test})",
                object.code
            ),
            false => format!(
                "{}.list().is_some_and(|items| items.iter(){counted}.{method}(|{pattern}| {test}))",
                self.reference(object)?
            ),
        }))
    }

    pub fn list(&mut self, object: &Term, method: &str, callback: &Expression<'a>) -> Result<Term> {
        if matches!(method, "flatMap" | "map") {
            let drops = self.dropping.take_if(|own| *own == callback.span());
            let drops = drops.is_some();
            let term = match self.function_at(callback) {
                Some(source) if source.is_async || single(source.body).is_none() => {
                    self.mapped(object, &source, drops)?
                }
                source => {
                    let names = self.names.clone();
                    match (self.all_converted(object, callback, drops), source) {
                        (Err(Stop::Reason(reason)), source)
                            if [FAILS_IN_CALLBACK, WAITS_IN_CALLBACK]
                                .iter()
                                .any(|known| reason.text == *known)
                                && !self.is_in_callback =>
                        {
                            self.names = names;
                            match source {
                                Some(source) => self.mapped(object, &source, drops)?,
                                None => self.mapped_by_own(object, callback, drops)?,
                            }
                        }
                        (result, _) => result?,
                    }
                }
            };
            return Ok(match method {
                "map" => term,
                _ => Term::new(format!("{}.flat()", term.code), Kind::Owned),
            });
        }
        self.or_tried(object, method, callback, |own| {
            own.found_by(object, method, callback)
        })
    }

    fn found_by(&mut self, object: &Term, method: &str, callback: &Expression<'a>) -> Result<Term> {
        let is_documents = object.kind == Kind::Documents;
        let (kind, all) = match is_documents {
            true => (Kind::Object, object.clone()),
            false => (Kind::Item, Term::place("items", Kind::Item)),
        };
        let (test, items) = self.visited(callback, kind, &all, |own, given| {
            Ok(own.test(callback, given)?.into_code())
        })?;
        let is_owned = is_documents && !object.is_place;
        let (counted, alone) = (items.counted(), items.alone());
        let borrowed = items.borrowed(is_owned);
        if method == "findIndex" {
            let position = format!("position(|{}| {test})", items.pattern());
            let code = match is_documents {
                true => format!("{}.iter(){counted}.{position}", object.code),
                false => format!(
                    "{}.list().and_then(|items| items.iter(){counted}.{position})",
                    self.reference(object)?
                ),
            };
            let code = format!("{code}.map_or(-1, |at| at as i64)");
            return Ok(Term::new(code, Kind::Integer));
        }
        if method == "findLast" && items.index.is_some() {
            return stop("counts the items of a list from its end");
        }
        let find = match method {
            "findLast" => "rfind",
            _ => "find",
        };
        let iter = if is_owned { "into_iter" } else { "iter" };
        let own = &object.code;
        Ok(match (method, is_documents, is_owned) {
            ("find" | "findLast", true, _) => Term::new(
                format!("{own}.{iter}(){counted}.{find}(|{borrowed}| {test}){alone}"),
                Kind::Optional,
            ),
            ("find" | "findLast", false, _) => Term::new(
                format!(
                    "{}.list().and_then(|items| items.iter(){counted}.{find}(|{borrowed}| {test}){alone})",
                    self.reference(object)?
                ),
                Kind::Json,
            ),
            (_, true, true) => Term::new(
                format!(
                    "{own}.into_iter(){counted}.filter(|{borrowed}| {test}){alone}.collect::<Vec<_>>()"
                ),
                Kind::Documents,
            ),
            (_, true, false) => Term::new(
                format!(
                    "{own}.iter(){counted}.filter(|{borrowed}| {test}){alone}.cloned().collect::<Vec<_>>()"
                ),
                Kind::Documents,
            ),
            (_, false, _) => Term::new(
                format!(
                    "{}.list().map(|items| items.iter(){counted}.filter(|{borrowed}| {test}){alone}.cloned().collect::<Value>())",
                    self.reference(object)?
                ),
                Kind::Owned,
            ),
        })
    }

    fn all_converted(
        &mut self,
        object: &Term,
        callback: &Expression<'a>,
        drops: bool,
    ) -> Result<Term> {
        if let Some(items) = self.known_items(object) {
            let mut all = Vec::new();
            for (at, item) in items.into_iter().enumerate() {
                let given = [item?, Term::constant(at.into()), object.clone()];
                let term = self.converted(callback, &given)?;
                all.push(match drops {
                    true => self.json_option(&term, false)?,
                    false => self.json(&term, false)?,
                });
            }
            if drops {
                return Ok(present(&all));
            }
            return Ok(Term::new(
                format!("json!([{}])", all.join(", ")),
                Kind::Owned,
            ));
        }
        let is_documents = object.kind == Kind::Documents;
        let (kind, all) = match is_documents {
            true => (Kind::Object, object.clone()),
            false => (Kind::Item, Term::place("items", Kind::Item)),
        };
        let (value, items) = self.visited(callback, kind, &all, |own, given| {
            let term = own.converted(callback, given)?;
            own.json_option(&term, !is_documents)
        })?;
        let (counted, pattern) = (items.counted(), items.pattern());
        let map = if drops { "filter_map" } else { "map" };
        Ok(match is_documents {
            true => Term::new(
                format!(
                    "{}.iter(){counted}.{map}(|{pattern}| {value}).collect::<Value>()",
                    object.code
                ),
                Kind::Item,
            ),
            false => Term::new(
                format!(
                    "{}.list().map(|items| items.iter(){counted}.{map}(|{pattern}| {value}).collect::<Value>())",
                    self.reference(object)?
                ),
                Kind::Owned,
            ),
        })
    }

    pub fn inside_callback<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let is_in_callback = std::mem::replace(&mut self.is_in_callback, true);
        let jumps = std::mem::take(&mut self.jumps);
        let result = work(self);
        self.jumps = jumps;
        self.is_in_callback = is_in_callback;
        result
    }
}

pub fn present(items: &[String]) -> Term {
    let items = items.join(", ");
    Term::new(
        format!("[{items}].into_iter().flatten().collect::<Value>()"),
        Kind::Item,
    )
}

fn parameter_name<'a>(source: Option<&Source<'a>>, at: usize, default: &'a str) -> &'a str {
    let parameter = source.and_then(|source| source.parameters.items.get(at));
    match parameter.map(|parameter| &parameter.pattern) {
        Some(BindingPattern::BindingIdentifier(name)) => name.name.as_str(),
        _ => default,
    }
}

pub fn only_expressions<'e, 'a>(arguments: &'e [Argument<'a>]) -> Option<Vec<&'e Expression<'a>>> {
    arguments.iter().map(Argument::as_expression).collect()
}
