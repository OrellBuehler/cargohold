use oxc::{
    ast::{
        AstKind,
        ast::{BindingPattern, Expression},
    },
    semantic::SymbolId,
    span::GetSpan,
};

use super::{
    Body, Capture, Kind, LATER_WAIT, Local, Mode, Output, Part, Result, Source, Stop, Term,
    Translator, WAIT, mentions, part, passed, states::has_state, stop,
};
use crate::project::FileId;

const LIST_METHODS: &[&str] = &[
    "every",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "flatMap",
    "forEach",
    "map",
    "some",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub arity: usize,
    pub is_async: bool,
    can_fail: bool,
    gives_response: bool,
}

impl Work {
    pub fn rust(self, is_boxed: bool) -> String {
        let given = if self.is_async {
            "Option<Value>"
        } else {
            "Option<&Value>"
        };
        let given = vec![given; self.arity].join(", ");
        let output = match self.gives_response {
            true => "Response",
            false => "Option<Value>",
        };
        let output = match (self.is_async, self.can_fail) {
            (true, _) => format!("BoxFuture<'f, Result<{output}>>"),
            (_, true) => format!("Result<{output}>"),
            _ => output.into(),
        };
        let limits = match (self.is_async, is_boxed) {
            (true, true) => " + Send + Sync + 'f",
            (true, false) => " + Send + Sync",
            _ => "",
        };
        format!("impl Fn({given}) -> {output}{limits}")
    }
}

#[derive(Default)]
pub struct Uses {
    calls: usize,
    given: usize,
    lists: usize,
    others: usize,
    waits: bool,
}

impl<'a> Translator<'_, 'a> {
    fn uses_of(&self, file: FileId, symbol: SymbolId) -> Uses {
        let semantic = &self.project.files[file].semantic;
        let nodes = semantic.nodes();
        let mut uses = Uses::default();
        for reference in semantic.symbol_references(symbol) {
            let node = reference.node_id();
            let own = nodes.kind(node).span();
            let AstKind::CallExpression(call) = nodes.parent_kind(node) else {
                uses.others += 1;
                continue;
            };
            if call.callee.span() != own {
                match part(&call.callee) {
                    Some(Part::Static(callee))
                        if LIST_METHODS.contains(&callee.property.name.as_str()) =>
                    {
                        uses.lists += 1;
                    }
                    _ => uses.others += 1,
                }
                continue;
            }
            uses.calls += 1;
            uses.given = uses.given.max(call.arguments.len());
            let mut outer = nodes.parent_id(nodes.parent_id(node));
            while matches!(
                nodes.kind(outer),
                AstKind::ParenthesizedExpression(_)
                    | AstKind::TSAsExpression(_)
                    | AstKind::TSNonNullExpression(_)
            ) {
                outer = nodes.parent_id(outer);
            }
            uses.waits |= matches!(
                nodes.kind(outer),
                AstKind::ArrowFunctionExpression(_)
                    | AstKind::AwaitExpression(_)
                    | AstKind::ReturnStatement(_)
            );
        }
        uses
    }

    pub fn takes_function(&self, file: FileId, source: &Source<'a>) -> bool {
        source.patterns().iter().any(|pattern| {
            let names = pattern.get_binding_identifiers();
            names.iter().any(|name| {
                let uses = self.uses_of(file, name.symbol_id());
                uses.calls + uses.lists > 0
            })
        })
    }

    pub fn given_function(
        &mut self,
        argument: &Expression<'a>,
        (file, callee): (FileId, &Source<'a>),
        pattern: &BindingPattern<'a>,
    ) -> Result<Option<Term>> {
        let source = match self.function_at(argument) {
            Some(source) => source,
            None => match argument.get_inner_expression() {
                Expression::ComputedMemberExpression(_)
                | Expression::Identifier(_)
                | Expression::StaticMemberExpression(_) => match self.function_called(argument) {
                    Some((_, source)) => source,
                    None => return Ok(None),
                },
                _ => return Ok(None),
            },
        };
        let Some(name) = pattern.get_binding_identifier() else {
            return stop("gives a function to another one in an unusual way");
        };
        let uses = self.uses_of(file, name.symbol_id());
        let count = source.parameters.items.len();
        if source.parameters.rest.is_some() || uses.lists > 0 && count > 2 {
            return stop("gives a function to another one in an unusual way");
        }
        let work = Work {
            arity: match (uses.lists, uses.others) {
                (0, 0) => uses.given,
                (0, _) => uses.given.max(count),
                _ => uses.given.max(count.max(1)),
            },
            is_async: source.is_async || callee.is_async && uses.waits,
            can_fail: false,
            gives_response: false,
        };
        let mode = self.mode.clone();
        self.mode.throws = false;
        self.mode.fills_output = false;
        let place = self.place(argument.span(), work);
        self.mode = mode;
        let work = self.unless_failed(place, |own| own.new_function(argument, &source, work));
        work.map(Some)
    }

    fn new_function(
        &mut self,
        argument: &Expression<'a>,
        source: &Source<'a>,
        work: Work,
    ) -> Result<Term> {
        if work.is_async {
            let (code, gives_response) = self.async_function(argument, source, work.arity)?;
            let work = Work {
                can_fail: true,
                gives_response,
                ..work
            };
            return Ok(Term::new(code, Kind::Function(work)));
        }
        let before = self.clone();
        let ((code, gives_response), can_fail) =
            match self.sync_function(argument, source, work.arity, false) {
                Err(Stop::Throws) => {
                    *self = before;
                    (
                        self.sync_function(argument, source, work.arity, true)?,
                        true,
                    )
                }
                code => (code?, false),
            };
        Ok(Term::new(
            code,
            Kind::Function(Work {
                can_fail,
                gives_response,
                ..work
            }),
        ))
    }

    fn parameters_of(&mut self, source: &Source<'a>, arity: usize) -> Vec<String> {
        let patterns = source.patterns();
        let names = (0..arity).map(|at| match patterns.get(at) {
            Some(BindingPattern::BindingIdentifier(name)) => self.name(name.name.as_str()),
            _ => self.name("given"),
        });
        names.collect()
    }

    fn work_body(
        &mut self,
        argument: &Expression<'a>,
        source: &Source<'a>,
        given: &[Term],
    ) -> Result<(String, bool)> {
        if self.function_at(argument).is_none() {
            let term = self.call_with(argument, given)?;
            let is_response = term.kind == Kind::Response;
            let code = match is_response {
                true => term.code,
                false => self.json_option(&term, true)?,
            };
            return Ok((self.leaf(code), is_response));
        }
        for (at, parameter) in source.parameters.items.iter().enumerate() {
            let term = given.get(at).cloned().unwrap_or_else(Term::undefined);
            let term = match &parameter.initializer {
                Some(default) => self.with_default(term, default, &parameter.pattern),
                None => Ok(term),
            };
            self.bind(&parameter.pattern, term);
        }
        let last = if self.mode.throws { "Ok(None)" } else { "None" };
        let before = self.clone();
        let mut is_response = false;
        let code = match source.body {
            Body::Statements(_) if source.gives() == Output::Unit => {
                format!("{}\n{last}", self.steps_of(source.body)?)
            }
            body => match self.body(body, Output::FieldValue) {
                Err(Stop::Reason(reason)) => {
                    self.clone_from(&before);
                    match (self.body(body, Output::Response), body) {
                        (Ok(code), _) => {
                            is_response = true;
                            code
                        }
                        (Err(Stop::Reason(_)), Body::Value(_)) => {
                            *self = before;
                            format!("{}\n{last}", self.steps_of(body)?)
                        }
                        (Err(Stop::Reason(_)), _) => return stop(reason),
                        (Err(stop), _) => return Err(stop),
                    }
                }
                code => code?,
            },
        };
        Ok((self.with_changes(self.with_first(code)), is_response))
    }

    fn sync_function(
        &mut self,
        argument: &Expression<'a>,
        source: &Source<'a>,
        arity: usize,
        can_fail: bool,
    ) -> Result<(String, bool)> {
        let all = self.names.clone();
        let names = self.parameters_of(source, arity);
        let given: Vec<Term> = names
            .iter()
            .map(|name| Term::new(&**name, Kind::Json))
            .collect();
        let mode = self.mode.clone();
        self.mode.throws = can_fail;
        self.mode.fills_output = false;
        let changed = std::mem::take(&mut self.changed);
        let first = std::mem::take(&mut self.first);
        let code = self.inside_callback(|own| own.work_body(argument, source, &given));
        self.first = first;
        let own = std::mem::replace(&mut self.changed, changed);
        self.mode = mode;
        self.names = all.clone();
        let (code, is_response) = code?;
        if own.iter().any(|name| all.contains(name)) {
            return stop("changes a value in a function that is given to another one");
        }
        let code = closure(&names, &code, false, |code| match code.contains('\n') {
            true => format!("{{\n{code}\n}}"),
            false => code.into(),
        });
        Ok((code, is_response))
    }

    fn async_function(
        &mut self,
        argument: &Expression<'a>,
        source: &Source<'a>,
        arity: usize,
    ) -> Result<(String, bool)> {
        let mut inner = self.separate(Mode {
            throws: true,
            copied: self.mode.copied.clone(),
            inlined: self.mode.inlined.clone(),
            is_inline: self.mode.is_inline,
            ..Mode::default()
        });
        inner.is_in_callback = false;
        let names = inner.parameters_of(source, arity);
        let given: Vec<Term> = names
            .iter()
            .map(|name| Term::place(&**name, Kind::Owned))
            .collect();
        let (mut code, is_response) = inner.work_body(argument, source, &given)?;
        if has_state(&code) {
            return stop("uses a value which changes in a function that is given to another one");
        }
        let taken = inner.captures.map(|captures| captures.taken);
        let mut lines = String::new();
        for (name, capture) in taken.iter().flatten() {
            if !mentions(&code, name) {
                continue;
            }
            if inner.changed.contains(name) {
                return stop("changes a value in a function that is given to another one");
            }
            let place = self.outer_place(capture)?;
            match capture.is_copied {
                true if place == *name => {}
                true => lines.push_str(&format!("let {name} = {place};\n")),
                false => {
                    lines.push_str(&format!("let {name} = &{place};\n"));
                    code = passed(&code, name);
                }
            }
        }
        self.functions.extend(inner.functions);
        let code = code.replace(WAIT, LATER_WAIT);
        let code = closure(&names, &code, true, |code| {
            let code = format!("Box::pin(async move {{\n{code}\n}})");
            match lines.is_empty() {
                true => code,
                false => format!("{{\n{lines}{code}\n}}"),
            }
        });
        Ok((code, is_response))
    }

    fn outer_place(&mut self, capture: &Capture) -> Result<String> {
        let is_further_out = self
            .captures
            .as_ref()
            .is_some_and(|captures| captures.outer.contains(&capture.symbol));
        if !is_further_out {
            return Ok(capture.code.clone());
        }
        let term = Term::place(&*capture.code, capture.kind.unwrap_or(Kind::Json));
        Ok(self.capture(capture.symbol, term)?.code)
    }

    pub fn given_term(&self, callee: &Expression<'a>) -> Option<(Term, Work)> {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        match self.locals.get(&self.symbol(name)?) {
            Some(Local::Term(term)) => match term.kind {
                Kind::Function(work) => Some((term.clone(), work)),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn call_given_function(
        &mut self,
        (function, work): (Term, Work),
        given: &[Term],
    ) -> Result<Term> {
        let mut arguments = Vec::new();
        for at in 0..work.arity {
            arguments.push(match (given.get(at), work.is_async) {
                (None, _) => "None".into(),
                (Some(term), true) => self.json_option(term, false)?,
                (Some(term), false) => self.lent_option(term)?,
            });
        }
        let code = format!("{}({})", function.code, arguments.join(", "));
        let kind = match work.gives_response {
            true => Kind::Response,
            false => Kind::Owned,
        };
        if work.is_async {
            return self.wait(&code, kind);
        }
        if work.can_fail {
            self.must_throw()?;
            return Ok(Term::new(format!("{code}?"), kind));
        }
        Ok(Term::new(code, kind))
    }
}

fn closure(names: &[String], code: &str, is_async: bool, body: impl Fn(&str) -> String) -> String {
    let shown: Vec<&str> = names
        .iter()
        .map(|name| match mentions(code, name) {
            true => name.as_str(),
            false => "_",
        })
        .collect();
    let mut code = code.to_string();
    if !is_async {
        for name in names {
            code = passed(&code, name);
        }
    }
    format!("|{}| {}", shown.join(", "), body(&code))
}
