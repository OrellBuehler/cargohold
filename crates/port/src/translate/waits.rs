use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, BindingPattern, CallExpression, CatchClause, Expression, NewExpression,
            Statement, TryStatement,
        },
    },
    span::{GetSpan, Span},
};

use super::{
    Body, InTry, Jumps, Kind, LATER_WAIT, Part, Result, Sink, Source, Stop, Term, Translator,
    blocks::{always_leaves, before_returns, end_of, optional_returns},
    calls::{is_plain, single},
    can_fail,
    changes::READS_LATER,
    ends, is_whole,
    loops::{CONTINUE_EACH, NOTHING},
    mentions,
    outputs::{Output, as_result},
    part, stop,
    tasks::STARTS_CHANGE,
    values::Property,
    waits,
};
use crate::rust::names;

const JUMPS: &str = "leaves a loop from inside of `try`";
pub const WAITS_IN_CALLBACK: &str = "waits inside of a list callback";

pub fn only<'a>(body: Body<'a>) -> Option<&'a Expression<'a>> {
    match body {
        Body::Value(value) => Some(value),
        Body::Statements([Statement::ExpressionStatement(statement)]) => {
            Some(&statement.expression)
        }
        Body::Statements(_) => None,
    }
}

fn is_used(code: &str, name: &str) -> bool {
    let is_written = |quoted: &str| code.contains(&format!("{{{name}{quoted}"));
    names(code).iter().any(|token| token.text == name) || is_written("}") || is_written(":")
}

impl<'a> Translator<'_, 'a> {
    pub fn wait(&mut self, code: &str, kind: Kind) -> Result<Term> {
        if self.is_in_callback {
            return stop(WAITS_IN_CALLBACK);
        }
        Ok(Term::new(format!("{code}.await?"), kind))
    }

    pub fn awaited(&mut self, expression: &Expression<'a>) -> Result<Term> {
        match (expression.get_inner_expression(), part(expression)) {
            (Expression::NewExpression(new), _) => match self.sleep(new)? {
                Some(term) => Ok(term),
                None => stop(format!("waits for {}", self.snippet(expression))),
            },
            (_, Some(Part::Call(call))) => match self.any_value(expression) {
                Ok(term) => Ok(term),
                Err(Stop::Reason(reason))
                    if reason.is(&format!("calls {}", self.snippet(&call.callee))) =>
                {
                    stop(format!("waits for {}", self.snippet(expression)))
                }
                Err(stop) => Err(stop),
            },
            _ => self.any_value(expression),
        }
    }

    pub fn sleep(&mut self, new: &NewExpression<'a>) -> Result<Option<Term>> {
        let Some(delay) = self.delayed(new) else {
            return Ok(None);
        };
        self.slept(delay.time, delay.value).map(Some)
    }

    pub fn slept(&mut self, time: &Expression<'a>, value: Option<&Expression<'a>>) -> Result<Term> {
        let time = self.value(time)?;
        let time = self.sleep_for(&time)?;
        let Some(value) = value else {
            return Ok(time);
        };
        let value = self.value(value)?;
        let value = self.json_option(&value, true)?;
        let code = format!("{{\n{};\n{value}\n}}", time.code);
        Ok(Term::new(code, Kind::Owned))
    }

    pub fn finished(&mut self, work: &Expression<'a>, last: &Expression<'a>) -> Result<Term> {
        let Some(source) = self.function_at(last) else {
            return stop("waits in an unusual way");
        };
        let last = self.quiet_steps(source.body)?;
        if last.is_empty() {
            return self.awaited(work);
        }
        let term = self.awaited(work)?;
        let value = self.json_option(&term, true)?;
        let name = self.name("result");
        let code = format!(
            "{{\nlet {name} = run_async(async {{ {} }}).await;\n{last}\n{name}?\n}}",
            as_result(&value)
        );
        Ok(Term::new(code, Kind::Owned))
    }

    pub fn finished_effect(
        &mut self,
        work: &Expression<'a>,
        last: &Expression<'a>,
    ) -> Result<String> {
        let Some(source) = self.function_at(last) else {
            return stop("waits in an unusual way");
        };
        let code = self.awaited_effect(work)?.unwrap_or_default();
        let last = self.quiet_steps(source.body)?;
        if last.is_empty() || !without_work(&code).contains('?') {
            return Ok(format!("{code}\n{last}"));
        }
        let name = self.name("result");
        Ok(format!(
            "let {name} = run_async(async {{\n{code}\nOk(())\n}}).await;\n{last}\n{name}?;"
        ))
    }

    pub fn sleep_for(&mut self, time: &Term) -> Result<Term> {
        if self.is_in_callback {
            return stop(WAITS_IN_CALLBACK);
        }
        let time = self.by_reference(time)?;
        Ok(Term::new(format!("sleep({time}).await"), Kind::Undefined))
    }

    pub fn all_of(&mut self, list: &Expression<'a>) -> Result<Term> {
        match list.get_inner_expression() {
            Expression::ArrayExpression(array)
                if !array.elements.iter().any(|element| element.is_spread()) =>
            {
                let mut items = Vec::new();
                for element in &array.elements {
                    let Some(element) = element.as_expression() else {
                        return stop("leaves out an item of a list");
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

    pub fn all_settled(&mut self, list: &Expression<'a>) -> Result<Term> {
        if let Expression::ArrayExpression(array) = list.get_inner_expression() {
            let mut items = Vec::new();
            for element in &array.elements {
                let Some(element) = element.as_expression() else {
                    return stop("spreads a list");
                };
                items.push(self.settled(|own| {
                    let term = own.awaited(element)?;
                    let value = own.json_option(&term, false)?;
                    Ok(as_result(&value))
                })?);
            }
            return Ok(Term::new(
                format!("json!([{}])", items.join(", ")),
                Kind::Item,
            ));
        }
        if let Some(Part::Call(call)) = part(list)
            && let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "map"
            && let Some(source) =
                Self::first_argument(call).and_then(|callback| self.function_at(callback))
        {
            let list = self.value(&callee.object)?;
            let name = self.name("items");
            let code = self.each(&list, &source.patterns(), |own, _| {
                let item = own.settled(|own| own.body(source.body, Output::FieldValue))?;
                Ok(format!("{name}.push({item});"))
            })?;
            return Ok(Term::new(
                format!("{{\nlet mut {name} = Vec::new();\n{code}\nValue::Array({name})\n}}"),
                Kind::Item,
            ));
        }
        stop(format!("waits for {}", self.snippet(list)))
    }

    fn settled(&mut self, work: impl FnOnce(&mut Self) -> Result<String>) -> Result<String> {
        let throws = std::mem::replace(&mut self.mode.throws, true);
        let fills_output = std::mem::replace(&mut self.mode.fills_output, false);
        let jumps = std::mem::take(&mut self.jumps);
        let code = work(self);
        self.mode.throws = throws;
        self.mode.fills_output = fills_output;
        self.jumps = jumps;
        let code = code?;
        Ok(match waits(&code) {
            true if self.is_in_callback => return stop(WAITS_IN_CALLBACK),
            true => format!("settled(run_async(async {{\n{code}\n}}).await)"),
            false => format!("settled(run(|| {{\n{code}\n}}))"),
        })
    }

    pub fn log(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let object = match part(&call.callee) {
            Some(Part::Static(callee)) => &callee.object,
            Some(Part::Computed(callee)) => &callee.object,
            _ => return Ok(None),
        };
        let is_console = self.is_global(object) && self.snippet(object) == "`console`";
        let is_logger = !self.is_global(object)
            && matches!(self.value(object), Ok(term) if term.kind == Kind::Logger);
        if !is_console && !is_logger {
            return Ok(None);
        }
        let level = match part(&call.callee) {
            Some(Part::Static(callee)) => callee.property.name.as_str().into(),
            Some(Part::Computed(callee)) => self.value(&callee.expression)?.constant,
            _ => return Ok(None),
        };
        let level = match level.as_str().unwrap_or_default() {
            "log" | "info" => "info",
            "error" | "fatal" => "error",
            "warn" => "warn",
            "debug" | "trace" => "debug",
            _ => return Ok(None),
        };
        let message = self.poured(Some(Sink::Log), |own| own.logged(call))?;
        Ok(Some(format!("log::{level}({message});")))
    }

    fn logged(&mut self, call: &CallExpression<'a>) -> Result<String> {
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
        match parts.as_slice() {
            [only] if only.kind == Kind::Error => Ok(format!("{}.to_string()", only.code)),
            [only] => self.by_reference(only),
            _ => {
                let parts: Result<Vec<_>> = parts.iter().map(|own| self.shown(own)).collect();
                let term = self.concat(&parts?)?;
                self.by_reference(&term)
            }
        }
    }

    fn shown(&mut self, term: &Term) -> Result<Term> {
        Ok(match term.kind {
            Kind::Constant if term.constant.is_array() || term.constant.is_object() => {
                Term::constant(term.constant.to_string().into())
            }
            Kind::Document
            | Kind::Documents
            | Kind::Item
            | Kind::Json
            | Kind::Optional
            | Kind::Owned => {
                let code = self.by_reference(term)?;
                Term::new(format!("log::text({code})"), Kind::Text)
            }
            _ => term.clone(),
        })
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
        if let Some(last) = &statement.finalizer {
            if statement.handler.is_none() && last.body.iter().all(|own| self.ends_limit(own)) {
                let work = &statement.block.body;
                let code = self.statements(work, output, tail)?;
                return Ok((code, ends(work) || tail.is_some()));
            }
            return self.with_last_steps(statement, &last.body, output, tail);
        }
        match &statement.handler {
            Some(handler) => self.try_or_catch(statement, handler, output, tail),
            None => stop("uses `try` without `catch`"),
        }
    }

    fn try_or_catch(
        &mut self,
        statement: &'a TryStatement<'a>,
        handler: &'a CatchClause<'a>,
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<(String, bool)> {
        let given = output;
        let work_output = |output: Output| match (output, &self.jumps.collects) {
            (Output::Next, Some(_)) => Output::FieldValue,
            (Output::Next, None) => Output::Unit,
            (output, _) => output,
        };
        let (work_tail, output) = (tail.map(work_output), output.map(work_output));
        let throws = std::mem::replace(&mut self.mode.throws, true);
        let tries = InTry {
            is_last: self.is_last_step(statement),
            ..InTry::default()
        };
        let inner = Jumps {
            tries: Some(tries),
            ..Jumps::default()
        };
        let jumps = std::mem::replace(&mut self.jumps, inner.clone());
        let names = self.names.clone();
        let plain = self.statements(&statement.block.body, None, None);
        let left = self.jumps.tries.take().and_then(|own| own.left);
        if plain.is_err() {
            self.names = names;
        }
        let keeps_values = self.keeps_values;
        self.keeps_values |= self.returns_again(statement.block.span, handler.span);
        let mut is_partial = false;
        let (body, returns) = match (plain, work_tail) {
            (Ok(body), _) => (Ok(with_end(&body, left.is_some())), false),
            (Err(Stop::Reason(reason)), Some(tail)) if reason.is("returns early") => (
                self.statements(&statement.block.body, Some(tail), Some(tail)),
                true,
            ),
            (Err(Stop::Reason(reason)), None) if reason.is("returns early") => {
                is_partial = !ends(&statement.block.body);
                match (is_partial, given == Some(Output::Next)) {
                    (false, _) => (self.statements(&statement.block.body, output, output), true),
                    (true, true) => (stop("returns inside of `try`"), true),
                    (true, false) => {
                        self.keeps_values = true;
                        self.jumps = inner;
                        let body = self.statements(&statement.block.body, output, None);
                        let nothing = format!("Some({NOTHING})");
                        let body = body.map(|own| optional_returns(&own).replace(&nothing, "None"));
                        match self.jumps.tries.take().and_then(|own| own.left) {
                            Some(_) if body.is_ok() => (stop(JUMPS), true),
                            _ => (body, true),
                        }
                    }
                }
            }
            (Err(stop), _) => (Err(stop), false),
        };
        self.mode.throws = throws;
        self.jumps = jumps;
        self.keeps_values = keeps_values;
        let mut body = body?;
        if is_partial && !always_leaves(&body) {
            body.push_str("\nOk(None)");
        }
        let work = match waits(&body) {
            true => format!("run_async(async {{\n{body}\n}}).await"),
            false => format!("run(|| -> Result<_> {{\n{body}\n}})"),
        };
        let name = self.caught(handler)?;
        let own_tail = tail.filter(|_| returns);
        let jump = match left.filter(|_| !returns) {
            Some(kind) => Some(self.jump(&kind, None)?),
            None => None,
        };
        let catch = self.statements(&handler.body.body, given, own_tail)?;
        let name = match is_used(&catch, &name) {
            true => name,
            false => "_".into(),
        };
        if let Some(jump) = jump {
            let jump = jump.trim_end_matches(';');
            let code = format!(
                "match {work} {{\nOk(true) => {jump},\nOk(false) => {{}}\nErr({name}) => {{\n{catch}\n}}\n}}"
            );
            return Ok((code, false));
        }
        if returns && given == Some(Output::Next) {
            let (name_of_value, value) = match &self.jumps.collects {
                Some(list) => ("value", format!("{list}.push(value.unwrap_or_default())")),
                None => ("()", "{}".into()),
            };
            let value = match (tail, self.jumps.can_continue) {
                (Some(_), _) => value,
                (None, false) => format!("{{\n{value};\ncontinue;\n}}"),
                (None, true) => format!("{{\n{value};\n{CONTINUE_EACH}\n}}"),
            };
            return Ok((
                format!(
                    "match {work} {{\nOk({name_of_value}) => {value},\nErr({name}) => {{\n{catch}\n}}\n}}"
                ),
                true,
            ));
        }
        if is_partial {
            let value = self.leaf("value");
            return Ok((
                format!(
                    "match {work} {{\nOk(Some(value)) => return {value},\nOk(None) => {{}}\nErr({name}) => {{\n{catch}\n}}\n}}"
                ),
                false,
            ));
        }
        let whole = body
            .strip_prefix("Ok(Some(")
            .and_then(|own| own.strip_suffix("?))"))
            .filter(|own| !can_fail(own) && is_whole(own));
        if let (true, Some(whole), "None") = (returns, whole, catch.as_str()) {
            let value = self.leaf(format!("{whole}.ok()"));
            return Ok(match tail {
                Some(_) => (value, true),
                None => (format!("return {value};"), false),
            });
        }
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
            false if statement.finalizer.is_none() && catch == format!("return Err({name});") => {
                (format!("{work}?;"), false)
            }
            false => (on_error(&work, &name, &catch), false),
        })
    }

    fn is_last_step(&self, statement: &TryStatement<'a>) -> bool {
        let nodes = self.project.files[self.file].semantic.nodes();
        let mut node = statement.node_id();
        loop {
            let parent = nodes.parent_id(node);
            let at = nodes.kind(node).span();
            match nodes.kind(parent) {
                AstKind::BlockStatement(own)
                    if own.body.last().is_some_and(|own| own.span() == at) => {}
                AstKind::CatchClause(_) | AstKind::IfStatement(_) | AstKind::TryStatement(_) => {}
                AstKind::DoWhileStatement(_)
                | AstKind::ForInStatement(_)
                | AstKind::ForOfStatement(_)
                | AstKind::ForStatement(_)
                | AstKind::WhileStatement(_) => return true,
                _ => return false,
            }
            node = parent;
        }
    }

    fn with_last_steps(
        &mut self,
        statement: &'a TryStatement<'a>,
        last: &'a [Statement<'a>],
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<(String, bool)> {
        let mut is_again = true;
        if let Some(handler) = &statement.handler {
            let end = Span::new(handler.span.end, statement.span.end);
            let before = Span::new(statement.span.start, handler.span.end);
            is_again = self.returns_again(before, end);
            let keeps_values = std::mem::replace(&mut self.keeps_values, is_again);
            let before = self.clone();
            let code = self.try_or_catch(statement, handler, output, tail);
            self.keeps_values = keeps_values;
            let (code, is_done) = code?;
            let own = without_work(&code);
            if own.contains("break") || own.contains("continue") {
                return stop("leaves `catch` before `finally`");
            }
            let last = self.statements(last, None, None)?;
            if last.is_empty() {
                return Ok((code, is_done));
            }
            if !own.contains('?') {
                let code = before_returns(&code, &last);
                return Ok(match is_done {
                    true => {
                        let result = self.name("result");
                        (format!("let {result} = {code};\n{last}\n{result}"), true)
                    }
                    false => (format!("{code}\n{last}"), false),
                });
            }
            *self = Self {
                keeps_values,
                ..before
            };
        }
        self.must_throw()?;
        let mut is_partial = false;
        let (work, returns) = match self.steps_to_try(statement, None, None) {
            Err(Stop::Reason(reason))
                if reason.is("returns early") && output != Some(Output::Next) =>
            {
                let handler = statement.handler.as_ref();
                is_partial = !ends(&statement.block.body)
                    || handler.is_some_and(|handler| !ends(&handler.body.body));
                let keeps_values = std::mem::replace(&mut self.keeps_values, is_again);
                let work = self.steps_to_try(statement, output, output.filter(|_| !is_partial));
                self.keeps_values = keeps_values;
                let work = match is_partial {
                    true => optional_returns(&work?),
                    false => work?,
                };
                match is_partial && !always_leaves(&work) {
                    true => (format!("{work}\nOk(None)"), true),
                    false => (work, true),
                }
            }
            work => (format!("{}\nOk(())", work?), false),
        };
        let work = match waits(&work) {
            true => format!("run_async(async {{\n{work}\n}}).await"),
            false => format!("run(|| -> Result<_> {{\n{work}\n}})"),
        };
        let last = self.statements(last, None, None)?;
        let result = match last.is_empty() {
            true => work.clone(),
            false => self.name("result"),
        };
        let (end, is_done) = match (returns, tail) {
            (false, _) => (format!("{result}?;"), false),
            (true, _) if is_partial => {
                let value = self.leaf("value");
                let code = format!("if let Some(value) = {result}? {{\nreturn {value};\n}}");
                (code, false)
            }
            (true, Some(_)) => (result.clone(), true),
            (true, None) => (format!("return {result};"), false),
        };
        Ok(match last.is_empty() {
            true => (end, is_done),
            false => (format!("let {result} = {work};\n{last}\n{end}"), is_done),
        })
    }

    fn returns_again(&self, steps: Span, rest: Span) -> bool {
        let source = self.project.files[self.file].source;
        let rest = rest.source_text(source);
        steps
            .source_text(source)
            .split("return ")
            .skip(1)
            .any(|value| {
                let is_part = |letter: char| letter.is_alphanumeric() || "_$".contains(letter);
                let name = value.split(|letter| !is_part(letter)).next();
                name.is_some_and(|name| !name.is_empty() && mentions(rest, name))
            })
    }

    fn steps_to_try(
        &mut self,
        statement: &'a TryStatement<'a>,
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<String> {
        let jumps = std::mem::take(&mut self.jumps);
        let throws = std::mem::replace(&mut self.mode.throws, true);
        let names = self.names.clone();
        let code = match &statement.handler {
            Some(handler) => match self.try_or_catch(statement, handler, output, tail) {
                Ok((code, false)) if tail.is_some() => tail
                    .map_or(Ok(String::new()), |output| self.nothing(output))
                    .map(|nothing| format!("{code}\n{nothing}")),
                code => code.map(|(code, _)| code),
            },
            None => self.statements(&statement.block.body, output, tail),
        };
        self.mode.throws = throws;
        self.jumps = jumps;
        if code.is_err() {
            self.names = names;
        }
        code
    }

    pub fn handled(
        &mut self,
        handler: &'a CatchClause<'a>,
        output: Option<Output>,
    ) -> Result<(String, String)> {
        let locals = self.locals.clone();
        let name = self.caught(handler)?;
        let steps = self.statements(&handler.body.body, output, None)?;
        self.locals = locals;
        Ok(match is_used(&steps, &name) {
            true => (name, steps),
            false => ("_".into(), steps),
        })
    }

    fn caught(&mut self, handler: &'a CatchClause<'a>) -> Result<String> {
        let Some(parameter) = &handler.param else {
            return Ok("_".into());
        };
        let name = match &parameter.pattern {
            BindingPattern::BindingIdentifier(name) => self.name(name.name.as_str()),
            _ => self.name("error"),
        };
        let error = Term::place(&*name, Kind::Error);
        self.bind(&parameter.pattern, Ok(error));
        Ok(name)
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
        let Some(source) = self.function_at(handler) else {
            return stop("handles an error in an unusual way");
        };
        let name = self.bind_error(&source)?;
        if let Body::Statements([Statement::ThrowStatement(statement)]) = source.body
            && let Some(code) = term.code.strip_suffix(".await?")
        {
            self.must_throw()?;
            let error = self.error(&statement.argument)?;
            let name = if is_used(&error, &name) { &name } else { "_" };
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
        if self.changed.contains(&name) {
            return stop("changes an error of `catch()`");
        }
        if waits(&other) {
            return stop("waits while it handles an error");
        }
        let name = if is_used(&other, &name) { &name } else { "_" };
        let failing = value.strip_suffix(")?").map(|call| format!("{call})"));
        let work = match (waits(&value), failing) {
            (true, _) => format!("run_async(async {{ {} }}).await", as_result(&value)),
            (false, Some(call)) if !call.contains([' ', '?']) => call,
            (false, _) => format!("run(|| -> Result<_> {{ {} }})", as_result(&value)),
        };
        Ok(Term::new(
            format!("(match {work} {{\nOk(value) => value,\nErr({name}) => {other},\n}})"),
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
        let name = match is_used(&catch, &name) {
            true => name,
            false => "_".into(),
        };
        Ok(on_error(&work, &name, &catch))
    }

    pub fn quiet_steps(&mut self, body: Body<'a>) -> Result<String> {
        match body {
            Body::Value(value) => {
                let code = match self.try_out(|own| own.any_value(value)) {
                    Ok(term) if waits(&term.code) => self.awaited_effect(value)?,
                    Ok(term) if term.kind == Kind::Constant => None,
                    Ok(term) if term.kind == Kind::Undefined && term.code == "None" => None,
                    Ok(term) if term.is_place => None,
                    Ok(term) => match self.effect(value) {
                        Err(Stop::Reason(_)) => Some(format!("let _ = {};", term.code)),
                        code => code?,
                    },
                    Err(_) => self.effect(value)?,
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

    pub fn continued(&mut self, work: &Expression<'a>, next: &Expression<'a>) -> Result<Term> {
        let term = self.awaited(work)?;
        let Some((source, value)) = self
            .function_at(next)
            .and_then(|own| Some((own, single(own.body)?)))
        else {
            return stop("waits in an unusual way");
        };
        let Some(parameter) = source.parameters.items.first() else {
            return stop("waits in an unusual way");
        };
        let mut lines = Vec::new();
        let term = self.declare(&parameter.pattern, Ok(term), &mut lines);
        self.bind_here(&parameter.pattern, term, &mut lines);
        let value = self.awaited(value)?;
        if matches!(value.kind, Kind::Json) {
            let value = self.json_option(&value, true)?;
            let code = format!("{{\n{}\n{value}\n}}", lines.join("\n"));
            return Ok(Term::new(code, Kind::Owned));
        }
        Ok(Term {
            code: format!("{{\n{}\n{}\n}}", lines.join("\n"), value.code),
            is_place: false,
            ..value
        })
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
        if is_later && let Some(first) = first {
            let delay = call.arguments.get(1).and_then(Argument::as_expression);
            if let Some(code) = self.started_again(first, delay)? {
                return Ok(Some(code));
            }
        }
        if let Some(code) = self.started_now(call)? {
            return Ok(Some(code));
        }
        if is_later
            && let Some(first) = first
            && self.function_at(first).is_none()
            && let Ok(function) = self.value(first)
            && let Kind::Function(work) = function.kind
            && work.is_later
        {
            let delay = call.arguments.get(1).and_then(Argument::as_expression);
            return self
                .in_background(delay, span, |own| {
                    Ok(format!("{};", own.call_with(first, &[])?.code))
                })
                .map(Some);
        }
        if is_later && let Some(source) = first.and_then(|first| self.function_at(first)) {
            let delay = call.arguments.get(1).and_then(Argument::as_expression);
            return self
                .in_background(delay, span, |own| own.steps_of(source.body))
                .map(Some);
        }
        if self.is_global(&call.callee) && self.snippet(&call.callee) == "`setInterval`" {
            let timer = self.timer(call, true)?;
            return Ok(Some(format!("{};", timer.code)));
        }
        let code = self.in_background(None, span, |own| {
            Ok(own.awaited_effect(expression)?.unwrap_or_default())
        });
        if let Err(Stop::Reason(reason)) = &code
            && !reason.is(STARTS_CHANGE)
            && is_plain(&call.callee)
            && self.helper(call).is_ok()
        {
            return stop(reason.clone());
        }
        let is_chain = matches!(
            part(&call.callee),
            Some(Part::Static(callee))
                if matches!(callee.property.name.as_str(), "catch" | "finally" | "then")
        );
        let is_too_late = matches!(&code, Err(Stop::Reason(reason)) if reason.is(READS_LATER));
        if is_chain && code.is_err() || is_too_late {
            return code.map(Some);
        }
        Ok(code.ok().filter(|code| code.contains(LATER_WAIT)))
    }
}

fn without_work(code: &str) -> String {
    let mut text = String::new();
    let mut rest = code;
    while let Some(at) = ["run(|| ", "run_async(async "]
        .iter()
        .filter_map(|start| Some(rest.find(start)? + start.find('(')?))
        .min()
    {
        text.push_str(&rest[..at]);
        rest = &rest[end_of(rest, at)..];
    }
    text + rest
}

fn with_end(body: &str, leaves: bool) -> String {
    let nothing = if leaves { "false" } else { "()" };
    let body = body.replace(NOTHING, nothing);
    let last = body.lines().last().unwrap_or_default();
    match last.strip_prefix("return Ok(") {
        Some(_) if leaves || last == "return Ok(());" => {
            let rest = &body[..body.len() - last.len()];
            let last = last.trim_start_matches("return ").trim_end_matches(';');
            format!("{rest}{last}")
        }
        _ => format!("{body}\nOk({nothing})"),
    }
}

fn on_error(work: &str, name: &str, catch: &str) -> String {
    match (name, catch) {
        ("_", "") => format!("let _ = {work};"),
        ("_", _) => format!("if {work}.is_err() {{\n{catch}\n}}"),
        _ => format!("if let Err({name}) = {work} {{\n{catch}\n}}"),
    }
}
