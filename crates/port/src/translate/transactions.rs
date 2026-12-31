use std::collections::HashSet;

use oxc::{
    ast::{
        AstKind,
        ast::{
            AssignmentExpression, AssignmentTarget, CallExpression, Expression, FormalParameter,
            ObjectExpression, ObjectPropertyKind, Statement, TryStatement, UnaryExpression,
        },
    },
    semantic::NodeId,
    span::{GetSpan, Span},
    syntax::operator::{AssignmentOperator, UnaryOperator},
};

use super::{
    Kind, Local, Part, Result, Term, Translator,
    callbacks::only_expressions,
    conditions::Condition,
    functions::function_of,
    maybe::{optional, whole},
    part, stop,
    values::Property,
    waits,
};
use crate::{
    json,
    project::{FileId, Project, Resolved},
};

const MAX_STEPS: usize = 8;
const COMPUTES: &str = "computes the request";
const PROPERTY: &str = "transactionID";
const PLACE: &str = ".transaction";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Begin,
    Commit,
    Kill,
    Remove,
    Restore,
    Set,
}

fn holds(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn reads_transaction(expression: &Expression<'_>) -> bool {
    matches!(part(expression), Some(Part::Static(member)) if member.property.name == PROPERTY)
}

fn sets_transaction(object: &ObjectExpression<'_>) -> bool {
    object.properties.iter().any(|property| match property {
        ObjectPropertyKind::ObjectProperty(own) => json::key(&own.key).as_deref() == Some(PROPERTY),
        _ => false,
    })
}

fn changed_request<'e, 'a>(assignment: &'e AssignmentExpression<'a>) -> Option<&'e Expression<'a>> {
    match &assignment.left {
        AssignmentTarget::StaticMemberExpression(member) if member.property.name == PROPERTY => {
            Some(&member.object)
        }
        _ => None,
    }
}

pub fn is_transaction(term: &Term) -> bool {
    whole(term.kind) == Some(Kind::Transaction)
}

pub fn lent(id: &Term) -> String {
    match id.kind {
        Kind::Transaction => format!("Some(&{})", id.code),
        _ => format!("{}.as_ref()", id.code),
    }
}

impl<'a> Project<'a> {
    fn step_of(&self, file: FileId, kind: AstKind<'a>) -> Option<Step> {
        let semantic = &self.files[file].semantic;
        match kind {
            AstKind::AssignmentExpression(assignment) if changed_request(assignment).is_some() => {
                Some(match assignment.right.get_inner_expression() {
                    Expression::NullLiteral(_) => Step::Remove,
                    Expression::Identifier(name) => {
                        let reference = semantic.scoping().get_reference(name.reference_id());
                        let Some(symbol) = reference.symbol_id() else {
                            return Some(Step::Remove);
                        };
                        let is_former = matches!(semantic.symbol_declaration(symbol).kind(),
                            AstKind::VariableDeclarator(own)
                                if own.init.as_ref().is_some_and(reads_transaction));
                        match is_former {
                            true => Step::Restore,
                            false => Step::Set,
                        }
                    }
                    _ => Step::Set,
                })
            }
            AstKind::UnaryExpression(unary)
                if unary.operator == UnaryOperator::Delete
                    && reads_transaction(&unary.argument) =>
            {
                Some(Step::Remove)
            }
            AstKind::CallExpression(call) => match self.called(file, call)? {
                Resolved::Package(package, name) if package == "payload" => match name.as_str() {
                    "commitTransaction" => Some(Step::Commit),
                    "initTransaction" => Some(Step::Begin),
                    "killTransaction" => Some(Step::Kill),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    pub fn takes_request(
        &self,
        file: FileId,
        parameter: &FormalParameter<'a>,
        key: Option<&str>,
    ) -> bool {
        let text = parameter.span.source_text(self.files[file].source);
        let name = parameter.pattern.get_identifier_name();
        match key {
            Some(key) => key == "req",
            None => name.is_some_and(|name| name == "req") || text.contains("PayloadRequest"),
        }
    }

    pub fn is_request(&self, file: FileId, expression: &Expression<'a>, steps: usize) -> bool {
        if steps > MAX_STEPS {
            return false;
        }
        let is_request = |own: &Expression<'a>| self.is_request(file, own, steps + 1);
        match expression.get_inner_expression() {
            Expression::AwaitExpression(own) => is_request(&own.argument),
            Expression::CallExpression(call) => matches!(self.called(file, call),
                Some(Resolved::Package(package, name))
                    if package == "payload" && name == "createPayloadRequest"),
            Expression::ConditionalExpression(own) => {
                is_request(&own.consequent) && is_request(&own.alternate)
            }
            Expression::Identifier(name) => {
                let semantic = &self.files[file].semantic;
                let reference = semantic.scoping().get_reference(name.reference_id());
                let Some(symbol) = reference.symbol_id() else {
                    return false;
                };
                match semantic.symbol_declaration(symbol).kind() {
                    AstKind::VariableDeclarator(own) if own.id.is_binding_identifier() => {
                        own.init.as_ref().is_some_and(is_request)
                    }
                    AstKind::FormalParameter(own) if own.pattern.is_binding_identifier() => {
                        let text = own.span.source_text(self.files[file].source);
                        name.name == "req" || text.contains("PayloadRequest")
                    }
                    _ => name.name == "req",
                }
            }
            Expression::ObjectExpression(object) => {
                sets_transaction(object) || self.copies_request(file, object, steps)
            }
            _ => false,
        }
    }

    fn makes_requests(&self) -> bool {
        *self.copies_requests.get_or_init(|| {
            (0..self.files.len()).any(|file| {
                let mut nodes = self.files[file].semantic.nodes().iter();
                nodes.any(|node| {
                    matches!(node.kind(), AstKind::ObjectExpression(object)
                        if sets_transaction(object) || self.copies_request(file, object, 0))
                })
            })
        })
    }

    fn copies_request(&self, file: FileId, object: &ObjectExpression<'a>, steps: usize) -> bool {
        object.properties.iter().any(|property| {
            matches!(property, ObjectPropertyKind::SpreadProperty(own)
                if self.is_request(file, &own.argument, steps + 1))
        })
    }

    fn called(&self, file: FileId, call: &CallExpression<'a>) -> Option<Resolved> {
        let Expression::Identifier(name) = call.callee.get_inner_expression() else {
            return None;
        };
        let scoping = self.files[file].semantic.scoping();
        let symbol = scoping.get_reference(name.reference_id()).symbol_id()?;
        Some(self.resolve(file, symbol))
    }

    fn steps_in(&self, file: FileId, span: Span) -> Vec<(NodeId, Span, Step)> {
        let nodes = self.files[file].semantic.nodes().iter();
        nodes
            .filter(|node| holds(span, node.span()))
            .filter_map(|node| Some((node.id(), node.span(), self.step_of(file, node.kind())?)))
            .collect()
    }

    pub fn renews(&self, file: FileId, span: Span) -> bool {
        let mut seen = HashSet::new();
        let mut open = vec![(file, span)];
        while let Some((file, span)) = open.pop() {
            if !seen.insert((file, span.start)) {
                continue;
            }
            for node in self.files[file].semantic.nodes().iter() {
                if !holds(span, node.span()) {
                    continue;
                }
                if self.step_of(file, node.kind()).is_some() {
                    return true;
                }
                if let AstKind::CallExpression(call) = node.kind()
                    && let Some(Resolved::Local(file, symbol)) = self.called(file, call)
                    && let Some(called) = function_of(self, file, symbol)
                {
                    open.push((file, called.span));
                }
            }
        }
        false
    }

    pub fn has_steps(&self, file: FileId, span: Span) -> bool {
        !self.steps_in(file, span).is_empty()
    }

    pub fn leaves_request(&self, file: FileId, span: Span) -> bool {
        let steps = self.steps_in(file, span);
        let closing: Vec<_> = steps
            .iter()
            .filter_map(|step| self.closing_try(file, step, &steps))
            .collect();
        !closing.is_empty()
            && steps.iter().all(|(node, own, _)| {
                let mut closing = closing.iter();
                closing.any(|(step, last)| step == node || holds(*last, *own))
            })
    }

    fn closing_try(
        &self,
        file: FileId,
        (node, own, step): &(NodeId, Span, Step),
        steps: &[(NodeId, Span, Step)],
    ) -> Option<(NodeId, Span)> {
        let nodes = self.files[file].semantic.nodes();
        let has = |span: Option<Span>, wanted: &[Step]| {
            let mut found = steps.iter().filter(|(_, own, step)| {
                span.is_some_and(|span| holds(span, *own)) && wanted.contains(step)
            });
            found.any(|(_, own, _)| {
                !nodes.iter().any(|node| {
                    let is_return = matches!(node.kind(), AstKind::ReturnStatement(_));
                    is_return
                        && span.is_some_and(|span| holds(span, node.span()))
                        && node.span().end < own.start
                })
            })
        };
        let ends = |last: &TryStatement<'a>| {
            let block = Some(last.block.span);
            let handler = last.handler.as_ref().map(|own| own.span);
            let finalizer = last.finalizer.as_ref().map(|own| own.span);
            match step {
                Step::Begin => {
                    (has(block, &[Step::Commit]) || has(finalizer, &[Step::Commit]))
                        && (has(handler, &[Step::Kill]) || has(finalizer, &[Step::Kill]))
                }
                Step::Remove => has(finalizer, &[Step::Restore]),
                Step::Set => {
                    let after = [Step::Remove, Step::Restore];
                    has(finalizer, &after) || has(block, &after) && has(handler, &after)
                }
                Step::Commit | Step::Kill | Step::Restore => false,
            }
        };
        let mut inner = *own;
        let mut is_first = true;
        for outer in nodes.ancestor_ids(*node) {
            let list: &[Statement<'a>] = match nodes.kind(outer) {
                AstKind::ArrowFunctionExpression(_) | AstKind::Function(_) => return None,
                AstKind::TryStatement(last) if holds(last.block.span, *own) && ends(last) => {
                    return Some((*node, last.span));
                }
                AstKind::BlockStatement(block) => &block.body,
                AstKind::FunctionBody(body) => &body.statements,
                _ => &[],
            };
            let at = list.iter().position(|step| step.span() == inner);
            if let Some(at) = at
                && std::mem::take(&mut is_first)
                && let Some(Statement::TryStatement(last)) = list.get(at + 1)
                && ends(last)
            {
                return Some((*node, last.span));
            }
            inner = nodes.kind(outer).span();
        }
        None
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn transaction_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if !matches!(
            method,
            "beginTransaction" | "commitTransaction" | "rollbackTransaction"
        ) {
            return Ok(None);
        }
        let Ok(object) = self.try_out(|own| own.value(&callee.object)) else {
            return Ok(None);
        };
        if object.kind != Kind::Database {
            return Ok(None);
        }
        let given = only_expressions(&call.arguments).unwrap_or_default();
        let cms = &object.code;
        if let ("beginTransaction", []) = (method, given.as_slice()) {
            let code = format!("{cms}.db.begin_transaction()");
            return self.wait(&code, Kind::MaybeTransaction).map(Some);
        }
        let [id] = given.as_slice() else {
            return stop(format!("calls `{method}` in an unusual way"));
        };
        let id = self.transaction(id)?;
        let code = match (method, id.kind) {
            ("commitTransaction", Kind::Transaction) => {
                format!("{cms}.commit_transaction(&{})", id.code)
            }
            ("commitTransaction", Kind::MaybeTransaction) => {
                format!("commit_if_open(&{cms}, {}.as_ref())", id.code)
            }
            ("rollbackTransaction", Kind::Transaction) => {
                format!("{cms}.rollback_transaction(&{})", id.code)
            }
            ("rollbackTransaction", Kind::MaybeTransaction) => {
                format!("roll_back_if_open(&{cms}, {}.as_ref())", id.code)
            }
            _ => return stop(format!("calls `{method}` with something else than an id")),
        };
        self.wait(&code, Kind::Undefined).map(Some)
    }

    pub fn transaction(&mut self, id: &Expression<'a>) -> Result<Term> {
        match id.get_inner_expression() {
            Expression::CallExpression(call)
                if self.is_global(&call.callee) && self.snippet(&call.callee) == "`String`" =>
            {
                match only_expressions(&call.arguments).as_deref() {
                    Some([id]) => self.transaction(id),
                    _ => stop("calls `String` in an unusual way"),
                }
            }
            Expression::TemplateLiteral(own)
                if own.expressions.len() == 1
                    && own.quasis.iter().all(|text| text.value.raw.is_empty()) =>
            {
                self.transaction(&own.expressions[0])
            }
            Expression::AwaitExpression(id) => self.transaction(&id.argument),
            _ => self.value(id),
        }
    }

    pub fn set_transaction(
        &mut self,
        assignment: &AssignmentExpression<'a>,
        right: &Expression<'a>,
    ) -> Result<Option<String>> {
        let Some(req) = changed_request(assignment) else {
            return Ok(None);
        };
        let object = req;
        let req = self.value(object)?;
        if req.kind != Kind::Request {
            return Ok(None);
        }
        if assignment.operator != AssignmentOperator::Assign {
            return stop("changes the transaction of a request in an unusual way");
        }
        let id = self.transaction(right)?;
        let Some(id) = optional(&id).filter(|_| {
            matches!(
                id.kind,
                Kind::Constant | Kind::MaybeTransaction | Kind::Transaction | Kind::Undefined
            )
        }) else {
            return stop("gives a request something else than a transaction");
        };
        self.renew((object, &req), &id, assignment.span).map(Some)
    }

    pub fn unset_transaction(&mut self, removed: &UnaryExpression<'a>) -> Result<Option<String>> {
        let Some(Part::Static(member)) = part(&removed.argument) else {
            return Ok(None);
        };
        if member.property.name != PROPERTY {
            return Ok(None);
        }
        let req = self.value(&member.object)?;
        match req.kind {
            Kind::Request => self
                .renew((&member.object, &req), "None", removed.span)
                .map(Some),
            _ => Ok(None),
        }
    }

    fn renew(
        &mut self,
        (object, req): (&Expression<'a>, &Term),
        id: &str,
        at: Span,
    ) -> Result<String> {
        if self.is_in_callback {
            return stop("changes the transaction of a request inside of a callback");
        }
        if !self.is_own_request(object, req) && !self.is_closed(at) {
            return stop("changes the transaction of a request for others");
        }
        self.change_request(req)?;
        if !req.code.contains('.') && !self.is_read_later(object, at) {
            return Ok(String::new());
        }
        self.forget(&format!("{}{PLACE}", req.code), &format!("`{PROPERTY}`"));
        let code = &req.code;
        Ok(format!(
            "{code} = {code}.with(|parts| parts.transaction = {id});"
        ))
    }

    pub fn own_cms(&self) -> Option<String> {
        if let Some(own) = &self.request {
            return Some(format!("{own}.cms"));
        }
        let mut places = self.locals.values().filter_map(|local| match local {
            Local::Term(term) if term.kind == Kind::Cms => Some(term.code.clone()),
            _ => None,
        });
        places.next()
    }

    pub fn request_object(&mut self, object: &ObjectExpression<'a>) -> Result<Option<Term>> {
        let is_copy = self.project.copies_request(self.file, object, 0);
        if !is_copy && !sets_transaction(object) {
            return Ok(None);
        }
        let mut id = None;
        let mut base = None;
        let mut cms = None;
        let mut parts = String::new();
        let mut has_others = false;
        for property in self.properties(object)? {
            match property {
                Property::Value(key, value) if key == PROPERTY => {
                    let term = self.transaction(value)?;
                    if !is_transaction(&term) && optional(&term).as_deref() != Some("None") {
                        return Ok(None);
                    }
                    id = Some(term);
                }
                Property::Spread(value) => {
                    let term = self.value(value)?;
                    if term.kind != Kind::Request || base.replace(term.code).is_some() {
                        return Ok(None);
                    }
                    if id.is_some() || !parts.is_empty() {
                        return stop(COMPUTES);
                    }
                }
                Property::Value(key, value) if key == "payload" => {
                    let term = self.value(value)?;
                    if term.kind != Kind::Cms {
                        return Ok(None);
                    }
                    cms = Some(term.code);
                }
                Property::Value(key, value) if is_copy => {
                    let part = self.request_part(&key, value)?;
                    parts.push_str(&format!("parts.{key} = {part};\n"));
                }
                _ => has_others = true,
            }
        }
        let id = id.filter(|id| base.is_some() || is_transaction(id));
        if id.is_none() && (!is_copy || base.is_none()) {
            return Ok(None);
        }
        if has_others {
            return stop(COMPUTES);
        }
        let id = id.map(|id| match is_transaction(&id) {
            true => lent(&id),
            false => "None".into(),
        });
        let code = match (base, id, cms.or_else(|| self.own_cms())) {
            (Some(req), Some(id), _) => {
                format!("request_with({}, {id})", self.lent_request(&req))
            }
            (Some(req), None, _) => format!("request_copy({})", self.lent_request(&req)),
            (None, Some(id), Some(cms)) => format!("request_in(&{cms}, {id})"),
            _ => return stop(COMPUTES),
        };
        let code = match parts.is_empty() {
            true => code,
            false => format!("{code}.with(|parts| {{\n{parts}}})"),
        };
        Ok(Some(Term::new(code, Kind::Request)))
    }

    fn request_part(&mut self, key: &str, value: &Expression<'a>) -> Result<String> {
        let term = self.value(value)?;
        let code = match (key, term.kind) {
            ("context", _) => format!("context_of({})", self.document(&term)?),
            ("headers", Kind::Headers) if term.code.ends_with("req.headers") => {
                format!("{}.clone()", term.code)
            }
            ("locale", Kind::Constant | Kind::Text) => {
                format!("Some({}.into())", self.slug(&term)?)
            }
            ("user", Kind::Undefined) => "None".into(),
            ("user", _) if term.constant.is_null() && term.kind == Kind::Constant => "None".into(),
            ("user", Kind::Optional) if term.code.ends_with("req.user") => {
                format!("{}.clone()", term.code)
            }
            ("user", Kind::Document) => format!("Some({}.into())", self.document(&term)?),
            ("user", _) => format!("user_of({})", self.by_reference(&term)?),
            _ => return stop(COMPUTES),
        };
        match waits(&code) || code.contains("?") {
            true => stop(COMPUTES),
            false => Ok(code),
        }
    }

    pub fn made_request(&mut self, options: &Expression<'a>) -> Result<Term> {
        let unknown = || stop("calls `createPayloadRequest` in an unusual way");
        let Expression::ObjectExpression(options) = options.get_inner_expression() else {
            return unknown();
        };
        let mut cms = None;
        let mut fields = String::new();
        for option in self.properties(options)? {
            let Property::Value(key, value) = option else {
                return unknown();
            };
            let term = self.value(value)?;
            let code = match (key.as_str(), term.kind) {
                ("payload", Kind::Cms) => {
                    cms = Some(term.code);
                    continue;
                }
                ("req", Kind::Request) if !term.is_place => term.code,
                ("req", Kind::Request) => format!("{}.clone()", term.code),
                ("user", Kind::Optional) if term.code.ends_with("req.user") => {
                    format!("{}.clone()", term.code)
                }
                ("context", _) => self.document(&term)?,
                ("locale", _) => format!("{}.into()", self.slug(&term)?),
                _ => return stop(format!("passes `{key}` to `createPayloadRequest`")),
            };
            fields.push_str(&format!("{key}: Some({code}), "));
        }
        let Some(cms) = cms else {
            return unknown();
        };
        let options = match fields.is_empty() {
            true => "RequestOptions::default()".into(),
            false => format!("RequestOptions {{ {fields}..RequestOptions::default() }}"),
        };
        Ok(Term::new(
            format!("{cms}.request({options})"),
            Kind::Request,
        ))
    }

    pub fn lent_request(&self, req: &str) -> String {
        match self.is_given(req) {
            true => req.into(),
            false => format!("&{req}"),
        }
    }

    fn is_first_request(&self, req: &str) -> bool {
        !self.given.contains_key(req)
            && req
                .strip_prefix(self.root)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    }

    pub fn headers_test(&self, headers: &Term) -> Option<Condition> {
        let req = headers.code.strip_suffix(".headers")?;
        let can_miss = headers.kind == Kind::Headers
            && headers.is_place
            && !self.is_first_request(req)
            && self.project.makes_requests();
        can_miss.then(|| Condition::new(format!("has_headers({})", self.lent_request(req))))
    }

    pub fn headers_method_test(&mut self, method: &Expression<'a>) -> Option<Condition> {
        let Some(Part::Static(member)) = part(method) else {
            return None;
        };
        let headers = match member.optional {
            true => self.value(&member.object).ok()?,
            false => return None,
        };
        self.headers_test(&headers)
    }

    pub fn request_method(&self, req: &Term) -> Option<Term> {
        let is_from_web = self.is_first_request(&req.code) && self.root == "req";
        let code = format!("method_of({})", self.lent_request(&req.code));
        (!is_from_web).then(|| Term::new(code, Kind::Scalar))
    }

    pub fn is_own_request(&self, object: &Expression<'a>, req: &Term) -> bool {
        self.is_entry && req.code == self.root || self.is_made_here(object)
    }

    fn is_made_here(&self, req: &Expression<'a>) -> bool {
        let Expression::Identifier(name) = req.get_inner_expression() else {
            return false;
        };
        let semantic = &self.project.files[self.file].semantic;
        let Some(symbol) = self.symbol(name) else {
            return false;
        };
        let AstKind::VariableDeclarator(own) = semantic.symbol_declaration(symbol).kind() else {
            return false;
        };
        own.init.as_ref().is_some_and(|init| {
            !matches!(init.get_inner_expression(), Expression::Identifier(_))
                && self.project.is_request(self.file, init, 0)
        })
    }

    fn is_closed(&self, at: Span) -> bool {
        let nodes = self.project.files[self.file].semantic.nodes();
        let around = nodes.iter().filter(|node| {
            let kind = node.kind();
            holds(kind.span(), at)
                && matches!(
                    kind,
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                )
        });
        around
            .last()
            .is_some_and(|own| self.project.leaves_request(self.file, own.span()))
    }

    pub fn change_request(&mut self, req: &Term) -> Result<()> {
        if req.kind != Kind::Request {
            return stop("starts a transaction for a computed request");
        }
        if !self.is_entry && self.request.as_deref() == Some(&*req.code) {
            self.changed.insert(req.code.clone());
            return Ok(());
        }
        if self.captures.is_some() {
            return stop("starts a transaction for a computed request");
        }
        if req.is_place && !req.code.contains('.') && req.code != self.root {
            self.changed.insert(req.code.clone());
            return Ok(());
        }
        if req.code != "args.req" && req.code != self.root {
            return stop("starts a transaction for a computed request");
        }
        self.changes = true;
        Ok(())
    }

    pub fn same_request(&self, given: &[Term]) -> Result<()> {
        let gets_request =
            |term: &&Term| matches!(term.kind, Kind::Function(work) if work.gets_request);
        if !given.iter().any(|term| gets_request(&term)) {
            return Ok(());
        }
        let mut requests = given.iter().filter(|term| term.kind == Kind::Request);
        let is_same = match (requests.next(), requests.next()) {
            (Some(req), None) => given.iter().filter(gets_request).all(|function| {
                let own = &function.constant;
                own.is_null() || own.as_str() == Some(&*req.code)
            }),
            _ => false,
        };
        match is_same {
            true => Ok(()),
            false => stop("gives a function that uses another request"),
        }
    }

    pub fn request_of(&self, code: &str) -> Option<String> {
        let requests = self.locals.values().filter_map(|local| match local {
            Local::Term(term) if term.kind == Kind::Request => Some(&*term.code),
            _ => None,
        });
        let own = (self.root == "req").then_some("req");
        let is_around = |place: &&str| {
            let rest = code.strip_prefix(place);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let mut places = requests.chain(own).chain(["args.req", "args.args.req"]);
        places.find(is_around).map(str::to_string)
    }

    pub fn present_request(&mut self) -> Result<String> {
        if let Some(own) = &self.request {
            return Ok(own.clone());
        }
        let mut requests: Vec<_> = self
            .locals
            .iter()
            .filter_map(|(symbol, local)| match local {
                Local::Term(term) if term.kind == Kind::Request => Some((*symbol, term.clone())),
                _ => None,
            })
            .collect();
        requests.dedup_by(|own, other| own.1.code == other.1.code);
        match requests.pop() {
            Some((symbol, term)) if requests.is_empty() => match &self.captures {
                Some(captures) if captures.outer.contains(&symbol) => {
                    Ok(self.capture(symbol, term)?.code)
                }
                _ => Ok(term.code),
            },
            _ => stop("calls a given function without a request"),
        }
    }

    pub fn is_renewed_later(&self, term: &Term) -> bool {
        let source = self.project.files[self.file].source;
        let mut parts = source.split(PROPERTY).skip(1);
        term.kind == Kind::MaybeTransaction
            && term.code.ends_with(PLACE)
            && (parts.any(|rest| rest.trim_start().starts_with("= ")) || source.contains("delete "))
    }

    fn is_read_later(&self, req: &Expression<'a>, at: Span) -> bool {
        let Expression::Identifier(name) = req.get_inner_expression() else {
            return true;
        };
        let semantic = &self.project.files[self.file].semantic;
        let mut uses = self
            .symbol(name)
            .into_iter()
            .flat_map(|symbol| semantic.symbol_references(symbol));
        self.is_in_loop || uses.any(|reference| semantic.reference_span(reference).start > at.end)
    }
}
