use oxc::ast::ast::{
    Argument, ArrayExpressionElement, CallExpression, Expression, NewExpression, Statement,
    TryStatement,
};

use super::{
    Body, Kind, LATER_WAIT, Local, Part, Result, Source, Stop, Term, Translator, calls::single,
    ends, is_whole, mentions, outputs::Output, part, stop, values::Property, waits,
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
            false => (on_error(&work, &name, &catch), false),
        })
    }

    fn bind_error(&mut self, source: &Source<'a>) -> Result<String> {
        let name = match source.parameters.items.first() {
            Some(parameter) => match parameter.pattern.get_identifier_name() {
                Some(name) => self.name(name.as_str()),
                None => return stop("takes an error apart"),
            },
            None => return Ok("_".into()),
        };
        let error = Term::place(&*name, Kind::Error);
        for parameter in &source.parameters.items {
            self.bind(&parameter.pattern, Ok(error.clone()));
        }
        Ok(name)
    }

    pub fn rescued(&mut self, work: &Expression<'a>, handler: &Expression<'a>) -> Result<Term> {
        let term = self.awaited(work)?;
        let Some(source) = self.function_at(handler).filter(|_| waits(&term.code)) else {
            return stop("handles an error in an unusual way");
        };
        let name = self.bind_error(&source)?;
        if let Body::Statements([Statement::ThrowStatement(statement)]) = source.body
            && let Some(code) = term.code.strip_suffix(".await?")
        {
            self.must_throw()?;
            let error = self.error(&statement.argument)?;
            let name = if mentions(&error, &name) { &name } else { "_" };
            let code = format!("{code}.await.map_err(|{name}| {error})?");
            return Ok(Term { code, ..term });
        }
        let value = self.json_option(&term, true)?;
        let other = match single(source.body) {
            Some(other) => {
                let other = self.value(other)?;
                self.json_option(&other, true)?
            }
            None => self.steps_of_error(source.body)?,
        };
        if waits(&other) {
            return stop("waits while it handles an error");
        }
        let name = if mentions(&other, &name) { &name } else { "_" };
        Ok(Term::new(
            format!(
                "(match run_async(async {{ Ok({value}) }}).await {{\nOk(value) => value,\nErr({name}) => {other},\n}})"
            ),
            Kind::Owned,
        ))
    }

    fn steps_of_error(&mut self, body: Body<'a>) -> Result<String> {
        let mode = self.mode.clone();
        let names = self.names.clone();
        self.mode.throws = false;
        self.mode.fills_output = false;
        let mut code = self.body(body, Output::FieldValue);
        let can_fail = matches!(code, Err(Stop::Throws));
        if can_fail {
            self.names = names;
            self.mode.throws = true;
            code = self.body(body, Output::FieldValue);
        }
        self.mode = mode;
        let code = code?;
        if can_fail {
            self.must_throw()?;
        }
        Ok(match (can_fail, code.as_str()) {
            (_, "None") => code,
            (true, _) => format!("run(|| -> Result<_> {{\n{code}\n}})?"),
            (false, _) => format!("run(|| {{\n{code}\n}})"),
        })
    }

    pub fn rescued_effect(
        &mut self,
        work: &Expression<'a>,
        handler: &Expression<'a>,
    ) -> Result<String> {
        let work = self.awaited_effect(work)?.unwrap_or_default();
        let Some(source) = self.function_at(handler).filter(|_| waits(&work)) else {
            return stop("handles an error in an unusual way");
        };
        let work = match work.strip_suffix(".await?;") {
            Some(work) if !work.contains(".await") => format!("{work}.await"),
            _ => {
                let work = match work
                    .strip_prefix("{\n")
                    .and_then(|work| work.strip_suffix("\n}"))
                {
                    Some(inner) if is_whole(inner) => inner,
                    _ => &work,
                };
                format!("run_async(async {{\n{work}\nOk(())\n}}).await")
            }
        };
        let name = self.bind_error(&source)?;
        let catch = self.quiet_steps(source.body)?;
        let name = match mentions(&catch, &name) {
            true => name,
            false => "_".into(),
        };
        Ok(on_error(&work, &name, &catch))
    }

    fn quiet_steps(&mut self, body: Body<'a>) -> Result<String> {
        match body {
            Body::Value(value) => {
                let code = match self.try_out(|own| own.value(value)) {
                    Ok(term) if waits(&term.code) => self.awaited_effect(value)?,
                    Ok(term) if matches!(term.kind, Kind::Constant | Kind::Undefined) => None,
                    _ => self.effect(value)?,
                };
                Ok(code.unwrap_or_default())
            }
            Body::Statements(statements) => match statements.split_last() {
                Some((Statement::ReturnStatement(last), rest)) => {
                    let code = self.statements(rest, None, None)?;
                    match &last.argument {
                        Some(last) => {
                            let last = self.quiet_steps(Body::Value(last))?;
                            Ok(format!("{code}\n{last}"))
                        }
                        None => Ok(code),
                    }
                }
                _ => self.statements(statements, None, None),
            },
        }
    }

    pub fn followed(&mut self, work: &Expression<'a>, next: &Expression<'a>) -> Result<String> {
        let term = self.awaited(work)?;
        let Some(source) = self.function_at(next).filter(|_| waits(&term.code)) else {
            return stop("waits in an unusual way");
        };
        let mut lines = Vec::new();
        match source.parameters.items.first() {
            Some(parameter) => {
                let term = self.declare(&parameter.pattern, Ok(term), &mut lines);
                self.bind_here(&parameter.pattern, term, &mut lines);
            }
            None => lines.push(format!("{};", term.code)),
        }
        lines.push(self.quiet_steps(source.body)?);
        Ok(lines.join("\n"))
    }

    pub fn started(
        &mut self,
        expression: &Expression<'a>,
        call: &CallExpression<'a>,
    ) -> Result<Option<String>> {
        let span = call.span;
        let first = Self::first_argument(call);
        let is_later = match self.is_global(&call.callee) {
            true => matches!(
                self.snippet(&call.callee).as_str(),
                "`queueMicrotask`" | "`setImmediate`" | "`setTimeout`"
            ),
            false => self.package_function(&call.callee).as_deref() == Some("after"),
        };
        if is_later && let Some(source) = first.and_then(|first| self.function_at(first)) {
            let delay = call.arguments.get(1).and_then(Argument::as_expression);
            return self
                .in_background(delay, span, |own| match source.body {
                    Body::Statements(statements) => {
                        own.statements(statements, Some(Output::Unit), None)
                    }
                    body => own.quiet_steps(body),
                })
                .map(Some);
        }
        let code = self.in_background(None, span, |own| {
            Ok(own.awaited_effect(expression)?.unwrap_or_default())
        });
        Ok(code.ok().filter(|code| code.contains(LATER_WAIT)))
    }
}

fn on_error(work: &str, name: &str, catch: &str) -> String {
    match (name, catch) {
        ("_", "") => format!("let _ = {work};"),
        ("_", _) => format!("if {work}.is_err() {{\n{catch}\n}}"),
        _ => format!("if let Err({name}) = {work} {{\n{catch}\n}}"),
    }
}
