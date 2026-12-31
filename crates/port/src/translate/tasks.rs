use oxc::{
    ast::ast::{Argument, CallExpression, Expression},
    span::{GetSpan, Span},
};
use serde_json::Value;

use super::{
    BTreeMap, Body, Capture, Captures, HashMap, HashSet, Jumps, Kind, LATER_WAIT, Local, Mode, OWN,
    Result, Stop, TAKEN, Term, Translation, Translator, WAIT, attempts, blocks::statements,
    members::parameters, mentions, outputs::Output, parts::is_part, responses::Answers, stop,
    values::Property, waits,
};
use crate::rust::{Before, Token, names, quote};

struct Copy {
    name: String,
    code: String,
    is_changed: bool,
    is_plain: bool,
}

fn kept(code: &str, name: &str) -> String {
    let mut code = code.to_string();
    for end in [")", ","] {
        code = code.replace(&format!("&{name}{end}"), &format!("&{OWN}{name}{end}"));
    }
    code
}

fn copied(copies: &[Copy]) -> String {
    let line = |copy: &Copy| {
        let place = match copy.is_changed {
            true => "let mut",
            false => "let",
        };
        format!("{place} {} = {};\n", copy.name, copy.code)
    };
    let is_needed = |copy: &&Copy| !copy.is_plain || copy.is_changed || copy.code != copy.name;
    copies.iter().filter(is_needed).map(line).collect()
}

pub const STARTS_CHANGE: &str = "starts work that changes a value which is read later";

impl<'a> Translator<'_, 'a> {
    pub fn run_task(
        &mut self,
        tasks: &Term,
        slug: &str,
        call: &CallExpression<'a>,
    ) -> Result<Term> {
        let (id, mut options) = self.task_options(call)?;
        let input = self.input(&mut options)?;
        let retries = self.retries(&mut options)?;
        self.only_known(&options)?;
        let code = match retries {
            None => format!("{}.run({}, {id}, {input})", tasks.code, quote(slug)),
            Some(retries) => format!(
                "{}.start(RunTask {{ id: {id}.into(), input: {input}, retries: Some({retries}), \
                 task: TaskReference::Slug({}.into()) }})",
                tasks.code,
                quote(slug)
            ),
        };
        self.ran_task = true;
        self.wait(&code, Kind::Document)
    }

    pub fn run_inline_task(&mut self, tasks: &Term, call: &CallExpression<'a>) -> Result<Term> {
        let (id, mut options) = self.task_options(call)?;
        let input = self.input(&mut options)?;
        let retries = self.retries(&mut options)?;
        let Some(task) = options.remove("task") else {
            return stop("runs a task without a function");
        };
        self.only_known(&options)?;
        let task = self.task(task)?;
        let code = match retries {
            None => format!("{}.inline({id}, {input}, {task})", tasks.code),
            Some(retries) => format!(
                "{}.start(RunTask {{ id: {id}.into(), input: {input}, retries: Some({retries}), \
                 task: TaskReference::Inline(Function::new({task})) }})",
                tasks.code
            ),
        };
        self.ran_task = true;
        self.wait(&code, Kind::Document)
    }

    fn task_options<'e>(
        &mut self,
        call: &'e CallExpression<'a>,
    ) -> Result<(String, HashMap<String, &'e Expression<'a>>)> {
        let Some(id) = call.arguments.first().and_then(Argument::as_expression) else {
            return stop("runs a task without a name");
        };
        let id = self.value(id)?;
        let id = match &id.constant {
            Value::String(id) => quote(id),
            _ => self.text(&id)?,
        };
        let options = match call.arguments.get(1).map(Argument::as_expression) {
            None => return Ok((id, HashMap::new())),
            Some(Some(options)) => options.get_inner_expression(),
            Some(None) => return stop("computes the options of a task"),
        };
        let Expression::ObjectExpression(options) = options else {
            return stop("computes the options of a task");
        };
        let mut found = HashMap::new();
        for property in self.properties(options)? {
            let Property::Value(key, value) = property else {
                return stop("computes the options of a task");
            };
            found.insert(key, value);
        }
        Ok((id, found))
    }

    fn only_known(&self, options: &HashMap<String, &Expression<'a>>) -> Result<()> {
        match options.keys().next() {
            Some(key) => stop(format!("passes `{key}` to a task")),
            None => Ok(()),
        }
    }

    fn input(&mut self, options: &mut HashMap<String, &Expression<'a>>) -> Result<String> {
        match options.remove("input") {
            Some(input) => {
                let input = self.value(input)?;
                self.document(&input)
            }
            None => Ok("Document::new()".into()),
        }
    }

    fn retries(
        &mut self,
        options: &mut HashMap<String, &Expression<'a>>,
    ) -> Result<Option<String>> {
        let Some(retries) = options.remove("retries") else {
            return Ok(None);
        };
        let term = self.value(retries)?;
        match (term.kind, &term.constant) {
            (Kind::Undefined, _) => Ok(None),
            (Kind::Constant, Value::Number(attempts)) => {
                Ok(Some(format!("Retries::from({attempts})")))
            }
            (Kind::Constant, Value::Object(retries)) => {
                let mut code = String::from("Retries::new()");
                for (key, value) in retries {
                    match (key.as_str(), value) {
                        ("attempts", Value::Number(attempts)) => {
                            code.push_str(&format!(".attempts({attempts})"));
                        }
                        ("backoff", Value::Object(backoff)) => {
                            let delay = match backoff.get("delay").and_then(Value::as_i64) {
                                Some(delay) => format!("Some({delay})"),
                                None => "None".into(),
                            };
                            let kind = match backoff.get("type").and_then(Value::as_str) {
                                Some("exponential") => "Exponential",
                                _ => "Fixed",
                            };
                            code.push_str(&format!(
                                ".backoff(Backoff {{ delay: {delay}, kind: BackoffKind::{kind} }})"
                            ));
                        }
                        _ => return stop(format!("sets `retries.{key}`")),
                    }
                }
                Ok(Some(code))
            }
            _ => stop("computes how often a task is tried"),
        }
    }

    pub fn separate(&self, mode: Mode) -> Self {
        let mut locals = HashMap::new();
        for (symbol, local) in &self.locals {
            locals.insert(
                *symbol,
                match local {
                    Local::Term(term) if self.mode.owns_job => {
                        Local::Term(self.at_present(term.clone()))
                    }
                    Local::Term(term) => Local::Term(term.clone()),
                    other => other.clone(),
                },
            );
        }
        Self {
            project: self.project,
            graph: self.graph,
            file: self.file,
            environment: self.environment,
            checked: None,
            locals,
            aliases: HashMap::new(),
            stored: HashSet::new(),
            functions: self.functions.clone(),
            states: self.states.clone(),
            root: self.root,
            request: None,
            owner: self.owner.clone(),
            chosen: None,
            is_entry: false,
            decides_user: false,
            owns_file: false,
            names: HashSet::new(),
            lent: HashSet::new(),
            given: self.given.clone(),
            variables: self.variables.clone(),
            copies: HashSet::new(),
            origins: Vec::new(),
            begun: HashSet::new(),
            reassigned: self.reassigned.clone(),
            changed: HashSet::new(),
            captures: Some(Captures {
                is_late: self.captures.as_ref().is_some_and(|own| own.is_late),
                outer: self.outer_symbols(),
                ..Captures::default()
            }),
            filled: HashSet::new(),
            first: Vec::new(),
            mode,
            changes: false,
            ran_task: false,
            is_in_loop: false,
            dropping: None,
            is_in_callback: false,
            again: None,
            is_nested: false,
            keeps_values: false,
            sink: None,
            made: self.made.clone(),
            moved: self.moved.clone(),
            parts: self.parts.clone(),
            jumps: Jumps::default(),
            answers: Answers::default(),
            depth: self.depth,
            tries: self.tries,
            tried: HashMap::new(),
            open_call: None,
        }
    }

    fn copies(&mut self, taken: &BTreeMap<String, Capture>, work: &str) -> Result<Vec<Copy>> {
        let mut copies = Vec::new();
        for (name, capture) in taken.iter().filter(|(name, _)| mentions(work, name)) {
            let code = self.outer_place(capture)?;
            let is_moved = matches!(capture.kind, Some(Kind::Function(work)) if work.is_later);
            if is_moved && code == *name {
                continue;
            }
            let is_lent = capture.kind == Some(Kind::Json);
            let clone = match self.locals.get(&capture.symbol) {
                Some(Local::Term(own)) if own.kind == Kind::Error => "rethrown",
                _ => "clone",
            };
            if !capture.is_copied || is_lent || code != *name {
                let is_plain = matches!(
                    capture.kind,
                    Some(
                        Kind::Bool
                            | Kind::Date
                            | Kind::Enumeration(..)
                            | Kind::Integer
                            | Kind::Number
                    )
                );
                copies.push(Copy {
                    name: name.clone(),
                    code: match (is_plain, is_lent) {
                        (true, _) => code,
                        (_, true) => format!("{code}.cloned()"),
                        _ => format!("{code}.{clone}()"),
                    },
                    is_changed: false,
                    is_plain,
                });
            }
        }
        Ok(copies)
    }

    pub fn in_background(
        &mut self,
        delay: Option<&Expression<'a>>,
        span: Span,
        work: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let (copies, code) = self.later(span, |own| {
            let mut code = String::new();
            if let Some(delay) = delay {
                let delay = own.value(delay)?;
                if delay.constant != 0 {
                    code = format!("{};\n", own.sleep_for(&delay)?.code);
                }
            }
            code.push_str(&work(own)?);
            Ok(code)
        })?;
        let copies = copied(&copies);
        let steps = statements(&code);
        let is_endless = steps
            .last()
            .is_some_and(|own| own.starts_with("loop {") && !own.contains("break"));
        let end = if is_endless { "" } else { "\nOk(())" };
        let code = format!("in_background(async move {{\n{code}{end}\n}});");
        Ok(match copies.is_empty() {
            true => code,
            false => format!("{{\n{copies}{code}\n}}"),
        })
    }

    pub fn timer(&mut self, call: &CallExpression<'a>, is_again: bool) -> Result<Term> {
        let mut arguments = call.arguments.iter().map(Argument::as_expression);
        let Some(work) = arguments.next().flatten() else {
            return stop(format!("calls {}", self.snippet(&call.callee)));
        };
        let delay = match arguments.next().flatten() {
            Some(delay) => {
                let delay = self.value(delay)?;
                self.by_reference(&delay)?
            }
            None => "0".into(),
        };
        let Some(source) = self.function_at(work) else {
            return stop("sets a timer for a function that is not known");
        };
        let (copies, code) = self.later(call.span, |own| own.steps_of(source.body))?;
        let work = format!("async move {{\n{code}\nOk(())\n}}");
        let code = match is_again {
            false => format!("set_timeout({delay}, {work})"),
            true if copies.iter().any(|copy| copy.is_changed) => {
                return stop("keeps a value between the runs of `setInterval`");
            }
            true if copies.is_empty() => format!("set_interval({delay}, || {work})"),
            true => {
                let again: String = copies
                    .iter()
                    .filter(|copy| !copy.is_plain)
                    .map(|Copy { name, .. }| format!("let {name} = {name}.clone();\n"))
                    .collect();
                format!("set_interval({delay}, move || {{\n{again}{work}\n}})")
            }
        };
        let code = match copies.is_empty() {
            true => code,
            false => format!("{{\n{}{code}\n}}", copied(&copies)),
        };
        Ok(Term::new(code, Kind::Integer))
    }

    pub fn steps_of(&mut self, body: Body<'a>) -> Result<String> {
        match body {
            Body::Statements(statements) => self.statements(statements, Some(Output::Unit), None),
            body => self.quiet_steps(body),
        }
    }

    pub fn drop_locals_of(&mut self, span: Span) {
        let scoping = self.project.files[self.file].semantic.scoping();
        self.locals.retain(|symbol, _| {
            is_part(*symbol) || !span.contains_inclusive(scoping.symbol_span(*symbol))
        });
    }

    pub fn detached(
        &mut self,
        span: Span,
        work: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let (copies, code) = self.later(span, work)?;
        let work = format!("async move {{\n{code}\n}}");
        Ok(match copies.is_empty() {
            true => work,
            false => format!("{{\n{}{work}\n}}", copied(&copies)),
        })
    }

    fn later(
        &mut self,
        span: Span,
        work: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<(Vec<Copy>, String)> {
        self.drop_locals_of(span);
        if self
            .locals
            .keys()
            .any(|symbol| self.is_changed_for_later(*symbol, span))
        {
            return stop(STARTS_CHANGE);
        }
        let mut inner = self.separate(Mode {
            throws: true,
            ..Mode::default()
        });
        if let Some(captures) = &mut inner.captures {
            captures.is_late = true;
            captures.later = Some(span);
        }
        let code = work(&mut inner)?;
        let again = inner.again;
        let code = inner.with_first(code);
        if self.is_shared_in(&code) {
            return stop(STARTS_CHANGE);
        }
        let taken = inner.captures.map(|captures| captures.taken);
        let taken = taken.unwrap_or_default();
        let mut copies = self.copies(&taken, &code)?;
        let mut code = code;
        for copy in &mut copies {
            copy.is_changed = inner.changed.contains(&copy.name);
            if copy.is_changed && self.is_private(taken[&copy.name].symbol, span, again) {
                copy.code = format!("{TAKEN}{}", taken[&copy.name].code);
            }
            let is_given = |token: &&Token<'_>| {
                token.text == copy.name && token.before != Before::Dot && token.after != Some('.')
            };
            let given = names(&code).iter().filter(is_given).count();
            code = match taken[&copy.name].kind {
                Some(Kind::Item) if given > 1 => format!("let {0} = &{0};\n{code}", copy.name),
                Some(Kind::Item) => code.replace(
                    &format!("Some(&{})", copy.name),
                    &format!("Some(&{OWN}{})", copy.name),
                ),
                Some(Kind::Json) if given > 0 => {
                    format!("let {0} = {0}.as_ref();\n{code}", copy.name)
                }
                _ if !self.given.contains_key(&copy.name) => code,
                _ => kept(&code, &copy.name),
            };
        }
        self.changed.extend(inner.changed);
        self.functions.extend(inner.functions);
        Ok((copies, code.replace(WAIT, LATER_WAIT)))
    }

    fn task(&mut self, task: &Expression<'a>) -> Result<String> {
        let (Some(source), Some(parameters)) = (
            self.function_at(task),
            parameters("TaskArgs", "TaskOutput", false),
        ) else {
            return stop("runs a task that is not written in place");
        };
        self.drop_locals_of(task.span());
        if self
            .locals
            .keys()
            .any(|symbol| self.is_changed_for_later(*symbol, task.span()))
        {
            return stop("runs a task that changes a value which is read later");
        }
        let mut taken = None;
        let mut changed = HashSet::new();
        let mut is_fallible = false;
        let translation = attempts((true, true), false, |mode| {
            is_fallible = mode.throws;
            let mut inner = Translator {
                functions: BTreeMap::new(),
                names: mode.names("args"),
                ..self.separate(mode)
            };
            let (body, is_expression) = inner.function(&source, &parameters, Output::Task)?;
            let parameter = inner.parameter(&parameters, &body);
            taken = inner.captures;
            changed = inner.changed;
            Ok(Translation {
                states: Vec::new(),
                helpers: Vec::new(),
                parameter,
                output: String::new(),
                waits: waits(&body),
                body,
                is_expression,
            })
        });
        let translation =
            translation.map_err(|reason| Stop::Reason(reason.through("runs a task")))?;
        if self.is_shared_in(&translation.body) {
            return stop("runs a task that changes a value which is read later");
        }
        let taken = taken.map(|captures| captures.taken).unwrap_or_default();
        let mut outer = String::new();
        let mut inner = String::new();
        for Copy { name, code, .. } in self.copies(&taken, &translation.body)? {
            outer.push_str(&format!("let {name} = {code};\n"));
            let place = match changed.contains(&name) {
                true => format!("mut {name}"),
                false => name.clone(),
            };
            inner.push_str(&format!("let {place} = {name}.clone();\n"));
        }
        let mut parameter = format!("|{}: TaskArgs|", translation.parameter);
        let body = translation.body;
        let work = match (translation.waits, is_fallible) {
            (true, _) if body.contains("Ok(") => format!("run_async(async move {{\n{body}\n}})"),
            (true, _) => format!("run_async::<Document>(async move {{\n{body}\n}})"),
            (false, true) => {
                parameter.push_str(" -> Result<Document>");
                format!("{{\n{body}\n}}")
            }
            (false, false) if translation.is_expression => body,
            (false, false) => format!("{{\n{body}\n}}"),
        };
        let work = match inner.is_empty() {
            true => work,
            false => format!("{{\n{inner}{work}\n}}"),
        };
        Ok(match outer.is_empty() {
            true if taken.is_empty() => format!("{parameter} {work}"),
            true => format!("move {parameter} {work}"),
            false => format!("{{\n{outer}move {parameter} {work}\n}}"),
        })
    }
}
