use oxc::{
    ast::{
        AstKind,
        ast::{BindingPattern, Expression},
    },
    semantic::{AstNodes, NodeId},
    span::{GetSpan, Span},
};

use super::{
    Body, Capture, Kind, LATER_WAIT, Local, Mode, OWN, Output, Part, Result, Source, Stop, Term,
    Translator, WAIT,
    functions::{Given, returns},
    inside, mentions, part, passed,
    responses::RESPONSE_AS_VALUE,
    states::SHARED,
    stop,
    timers::is_started,
    values::bare,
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
    pub is_later: bool,
    is_kept: bool,
    pub is_lent: bool,
    can_fail: bool,
    gives: Gives,
    pub gets_request: bool,
    renews: bool,
    requests: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gives {
    Answer(Option<&'static str>),
    Response,
    Value,
}

fn known_key(key: &str) -> Option<&'static str> {
    const KEYS: &[&str] = &[
        "answer",
        "blocked",
        "denied",
        "err",
        "error",
        "errorResponse",
        "failure",
        "reply",
        "res",
        "response",
        "stop",
    ];
    KEYS.iter().find(|own| **own == key).copied()
}

impl Work {
    pub fn lent(self, is_lent: bool) -> Self {
        Self { is_lent, ..self }
    }

    fn takes_request(self, at: usize) -> bool {
        self.requests & 1 << at != 0
    }

    pub fn rust(self, is_boxed: bool) -> String {
        if self.is_later {
            return "impl Future<Output = Result<()>> + Send + 'static".into();
        }
        let given = if self.is_async {
            "Option<Value>"
        } else {
            "Option<&Value>"
        };
        let mut given: Vec<&str> = (0..self.arity)
            .map(|at| match self.takes_request(at) {
                true => "Req",
                false => given,
            })
            .collect();
        if self.gets_request {
            given.insert(0, "Req");
        }
        let given = given.join(", ");
        let output = match self.gives {
            Gives::Answer(_) => "Answer",
            Gives::Response => "Response",
            Gives::Value => "Option<Value>",
        };
        let life = match self.is_lent && is_boxed {
            true => "'w",
            false => "'f",
        };
        let output = match (self.is_async, self.can_fail) {
            (true, _) => format!("BoxFuture<{life}, Result<{output}>>"),
            (_, true) => format!("Result<{output}>"),
            _ => output.into(),
        };
        let limits = match self.is_async || is_boxed {
            true => format!(" + Send + Sync + {life}"),
            false => String::new(),
        };
        let own = format!("Fn({given}) -> {output}{limits}");
        match (self.is_lent, limits.is_empty()) {
            (false, _) => format!("impl {own}"),
            (true, true) => format!("&dyn {own}"),
            (true, false) if is_boxed => format!("&'f (dyn {own})"),
            (true, false) => format!("&(dyn {own})"),
        }
    }
}

#[derive(Default)]
pub struct Uses {
    is_unknown: bool,
    calls: usize,
    later: usize,
    given: usize,
    lists: usize,
    others: usize,
    requests: u8,
    is_kept: bool,
    waits: bool,
}

impl Uses {
    pub fn unknown() -> Self {
        Self {
            is_unknown: true,
            ..Self::default()
        }
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn uses_of(&self, file: FileId, found: Vec<NodeId>, function: Span) -> Uses {
        let semantic = &self.project.files[file].semantic;
        let nodes = semantic.nodes();
        let mut uses = Uses::default();
        for node in found {
            let own = nodes.kind(node).span();
            let AstKind::CallExpression(call) = nodes.parent_kind(node) else {
                uses.others += 1;
                continue;
            };
            if is_started(nodes, node) {
                uses.calls += 1;
                uses.later += 1;
                continue;
            }
            if call.callee.span() != own {
                match part(&call.callee) {
                    Some(Part::Static(callee))
                        if LIST_METHODS.contains(&callee.property.name.as_str()) =>
                    {
                        uses.lists += 1;
                        uses.waits |= is_waited_for(nodes, nodes.parent_id(node));
                        uses.is_kept |= callee.property.name != "forEach";
                    }
                    _ => uses.others += 1,
                }
                continue;
            }
            uses.calls += 1;
            let call_node = nodes.parent_id(node);
            uses.later += usize::from(self.project.is_called_later(file, call_node, function));
            uses.given = uses.given.max(call.arguments.len());
            for (at, argument) in call.arguments.iter().enumerate().take(8) {
                let argument = argument.as_expression();
                if argument.is_some_and(|own| self.project.is_request(file, own, 0)) {
                    uses.requests |= 1 << at;
                }
            }
            let outer = outer_of(nodes, nodes.parent_id(node));
            uses.waits |= is_waited_for(nodes, nodes.parent_id(node))
                || matches!(
                    nodes.kind(outer),
                    AstKind::ArrowFunctionExpression(_) | AstKind::ReturnStatement(_)
                );
            uses.is_kept |= !matches!(nodes.kind(outer), AstKind::ExpressionStatement(_));
        }
        uses
    }

    pub fn takes_function(&self, file: FileId, source: &Source<'a>) -> bool {
        source.patterns().iter().any(|pattern| {
            let names = pattern.get_binding_identifiers();
            names.iter().any(|name| {
                let semantic = &self.project.files[file].semantic;
                let references = semantic.symbol_references(name.symbol_id());
                let found = references.map(|reference| reference.node_id()).collect();
                let uses = self.uses_of(file, found, source.span);
                uses.calls + uses.lists > 0
            })
        })
    }

    pub fn given_function(
        &mut self,
        argument: &Expression<'a>,
        (file, callee): (FileId, &Source<'a>),
        uses: Uses,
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
        if uses.is_unknown {
            return stop("gives a function to another one in an unusual way");
        }
        let count = source.parameters.items.len();
        if source.parameters.rest.is_some() || uses.lists > 0 && count > 2 {
            return stop("gives a function to another one in an unusual way");
        }
        let is_async = source.is_async || callee.is_async && uses.waits;
        let renews = is_async && self.project.renews(file, callee.span);
        let work = Work {
            arity: match (uses.lists, uses.others) {
                (0, 0) => uses.given,
                (0, _) => uses.given.max(count),
                _ => uses.given.max(count.max(1)),
            },
            is_async: is_async || uses.later > 0,
            is_later: uses.later > 0,
            is_kept: uses.is_kept,
            is_lent: false,
            can_fail: false,
            gives: Gives::Value,
            gets_request: renews && uses.requests == 0,
            renews,
            requests: if is_async { uses.requests } else { 0 },
        };
        if work.is_later {
            let is_once = uses.calls == 1 && uses.given + uses.lists + uses.others == 0;
            return match is_once {
                true => self.function_for_later(argument, work).map(Some),
                false => stop("gives a function to another one in an unusual way"),
            };
        }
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
            return self.async_function(argument, source, work);
        }
        let before = self.clone();
        let ways = (work.arity, work.is_kept);
        let ((code, gives), can_fail) = match self.sync_function(argument, source, ways, false) {
            Err(Stop::Throws) => {
                *self = before;
                (self.sync_function(argument, source, ways, true)?, true)
            }
            code => (code?, false),
        };
        Ok(Term::new(
            code,
            Kind::Function(Work {
                can_fail,
                gives,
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
        is_kept: bool,
    ) -> Result<(String, Gives)> {
        if self.function_at(argument).is_none() {
            let term = self.call_with(argument, given)?;
            let gives = match term.kind {
                Kind::Answer => Gives::Answer(term.constant.as_str().and_then(known_key)),
                Kind::Response => Gives::Response,
                _ => Gives::Value,
            };
            let code = match gives {
                Gives::Value => self.json_option(&term, true)?,
                _ => term.code,
            };
            return Ok((self.leaf(code), gives));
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
        let mut gives = Gives::Value;
        let code = match source.body {
            Body::Statements(own) if source.gives() == Output::Unit && !returns(own, |_| true) => {
                format!("{}\n{last}", self.steps_of(source.body)?)
            }
            body => match self.body(body, Output::FieldValue) {
                Err(Stop::Reason(reason)) => {
                    self.clone_from(&before);
                    match (self.body(body, Output::Response), body) {
                        (Ok(code), _) => {
                            gives = Gives::Response;
                            code
                        }
                        (Err(Stop::Reason(_)), _) if reason.is(RESPONSE_AS_VALUE) => {
                            self.clone_from(&before);
                            let answers = std::mem::take(&mut self.answers);
                            let code = self.body(body, Output::Answer);
                            let answers = std::mem::replace(&mut self.answers, answers);
                            let key = answers.key.as_deref().and_then(known_key);
                            let is_known = key.is_some() == answers.key.is_some();
                            if !is_known || key.is_some() == answers.is_whole {
                                return stop(reason);
                            }
                            gives = Gives::Answer(key);
                            code?
                        }
                        (Err(Stop::Reason(_)), Body::Value(_)) => {
                            *self = before;
                            match self.steps_of(body) {
                                Err(Stop::Reason(_)) => return stop(reason),
                                Ok(steps) if is_kept && mentions(&steps, "in_background") => {
                                    return stop(reason);
                                }
                                steps => format!("{}\n{last}", steps?),
                            }
                        }
                        (Err(Stop::Reason(_)), _) => return stop(reason),
                        (Err(stop), _) => return Err(stop),
                    }
                }
                code => code?,
            },
        };
        Ok((self.with_changes(self.with_first(code)), gives))
    }

    fn sync_function(
        &mut self,
        argument: &Expression<'a>,
        source: &Source<'a>,
        (arity, is_kept): (usize, bool),
        can_fail: bool,
    ) -> Result<(String, Gives)> {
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
        let code = self.inside_callback(|own| own.work_body(argument, source, &given, is_kept));
        self.first = first;
        let own = std::mem::replace(&mut self.changed, changed);
        self.mode = mode;
        self.names = all.clone();
        let (code, gives) = code?;
        if let Some(name) = own.iter().find(|name| all.contains(*name)) {
            return Err(self.shares(name));
        }
        let code = self.with_own_locks(code)?;
        let code = closure(&names, &code, false, |code| match code.contains('\n') {
            true => format!("{{\n{code}\n}}"),
            false => code.into(),
        });
        Ok((code, gives))
    }

    fn async_function(
        &mut self,
        argument: &Expression<'a>,
        source: &Source<'a>,
        work: Work,
    ) -> Result<Term> {
        self.drop_locals_of(argument.span());
        let mut inner = self.separate(Mode {
            throws: true,
            copied: self.mode.copied.clone(),
            inlined: self.mode.inlined.clone(),
            is_inline: self.mode.is_inline,
            ..Mode::default()
        });
        inner.is_in_callback = false;
        if let Some(captures) = &mut inner.captures {
            captures.is_renewed = work.gets_request;
            captures.given = Some(argument.span());
        }
        if work.gets_request {
            inner.given.retain(|_, kind| *kind != Given::Request);
            let given = &inner.given;
            inner
                .lent
                .retain(|name| !self.given.contains_key(name) || given.contains_key(name));
        }
        let mut names = inner.parameters_of(source, work.arity);
        let given: Vec<Term> = names
            .iter()
            .enumerate()
            .map(|(at, name)| match work.takes_request(at) {
                true => Term::place(&**name, Kind::Request),
                false => Term::place(&**name, Kind::Owned),
            })
            .collect();
        let own = given.iter().find(|own| own.kind == Kind::Request);
        if let Some(own) = own {
            inner.request = Some(own.code.clone());
        }
        let (mut code, gives) = inner.work_body(argument, source, &given, work.is_kept)?;
        code = inner.with_locks(code)?;
        let taken = inner.captures.map(|captures| captures.taken);
        let locks = self.locks_in(&code).into_iter();
        let mut lines: String = locks
            .map(|lock| format!("let {lock} = &{lock};\n"))
            .collect();
        let mut request = None;
        for (name, capture) in taken.iter().flatten() {
            if !mentions(&code, name) {
                continue;
            }
            if inner.changed.contains(name) {
                return Err(self.shares(&capture.code));
            }
            if work.renews && !work.gets_request && capture.kind == Some(Kind::Request) {
                return stop("uses two requests in a function that is given to another one");
            }
            let place = self.outer_place(capture)?;
            if work.gets_request && capture.kind == Some(Kind::Request) {
                if request.replace((name.clone(), place)).is_some() {
                    return stop("uses two requests in a function that is given to another one");
                }
                continue;
            }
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
        let mut code = inside(&code).unwrap_or(&code).to_string();
        if work.gets_request {
            let name = request.as_ref().map_or("_", |(name, _)| name);
            if inner.changes {
                code = format!("let mut {name} = {name};\n{code}");
            }
            if self.given.contains_key(name) {
                code = code.replace(&format!("&{name}"), &format!("&{OWN}{name}"));
            }
            names.insert(0, name.into());
        } else if inner.changes {
            return stop(SHARED);
        }
        let code = closure(&names, &code, true, |code| {
            let code = format!("Box::pin(async move {{\n{code}\n}})");
            match lines.is_empty() {
                true => code,
                false => format!("{{\n{lines}{code}\n}}"),
            }
        });
        let work = Work {
            can_fail: true,
            gives,
            ..work
        };
        let mut term = Term::new(code, Kind::Function(work));
        if let Some((_, place)) = request {
            term.constant = place.into();
        }
        Ok(term)
    }

    pub fn outer_place(&mut self, capture: &Capture) -> Result<String> {
        let is_further_out = self
            .captures
            .as_ref()
            .is_some_and(|captures| captures.outer.contains(&capture.symbol));
        if !is_further_out {
            return Ok(capture.code.clone());
        }
        let own = match self.locals.get(&capture.symbol) {
            Some(Local::Term(own)) if own.code == capture.code => Some(own.kind),
            _ => None,
        };
        let kind = capture.kind.or(own).unwrap_or(Kind::Json);
        let term = Term::place(&*capture.code, kind);
        Ok(self.capture(capture.symbol, term)?.code)
    }

    pub fn given_term(&self, callee: &Expression<'a>) -> Option<(Term, Work)> {
        let Some(Local::Term(term)) = self.local_of(callee) else {
            return None;
        };
        match term.kind {
            Kind::Function(work) => Some((term.clone(), work)),
            _ => None,
        }
    }

    pub fn call_given_function(
        &mut self,
        (function, work): (Term, Work),
        given: &[Term],
    ) -> Result<Term> {
        if work.is_later {
            return self.wait(&function.code, Kind::Undefined);
        }
        let mut arguments = Vec::new();
        if work.gets_request {
            arguments.push(format!("{}.clone()", self.present_request()?));
        }
        for at in 0..work.arity {
            if work.takes_request(at) {
                arguments.push(match given.get(at) {
                    Some(term) if term.kind != Kind::Request => {
                        return stop("gives a request that can be missing");
                    }
                    Some(term) if !term.is_place => bare(&term.code).into(),
                    Some(term) => format!("{}.clone()", term.code),
                    None => return stop("gives a request that can be missing"),
                });
                continue;
            }
            arguments.push(match (given.get(at), work.is_async) {
                (None, _) => "None".into(),
                (Some(term), true) => self.json_option(term, false)?,
                (Some(term), false) => self.lent_option(term)?,
            });
        }
        let code = format!("{}({})", function.code, arguments.join(", "));
        let kind = match work.gives {
            Gives::Answer(_) => Kind::Answer,
            Gives::Response => Kind::Response,
            Gives::Value => Kind::Owned,
        };
        let mut term = match (work.is_async, work.can_fail) {
            (true, _) => self.wait(&code, kind)?,
            (_, true) => {
                self.must_throw()?;
                Term::new(format!("{code}?"), kind)
            }
            _ => Term::new(code, kind),
        };
        if let Gives::Answer(Some(key)) = work.gives {
            term.constant = key.into();
        }
        Ok(term)
    }
}

pub fn outer_of(nodes: &AstNodes<'_>, node: NodeId) -> NodeId {
    let mut outer = nodes.parent_id(node);
    while matches!(
        nodes.kind(outer),
        AstKind::ParenthesizedExpression(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSNonNullExpression(_)
    ) {
        outer = nodes.parent_id(outer);
    }
    outer
}

fn is_waited_for(nodes: &AstNodes<'_>, node: NodeId) -> bool {
    let mut outer = outer_of(nodes, node);
    loop {
        match nodes.kind(outer) {
            AstKind::AwaitExpression(_) => return true,
            AstKind::CallExpression(call) => {
                return matches!(part(&call.callee), Some(Part::Static(callee))
                    if matches!(callee.object.get_inner_expression(), Expression::Identifier(name)
                        if name.name == "Promise"));
            }
            AstKind::ArrayExpression(_) | AstKind::SpreadElement(_) => {
                outer = outer_of(nodes, outer);
            }
            _ => return false,
        }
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
