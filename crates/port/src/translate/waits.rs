use oxc::ast::ast::{
    Argument, ArrayExpressionElement, CallExpression, Expression, NewExpression, Statement,
    TryStatement,
};

use super::{
    Body, Kind, Local, Part, Result, Stop, Term, Translator, ends, mentions, outputs::Output, part,
    stop, values::Property, waits,
};

fn only<'a>(body: Body<'a>) -> Option<&'a Expression<'a>> {
    match body {
        Body::Value(value) => Some(value),
        Body::Statements([Statement::ExpressionStatement(statement)]) => {
            Some(&statement.expression)
        }
        Body::Statements(_) => None,
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn wait(&mut self, code: &str, kind: Kind) -> Result<Term> {
        if self.is_in_callback {
            return stop("waits inside of a list callback");
        }
        Ok(Term::new(format!("{code}.await?"), kind))
    }

    pub fn awaited(&mut self, expression: &Expression<'a>) -> Result<Term> {
        match (expression.get_inner_expression(), part(expression)) {
            (Expression::NewExpression(new), _) => match self.sleep(new)? {
                Some(term) => Ok(term),
                None => stop(format!("waits for {}", self.snippet(expression))),
            },
            (_, Some(Part::Call(call))) => match self.value(expression) {
                Ok(term) => Ok(term),
                Err(Stop::Reason(reason))
                    if reason == format!("calls {}", self.snippet(&call.callee)) =>
                {
                    stop(format!("waits for {}", self.snippet(expression)))
                }
                Err(stop) => Err(stop),
            },
            _ => self.value(expression),
        }
    }

    pub fn sleep(&mut self, new: &NewExpression<'a>) -> Result<Option<Term>> {
        match self.delayed(new) {
            Some((time, None)) => {
                let time = self.value(time)?;
                self.sleep_for(&time).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn delayed<'e>(
        &self,
        new: &'e NewExpression<'a>,
    ) -> Option<(&'e Expression<'a>, Option<&'e Expression<'a>>)>
    where
        'a: 'e,
    {
        let work = new.arguments.first().and_then(Argument::as_expression)?;
        let source = self.function_at(work)?;
        let resolve = source
            .parameters
            .items
            .first()?
            .pattern
            .get_identifier_name()?;
        if self.snippet(&new.callee) != "`Promise`" {
            return None;
        }
        let Some(Part::Call(call)) = part(only(source.body)?) else {
            return None;
        };
        let [callback, time, rest @ ..] = call.arguments.as_slice() else {
            return None;
        };
        let (callback, time) = (callback.as_expression()?, time.as_expression()?);
        if self.snippet(&call.callee) != "`setTimeout`" {
            return None;
        }
        let is_resolve = |callee: &Expression<'a>| matches!(callee.get_inner_expression(), Expression::Identifier(name) if name.name == resolve);
        if is_resolve(callback) {
            return match rest {
                [] => Some((time, None)),
                [value] => Some((time, Some(value.as_expression()?))),
                _ => None,
            };
        }
        let Some(Part::Call(done)) = part(only(self.function_at(callback)?.body)?) else {
            return None;
        };
        if !is_resolve(&done.callee) {
            return None;
        }
        match done.arguments.as_slice() {
            [] => Some((time, None)),
            [value] => Some((time, Some(value.as_expression()?))),
            _ => None,
        }
    }

    pub fn sleep_for(&mut self, time: &Term) -> Result<Term> {
        if self.is_in_callback {
            return stop("waits inside of a list callback");
        }
        let time = self.by_reference(time)?;
        Ok(Term::new(format!("sleep({time}).await"), Kind::Undefined))
    }

    pub fn all_of(&mut self, list: &Expression<'a>) -> Result<Term> {
        match list.get_inner_expression() {
            Expression::ArrayExpression(array) => {
                let mut items = Vec::new();
                for element in &array.elements {
                    let element = match element {
                        ArrayExpressionElement::SpreadElement(_) => None,
                        element => element.as_expression(),
                    };
                    let Some(element) = element else {
                        return stop("spreads a list");
                    };
                    let term = self.awaited(element)?;
                    items.push(self.json(&term, false)?);
                }
                Ok(Term::new(
                    format!("json!([{}])", items.join(", ")),
                    Kind::Item,
                ))
            }
            _ => self.value(list),
        }
    }

    pub fn log(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let is_console =
            self.is_global(&callee.object) && self.snippet(&callee.object) == "`console`";
        let is_logger = !self.is_global(&callee.object)
            && matches!(self.value(&callee.object), Ok(term) if term.kind == Kind::Logger);
        if !is_console && !is_logger {
            return Ok(None);
        }
        let level = match callee.property.name.as_str() {
            "log" | "info" => "info",
            "error" | "fatal" => "error",
            "warn" => "warn",
            "debug" | "trace" => "debug",
            _ => return Ok(None),
        };
        let mut parts = Vec::new();
        for argument in &call.arguments {
            let Some(argument) = argument.as_expression() else {
                return stop("spreads a list");
            };
            if !parts.is_empty() {
                parts.push(Term::constant(" ".into()));
            }
            parts.push(match self.message(argument)? {
                Some(term) => term,
                None => self.value(argument)?,
            });
        }
        let message = match parts.as_slice() {
            [only] if only.kind == Kind::Error => format!("{}.to_string()", only.code),
            [only] => self.by_reference(only)?,
            _ => {
                let term = self.concat(&parts)?;
                self.by_reference(&term)?
            }
        };
        Ok(Some(format!("log::{level}({message});")))
    }

    fn message(&mut self, argument: &Expression<'a>) -> Result<Option<Term>> {
        let Expression::ObjectExpression(object) = argument.get_inner_expression() else {
            return Ok(None);
        };
        let mut message = None;
        let mut error = None;
        for property in self.properties(object)? {
            match property {
                Property::Value(key, value) if key == "msg" => {
                    message = Some(self.value(value)?);
                }
                Property::Value(key, value) if key == "err" => {
                    error = Some(self.value(value)?);
                }
                _ => return Ok(None),
            }
        }
        match (message, error) {
            (Some(message), Some(error)) => {
                let colon = Term::constant(": ".into());
                self.concat(&[message, colon, error]).map(Some)
            }
            (message, error) => Ok(message.or(error)),
        }
    }

    pub fn try_catch(
        &mut self,
        statement: &'a TryStatement<'a>,
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<(String, bool)> {
        let (Some(handler), None) = (&statement.handler, &statement.finalizer) else {
            return stop("uses `finally`");
        };
        let throws = std::mem::replace(&mut self.mode.throws, true);
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, false);
        let names = self.names.clone();
        let plain = self.statements(&statement.block.body, None, None);
        if plain.is_err() {
            self.names = names;
        }
        let (body, returns) = match (plain, tail) {
            (Ok(body), _) => (Ok(format!("{body}\nOk(())")), false),
            (Err(Stop::Reason(reason)), Some(tail)) if reason == "returns early" => (
                self.statements(&statement.block.body, Some(tail), Some(tail)),
                true,
            ),
            (Err(Stop::Reason(reason)), None) if reason == "returns early" => {
                match ends(&statement.block.body) {
                    true => (self.statements(&statement.block.body, output, output), true),
                    false => (stop("returns inside of `try`"), true),
                }
            }
            (Err(stop), _) => (Err(stop), false),
        };
        self.mode.throws = throws;
        self.is_in_loop = is_in_loop;
        let body = body?;
        let work = match waits(&body) {
            true => format!("run_async(async {{\n{body}\n}}).await"),
            false => format!("run(|| -> Result<_> {{\n{body}\n}})"),
        };
        let name = match &handler.param {
            Some(parameter) => {
                let Some(name) = parameter.pattern.get_binding_identifier() else {
                    return stop("takes an error apart");
                };
                let own = self.name(name.name.as_str());
                self.locals.insert(
                    name.symbol_id(),
                    Local::Term(Term::place(&*own, Kind::Error)),
                );
                own
            }
            None => "_".into(),
        };
        let own_tail = tail.filter(|_| returns);
        let catch = self.statements(&handler.body.body, output, own_tail)?;
        let name = match mentions(&catch, &name) {
            true => name,
            false => "_".into(),
        };
        Ok(match returns {
            true if tail.is_none() => (
                format!(
                    "match {work} {{\nOk(value) => return {},\nErr({name}) => {{\n{catch}\n}}\n}}",
                    self.leaf("value")
                ),
                false,
            ),
            true => (
                format!(
                    "match {work} {{\nOk(value) => {},\nErr({name}) => {{\n{catch}\n}}\n}}",
                    self.leaf("value")
                ),
                true,
            ),
            false if name == "_" && catch.is_empty() => (format!("let _ = {work};"), false),
            false if name == "_" => (format!("if {work}.is_err() {{\n{catch}\n}}"), false),
            false => (
                format!("if let Err({name}) = {work} {{\n{catch}\n}}"),
                false,
            ),
        })
    }
}
