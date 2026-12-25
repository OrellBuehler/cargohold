use oxc::{
    ast::ast::{Argument, CallExpression, Expression},
    span::GetSpan,
};
use serde_json::Value;

use super::{
    Captures, HashMap, HashSet, Kind, Local, Result, Stop, Term, Translation, Translator, attempts,
    members::parameters, outputs::Output, stop, values::Property, waits,
};
use crate::rust::quote;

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

    fn task(&mut self, task: &Expression<'a>) -> Result<String> {
        let (Some(source), Some(parameters)) = (
            self.function_at(task),
            parameters("TaskArgs", "TaskOutput", false),
        ) else {
            return stop("runs a task that is not written in place");
        };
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
        let translation = attempts(true, false, |mode| {
            is_fallible = mode.throws;
            let mut locals = HashMap::new();
            for (symbol, local) in &self.locals {
                locals.insert(
                    *symbol,
                    match local {
                        Local::Term(term) if self.mode.owns_job => {
                            Local::Term(self.at_present(term.clone()))
                        }
                        Local::Term(term) => Local::Term(term.clone()),
                        Local::Unavailable(reason) => Local::Unavailable(reason.clone()),
                    },
                );
            }
            let mut inner = Translator {
                project: self.project,
                graph: self.graph,
                file: self.file,
                environment: self.environment,
                locals,
                root: self.root,
                names: HashSet::from(["args".to_string()]),
                variables: self.variables.clone(),
                changed: HashSet::new(),
                captures: Some(Captures {
                    outer: self.outer_symbols(),
                    ..Captures::default()
                }),
                filled: HashSet::new(),
                first: Vec::new(),
                mode,
                changes: false,
                ran_task: false,
                is_in_loop: false,
                is_in_callback: false,
                depth: self.depth,
            };
            let (body, is_expression) = inner.function(&source, &parameters, Output::Task)?;
            let parameter = inner.parameter(&parameters, &body);
            taken = inner.captures;
            changed = inner.changed;
            Ok(Translation {
                parameter,
                output: String::new(),
                waits: waits(&body),
                body,
                is_expression,
            })
        });
        let translation =
            translation.map_err(|reason| Stop::Reason(format!("runs a task that {reason}")))?;
        let taken = taken.map(|captures| captures.taken).unwrap_or_default();
        let mut outer = String::new();
        let mut inner = String::new();
        for (name, capture) in &taken {
            let is_further_out = self
                .captures
                .as_ref()
                .is_some_and(|captures| captures.outer.contains(&capture.symbol));
            let code = match is_further_out {
                true => {
                    let term = Term::place(&*capture.code, Kind::Json);
                    self.capture(capture.symbol, term)?.code
                }
                false => capture.code.clone(),
            };
            match capture.is_copied {
                true if code == *name => {}
                true => outer.push_str(&format!("let {name} = {code};\n")),
                false => {
                    outer.push_str(&format!("let {name} = {code}.clone();\n"));
                    let place = match changed.contains(name) {
                        true => format!("mut {name}"),
                        false => name.clone(),
                    };
                    inner.push_str(&format!("let {place} = {name}.clone();\n"));
                }
            }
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
