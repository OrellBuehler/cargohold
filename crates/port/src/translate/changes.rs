use std::{collections::BTreeSet, iter};

use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, ArrayAssignmentTarget, ArrayExpressionElement, AssignmentExpression,
            AssignmentTarget, BindingIdentifier, BindingPattern, CallExpression, Expression,
            ForStatementLeft, ObjectPropertyKind, SimpleAssignmentTarget, Statement,
            StaticMemberExpression,
        },
    },
    semantic::{NodeId, SymbolId},
    span::{GetSpan, Span},
    syntax::operator::{AssignmentOperator, LogicalOperator, UnaryOperator},
};
use serde_json::Value;

use super::{
    CONSTANT, Capture, Kind, Local, OUTER_JOB, Part, Result, Stop, Term, Translator,
    callbacks::{FAILS_IN_CALLBACK, only_expressions},
    calls::ONE_NAME,
    copies::{Copies, KEPT, Search},
    maybe::{self, optional},
    mentions,
    operations::{changeable, owner},
    part,
    parts::is_part,
    reads::{is_around, is_inside},
    shares::{Step, is_loop},
    states::is_state,
    stop,
    stores::{STORED, has_place},
    texts::date_value,
    values::{Property, bare, constant_value},
    waits,
};
use crate::{json, rust::quote};

const CHANGING_METHODS: &[&str] = &[
    "pop", "push", "reverse", "shift", "sort", "splice", "unshift",
];
const NOT_SETS: &[&str] = &[
    "cookies",
    "db",
    "drizzle",
    "headers",
    "kv",
    "payload",
    "searchParams",
];
pub const READS_LATER: &str = "reads a value later that changes until then";
const CHANGES: &str = "changes a variable of the function around it";
const STORING_METHODS: &[&str] = &["add", "set"];
pub fn is_storing(method: &str) -> bool {
    CHANGING_METHODS.contains(&method) || STORING_METHODS.contains(&method)
}

pub fn is_storing_in(code: &str, list: &str) -> bool {
    let mut steps = CHANGING_METHODS.iter();
    steps.any(|step| has_place(code, &format!("{list}.{step}(")))
}

const VISITING_METHODS: &[&str] = &["at", "filter", "find", "findLast", "forEach", "map"];
const MAX_STEPS: usize = 5;
const COPYING_METHODS: &[&str] = &[
    "concat",
    "entries",
    "filter",
    "flat",
    "flatMap",
    "from",
    "fromEntries",
    "keys",
    "map",
    "parse",
    "pop",
    "shift",
    "slice",
    "splice",
    "split",
    "toReversed",
    "toSorted",
    "values",
];

#[derive(Clone, Debug)]
pub enum Target {
    Entry(Entry, Vec<String>),
    Field(Term, Vec<String>),
    Property(Term, Vec<String>),
    Variable(String),
}

#[derive(Clone, Debug)]
pub struct Entry {
    map: String,
    key: String,
}

impl Entry {
    pub fn map(&self) -> &str {
        &self.map
    }
}

impl Target {
    pub fn deeper(self, keys: Vec<String>) -> Self {
        let join = |mut path: Vec<String>| {
            path.extend(keys.iter().cloned());
            path
        };
        match self {
            Self::Entry(entry, path) => Self::Entry(entry, join(path)),
            Self::Field(object, path) => Self::Field(object, join(path)),
            Self::Property(object, path) => Self::Property(object, join(path)),
            Self::Variable(name) if keys.is_empty() => Self::Variable(name),
            Self::Variable(name) => Self::Property(Term::place(name, Kind::Owned), keys),
        }
    }

    pub fn with_keys(mut self, keys: Vec<String>) -> Self {
        if let Self::Entry(_, path) | Self::Field(_, path) | Self::Property(_, path) = &mut self {
            *path = keys;
        }
        self
    }

    pub fn outer(&self) -> Option<(Self, &String)> {
        let mut outer = self.clone();
        let (Self::Entry(_, path) | Self::Field(_, path) | Self::Property(_, path)) = &mut outer
        else {
            return None;
        };
        path.pop();
        let last = self.keys().last()?;
        Some(match outer {
            Self::Property(object, path) if path.is_empty() => (Self::Variable(object.code), last),
            outer => (outer, last),
        })
    }

    pub fn keys(&self) -> &[String] {
        match self {
            Self::Entry(_, path) | Self::Field(_, path) | Self::Property(_, path) => path,
            Self::Variable(_) => &[],
        }
    }

    pub fn call(&self, method: &str, arguments: &str) -> Option<String> {
        let (own, path) = match self {
            Self::Entry(entry, path) => (format!("{}.get_mut({})", entry.map, entry.key), path),
            Self::Property(object, _) if matches!(object.kind, Kind::Fields(_)) => return None,
            Self::Property(object, path) => (changeable(&object.code), path),
            Self::Variable(name) => return Some(format!("{name}.{method}({arguments})")),
            Self::Field(..) => return None,
        };
        let separator = if arguments.is_empty() { "" } else { ", " };
        Some(match path.is_empty() {
            true => format!("{own}.{method}({arguments})"),
            false => format!(
                "{own}.{method}_at(&[{}]{separator}{arguments})",
                path.join(", ")
            ),
        })
    }
}

pub fn is_field_data(term: &Term) -> bool {
    matches!(term.kind, Kind::Object | Kind::Optional)
        && matches!(term.code.as_str(), "args.data" | "args.sibling_data")
}

impl<'a> Translator<'_, 'a> {
    pub fn is_changed(&self, symbol: SymbolId) -> bool {
        !self.changes_of(symbol).is_empty()
    }

    pub fn is_list_changed(&self, symbol: SymbolId) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        semantic.symbol_references(symbol).any(|reference| {
            let parent = nodes.parent_id(reference.node_id());
            matches!(nodes.kind(parent), AstKind::StaticMemberExpression(member)
                if CHANGING_METHODS.contains(&member.property.name.as_str()))
                && matches!(nodes.parent_kind(parent), AstKind::CallExpression(_))
        })
    }

    fn is_changing(&self, member: &StaticMemberExpression<'a>) -> bool {
        let method = member.property.name.as_str();
        if !["add", "clear", "delete"].contains(&method) {
            return CHANGING_METHODS.contains(&method);
        }
        self.can_be_set(&member.object)
    }

    fn can_be_set(&self, object: &Expression<'a>) -> bool {
        match object.get_inner_expression() {
            Expression::Identifier(name) if NOT_SETS.contains(&name.name.as_str()) => false,
            Expression::Identifier(name) => {
                let Some(symbol) = self.symbol(name) else {
                    return false;
                };
                let semantic = &self.project.files[self.file].semantic;
                let first = match semantic.symbol_declaration(symbol).kind() {
                    AstKind::VariableDeclarator(own) if own.id.is_binding_identifier() => {
                        own.init.as_ref()
                    }
                    _ => None,
                };
                let is_other = first.is_some_and(|own| match own.get_inner_expression() {
                    Expression::NewExpression(_) => true,
                    Expression::Identifier(_) | Expression::StaticMemberExpression(_) => {
                        !self.can_be_set(own)
                    }
                    _ => false,
                });
                let is_known = matches!(self.locals.get(&symbol), Some(Local::Term(term))
                    if !matches!(term.kind, Kind::Json | Kind::Owned));
                !is_other && !is_known
            }
            Expression::StaticMemberExpression(inner) => {
                !NOT_SETS.contains(&inner.property.name.as_str())
            }
            _ => true,
        }
    }

    fn changes_of(&self, symbol: SymbolId) -> Vec<u32> {
        self.changes_from(symbol, false, 0)
    }

    fn changes_in(&self, pattern: &BindingPattern<'a>, is_copy: bool, steps: usize) -> Vec<u32> {
        let is_copy = is_copy && pattern.is_binding_identifier();
        let names = pattern.get_binding_identifiers();
        names
            .iter()
            .flat_map(|name| self.changes_from(name.symbol_id(), is_copy, steps + 1))
            .collect()
    }

    fn changes_from(&self, symbol: SymbolId, is_copy: bool, steps: usize) -> Vec<u32> {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut changes = Vec::new();
        if steps > MAX_STEPS {
            return changes;
        }
        for reference in semantic.symbol_references(symbol) {
            let mut node = reference.node_id();
            let mut is_copy = is_copy;
            let is_change = loop {
                let parent = nodes.parent_id(node);
                if parent == node {
                    break false;
                }
                match nodes.kind(parent) {
                    AstKind::StaticMemberExpression(member)
                        if self.is_changing(member)
                            && matches!(nodes.parent_kind(parent), AstKind::CallExpression(_)) =>
                    {
                        break !is_copy;
                    }
                    AstKind::StaticMemberExpression(member)
                        if VISITING_METHODS.contains(&member.property.name.as_str())
                            && let AstKind::CallExpression(call) = nodes.parent_kind(parent) =>
                    {
                        let visitor = Self::first_argument(call);
                        if let Some(visitor) = visitor.and_then(|own| self.function_at(own))
                            && let Some(item) = visitor.patterns().first()
                        {
                            changes.extend(self.changes_in(item, false, steps));
                        }
                        is_copy = matches!(member.property.name.as_str(), "filter" | "map");
                        node = nodes.parent_id(parent);
                        continue;
                    }
                    AstKind::VariableDeclarator(declarator) => {
                        let own = self.changes_in(&declarator.id, is_copy, steps);
                        let init = declarator.init.as_ref();
                        let is_own = !own.is_empty()
                            && init.is_some_and(|own| {
                                self.is_only_copy(own, own.span().end, (0, false))
                            });
                        if !is_own {
                            changes.extend(own);
                        }
                        break false;
                    }
                    AstKind::ForOfStatement(statement) => {
                        if let ForStatementLeft::VariableDeclaration(declaration) = &statement.left
                            && statement.right.span().start == nodes.kind(node).span().start
                        {
                            let declarators = declaration.declarations.iter();
                            changes.extend(
                                declarators.flat_map(|own| self.changes_in(&own.id, false, steps)),
                            );
                        }
                        break false;
                    }
                    AstKind::CallExpression(call) => {
                        let start = nodes.kind(node).span().start;
                        let at = call
                            .arguments
                            .iter()
                            .position(|argument| argument.span().start == start);
                        if let Some(at) = at
                            && let Some(callee) = self.function_at(&call.callee)
                            && let Some(parameter) = callee.patterns().get(at)
                        {
                            changes.extend(self.changes_in(parameter, is_copy, steps));
                        } else if let Some(at) = at
                            && !is_copy
                            && self.is_changed_by(call, at)
                        {
                            break true;
                        }
                        let is_parts = match part(&call.callee) {
                            Some(Part::Static(callee))
                                if ["entries", "values"].contains(&&*callee.property.name) =>
                            {
                                call.arguments.is_empty() || self.is_global(&callee.object)
                            }
                            _ => false,
                        };
                        if !is_parts {
                            break false;
                        }
                        is_copy = true;
                    }
                    AstKind::LogicalExpression(logical)
                        if logical.operator != LogicalOperator::And => {}
                    AstKind::ComputedMemberExpression(member)
                        if member.span.start != nodes.kind(node).span().start =>
                    {
                        break false;
                    }
                    AstKind::StaticMemberExpression(_) | AstKind::ComputedMemberExpression(_)
                        if is_copy
                            && !matches!(
                                nodes.parent_kind(parent),
                                AstKind::AssignmentExpression(_) | AstKind::UpdateExpression(_)
                            ) =>
                    {
                        is_copy = false;
                    }
                    AstKind::StaticMemberExpression(_)
                    | AstKind::ComputedMemberExpression(_)
                    | AstKind::TSAsExpression(_)
                    | AstKind::TSNonNullExpression(_)
                    | AstKind::ParenthesizedExpression(_) => {}
                    AstKind::AssignmentExpression(_) if is_copy => break false,
                    AstKind::AssignmentExpression(assignment) => {
                        break matches!(
                            assignment.left,
                            AssignmentTarget::StaticMemberExpression(_)
                                | AssignmentTarget::ComputedMemberExpression(_)
                        ) && nodes.kind(node).span().start == assignment.span.start;
                    }
                    AstKind::UpdateExpression(_) => break !is_copy,
                    AstKind::UnaryExpression(unary) => {
                        break unary.operator == UnaryOperator::Delete;
                    }
                    _ => break false,
                }
                node = parent;
            };
            if is_change {
                changes.push(nodes.kind(node).span().start);
            }
        }
        changes
    }

    fn is_changed_by(&self, call: &CallExpression<'a>, at: usize) -> bool {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let Some((other, source)) = copies.called(&call.callee) else {
            return false;
        };
        let patterns = source.patterns();
        let name = patterns
            .get(at)
            .and_then(|own| own.get_binding_identifier());
        let Some(name) = name else {
            return false;
        };
        let uses = other.uses(name.symbol_id());
        let nodes = other.semantic().nodes();
        uses.changes.iter().any(|change| {
            let is_method = matches!(nodes.kind(change.at.node), AstKind::CallExpression(call)
                if part(&call.callee).is_some());
            !matches!(change.path.as_slice(), [.., Step::Key(holder), Step::Any]
                if is_method && NOT_SETS.contains(&holder.as_str()))
        })
    }

    pub fn is_changed_for_later(&self, symbol: SymbolId, task: Span) -> bool {
        let is_inside = |at: u32| (task.start..task.end).contains(&at);
        let semantic = &self.project.files[self.file].semantic;
        !is_part(symbol)
            && self.changes_of(symbol).into_iter().any(is_inside)
            && (self.is_in_loop
                || semantic
                    .symbol_references(symbol)
                    .any(|reference| semantic.reference_span(reference).start >= task.end))
    }

    fn is_stored_before(&self, symbol: SymbolId, change: u32) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        semantic.symbol_references(symbol).any(|reference| {
            semantic.reference_span(reference).start < change
                && self.store_of(reference.node_id()).is_some()
                && !self.is_taken_apart(reference.node_id())
        })
    }

    fn is_taken_apart(&self, node: NodeId) -> bool {
        let nodes = self.project.files[self.file].semantic.nodes();
        let (_, outer) = self.project.around(self.file, node);
        matches!(nodes.kind(outer), AstKind::VariableDeclarator(own)
            if matches!(&own.id, BindingPattern::ObjectPattern(own) if own.rest.is_none()))
    }

    pub fn items_shared_with<'e>(&self, value: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
        let list = match (value.get_inner_expression(), part(value)) {
            (Expression::ArrayExpression(array), _) => match array.elements.as_slice() {
                [ArrayExpressionElement::SpreadElement(all)] => &all.argument,
                _ => return None,
            },
            (_, Some(Part::Call(call))) => {
                let Some(Part::Static(callee)) = part(&call.callee) else {
                    return None;
                };
                match (callee.property.name.as_str(), call.arguments.as_slice()) {
                    ("entries" | "from" | "values", [list]) if self.is_global(&callee.object) => {
                        list.as_expression()?
                    }
                    ("entries" | "values", [])
                    | (
                        "concat" | "filter" | "reverse" | "slice" | "sort" | "toReversed"
                        | "toSorted",
                        _,
                    ) => &callee.object,
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(self.items_shared_with(list).unwrap_or(list))
    }

    pub fn is_new(&self, value: &Expression<'a>) -> bool {
        match value.get_inner_expression() {
            Expression::AssignmentExpression(_)
            | Expression::Identifier(_)
            | Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_) => false,
            Expression::ConditionalExpression(conditional) => {
                self.is_new(&conditional.consequent) && self.is_new(&conditional.alternate)
            }
            Expression::LogicalExpression(logical) => {
                self.is_new(&logical.left) && self.is_new(&logical.right)
            }
            Expression::CallExpression(call) if self.package_of(&call.callee).is_some() => {
                !self.snippet(&call.callee).ends_with("get`")
            }
            Expression::CallExpression(_) | Expression::ChainExpression(_) => match part(value) {
                Some(Part::Call(call)) => match part(&call.callee) {
                    Some(Part::Static(callee)) => {
                        let is_given_new = |at: usize| {
                            let given = call.arguments.get(at).and_then(Argument::as_expression);
                            given.is_some_and(|own| self.is_new(own))
                        };
                        match callee.property.name.as_str() {
                            "assign" => self.is_global(&callee.object) && is_given_new(0),
                            "reduce" | "reduceRight" => is_given_new(1),
                            method => COPYING_METHODS.contains(&method),
                        }
                    }
                    _ => {
                        self.snippet(&call.callee) == "`structuredClone`" || self.returns_new(call)
                    }
                },
                _ => false,
            },
            _ => true,
        }
    }

    fn is_all_new(&self, value: &Expression<'a>) -> bool {
        let is_clone = matches!(part(value), Some(Part::Call(call))
            if ["`structuredClone`", "`JSON.parse`"].contains(&self.snippet(&call.callee).as_str()));
        is_clone || json::literal(value).is_some()
    }

    pub fn declare_variable(
        &mut self,
        identifier: &BindingIdentifier<'a>,
        init: Option<&Expression<'a>>,
        lines: &mut Vec<String>,
    ) -> Result<()> {
        let symbol = identifier.symbol_id();
        let scoping = self.project.files[self.file].semantic.scoping();
        let is_reassigned = scoping.symbol_is_mutated(symbol);
        if self.project.uses_sql
            && let Some(init) = init
            && self.declare_sql_parts(identifier, init, lines)?
        {
            return Ok(());
        }
        let mut term = match init {
            Some(init) => match self.compared_date(symbol, init)? {
                Some(date) => date,
                None => self.value(init)?,
            },
            None => Term::undefined(),
        };
        if term.kind == Kind::Address && self.is_address_changed(symbol) {
            term = self.request_url(&term)?;
        }
        if !is_reassigned
            && term.is_place
            && matches!(term.kind, Kind::Document | Kind::Request | Kind::Upload)
        {
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        if !is_reassigned
            && (term.kind == Kind::Documents || (term.kind == Kind::Link && !term.is_place))
        {
            let term = self.declare_as(identifier.name.as_str(), term, lines);
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        let is_own_request = term.kind == Kind::Request && !term.is_place && !is_reassigned;
        let is_error = term.kind == Kind::Error
            && !(is_reassigned && term.known == Value::Bool(true) && self.takes_a_part(symbol));
        if is_error || is_own_request {
            let name = self.name(identifier.name.as_str());
            lines.push(format!("let {name} = {};", term.code));
            let term = Term::place(name, term.kind);
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        if is_reassigned && matches!(term.kind, Kind::Bytes | Kind::Raw) {
            let code = self.bytes(&term)?;
            let name = self.name(identifier.name.as_str());
            lines.push(format!("let {name}: Bytes = {code};"));
            self.locals
                .insert(symbol, Local::Term(Term::place(name, Kind::Raw)));
            return Ok(());
        }
        if is_reassigned && term.kind == Kind::Sql {
            let name = self.name(identifier.name.as_str());
            lines.push(format!("let {name}: Sql = {};", maybe::owned(&term)));
            self.locals
                .insert(symbol, Local::Term(Term::place(name, Kind::Sql)));
            return Ok(());
        }
        if is_reassigned && term.kind == Kind::BigInt {
            lines.push(self.declare_big_int(symbol, identifier.name.as_str(), &term));
            return Ok(());
        }
        if is_reassigned && term.kind == Kind::Date && self.date_variable(symbol, &term).is_none() {
            let name = self.name(identifier.name.as_str());
            lines.push(format!("let {name} = {};", bare(&term.code)));
            let term = Term::place(name, Kind::Date);
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        if is_reassigned
            && (term.kind == Kind::Undefined || term.constant.is_null())
            && matches!(term.kind, Kind::Constant | Kind::Undefined)
            && self.holds_failure(symbol)
        {
            let name = self.name(identifier.name.as_str());
            lines.push(format!("let {name}: Option<Error> = None;"));
            self.variables.insert(name.clone());
            let term = Term::place(name, Kind::Failure);
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        if is_reassigned && let Some(is_optional) = self.holds_response(symbol, &term) {
            let name = self.name(identifier.name.as_str());
            let kind = match is_optional {
                true => Kind::MaybeResponse,
                false => Kind::Response,
            };
            let place = Term::place(&*name, kind);
            let value = self.kept_response(&place, &term)?;
            lines.push(match is_optional {
                true => format!("let {name}: Option<Response> = {value};"),
                false => format!("let {name}: Response = {value};"),
            });
            self.locals.insert(symbol, Local::Term(place));
            return Ok(());
        }
        if is_reassigned && let Some(kind) = self.holds_link(symbol, &term) {
            let name = self.name(identifier.name.as_str());
            let place = Term::place(&*name, kind);
            let value = self.kept_link(&place, &term)?;
            lines.push(match kind {
                Kind::MaybeLink => format!("let {name}: Option<Url> = {value};"),
                _ => format!("let {name} = {value};"),
            });
            self.locals.insert(symbol, Local::Term(place));
            return Ok(());
        }
        if is_reassigned && let Some(kind) = self.date_variable(symbol, &term) {
            let name = self.name(identifier.name.as_str());
            let value = optional(&term).unwrap_or_default();
            lines.push(format!("let {name}: Option<f64> = {value};"));
            let term = Term::place(name, kind);
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        if !is_reassigned
            && matches!(
                term.kind,
                Kind::Hash | Kind::Map | Kind::MaybeMap | Kind::MaybeSet | Kind::Set
            )
        {
            let term = match term.is_place {
                true => term,
                false => self.declare_as(identifier.name.as_str(), term, lines),
            };
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        let changes = self.changes_of(symbol);
        if let Some(init) = init
            && is_reassigned
            && !changes.is_empty()
            && let Some(twins) = self.stores_with(symbol, init)
            && let Some((target, place)) = self.followed_place(identifier, init, lines)?
        {
            self.locals.insert(symbol, Local::Term(place));
            self.aliases.insert(symbol, target);
            self.stored.extend(twins);
            return Ok(());
        }
        if is_reassigned
            && !changes.is_empty()
            && let Some(latest) = self.latest_of(symbol, init)
        {
            let own = (symbol, identifier.name.as_str());
            return self.declare_latest(own, init, latest, lines);
        }
        if let Some(init) = init
            && !changes.is_empty()
            && !self.is_new(init)
        {
            if !is_reassigned
                && let Some((target, place)) = self.followed_place(identifier, init, lines)?
            {
                self.check_kept(symbol)?;
                self.locals.insert(symbol, Local::Term(place));
                self.aliases.insert(symbol, target);
                return Ok(());
            }
            if is_reassigned {
                self.check_replaced(symbol, init)?;
            } else if !self.is_only_copy(init, init.span().end, (0, false))
                && !self.is_stored_back(symbol, init)
            {
                return stop(KEPT);
            }
            term.is_place = false;
        }
        if changes
            .iter()
            .any(|change| self.is_stored_before(symbol, *change))
            && (is_reassigned || !self.moves(symbol, &changes))
        {
            return stop(STORED);
        }
        let name = self.name(identifier.name.as_str());
        let is_document = term.kind == Kind::Document || term.constant.is_object();
        let term = if is_document && !is_reassigned {
            let code = self.document(&term)?;
            lines.push(format!("let {name} = {};", bare(&code)));
            Term::place(name, Kind::Document)
        } else {
            let code = match term.kind {
                Kind::Undefined => "None".into(),
                Kind::Constant => format!("Some({})", constant_value(&term.constant)),
                _ => self.variable_code(&term, true)?,
            };
            lines.push(format!("let {name}: Option<Value> = {};", bare(&code)));
            self.variables.insert(name.clone());
            if is_reassigned {
                self.reassigned.insert(name.clone());
            }
            Term::place(name, Kind::Owned)
        };
        self.locals.insert(symbol, Local::Term(term));
        Ok(())
    }

    pub fn is_address_changed(&self, symbol: SymbolId) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        semantic.symbol_references(symbol).any(|reference| {
            let member = nodes.parent_id(reference.node_id());
            let AstKind::StaticMemberExpression(own) = nodes.kind(member) else {
                return false;
            };
            match nodes.parent_kind(member) {
                AstKind::AssignmentExpression(assignment) => {
                    assignment.left.span() == nodes.kind(member).span()
                }
                AstKind::StaticMemberExpression(outer) => {
                    own.property.name == "searchParams"
                        && matches!(&*outer.property.name, "append" | "delete" | "set")
                }
                _ => false,
            }
        })
    }

    fn holds_failure(&self, symbol: SymbolId) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let mut changes = semantic
            .symbol_references(symbol)
            .filter(|reference| reference.is_write())
            .peekable();
        changes.peek().is_some()
            && changes.all(|reference| {
                let AstKind::AssignmentExpression(assignment) =
                    semantic.nodes().parent_kind(reference.node_id())
                else {
                    return false;
                };
                match assignment.right.get_inner_expression() {
                    Expression::Identifier(name) => self.symbol(name).is_some_and(|error| {
                        matches!(
                            semantic.symbol_declaration(error).kind(),
                            AstKind::CatchParameter(_)
                        )
                    }),
                    Expression::NewExpression(new) => self.makes_error(&new.callee),
                    _ => false,
                }
            })
    }

    fn takes_a_part(&self, symbol: SymbolId) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let mut changes = semantic
            .symbol_references(symbol)
            .filter(|reference| reference.is_write());
        changes.any(|reference| {
            matches!(semantic.nodes().parent_kind(reference.node_id()),
                AstKind::AssignmentExpression(own) if self.is_a_part(&own.right, 0))
        })
    }

    fn is_a_part(&self, value: &Expression<'a>, depth: usize) -> bool {
        if let Some(Part::Static(own)) = part(value) {
            return own.property.name != "reason";
        }
        match value.get_inner_expression() {
            Expression::ConditionalExpression(own) => {
                self.is_a_part(&own.consequent, depth) || self.is_a_part(&own.alternate, depth)
            }
            Expression::LogicalExpression(own) => {
                self.is_a_part(&own.left, depth) || self.is_a_part(&own.right, depth)
            }
            Expression::Identifier(name) if depth < MAX_STEPS => {
                let semantic = &self.project.files[self.file].semantic;
                let Some(symbol) = self.symbol(name) else {
                    return false;
                };
                match semantic.symbol_declaration(symbol).kind() {
                    AstKind::VariableDeclarator(own) => match &own.id {
                        BindingPattern::ObjectPattern(_) => true,
                        _ => (own.init.as_ref()).is_some_and(|own| self.is_a_part(own, depth + 1)),
                    },
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn keep_failure(&mut self, place: Term, error: &Expression<'a>) -> Result<String> {
        let term = self.value(error)?;
        if term.kind != Kind::Error {
            return stop("keeps an unknown error");
        }
        self.changed.insert(place.code.clone());
        let code = format!("{} = Some({});", place.code, term.code);
        if let Expression::Identifier(name) = error.get_inner_expression()
            && let Some(symbol) = self.symbol(name)
        {
            self.locals.insert(symbol, Local::Term(place));
        }
        Ok(code)
    }

    pub fn follow(&mut self, symbol: SymbolId, target: Target) {
        let is_lasting = |key: &String| !self.variables.iter().any(|name| mentions(key, name));
        if target.keys().iter().all(is_lasting)
            && let Some(Local::Term(term)) = self.locals.get_mut(&symbol)
        {
            term.is_place = true;
            self.aliases.insert(symbol, target);
        }
    }

    pub fn follow_parts(
        &mut self,
        pattern: &BindingPattern<'a>,
        value: &Expression<'a>,
        path: &[String],
    ) -> Result<()> {
        match pattern {
            BindingPattern::ObjectPattern(pattern) => {
                for property in &pattern.properties {
                    if let Some(key) = json::key(&property.key) {
                        let path = [path, &[quote(&key)]].concat();
                        self.follow_parts(&property.value, value, &path)?;
                    }
                }
            }
            BindingPattern::BindingIdentifier(name) if self.is_changed(name.symbol_id()) => {
                self.check_kept(name.symbol_id())?;
                if let Ok(target) = self.target_of(value, path.to_vec()) {
                    if matches!(&target, Target::Property(own, _) if self.reassigned.contains(&own.code))
                    {
                        return stop(KEPT);
                    }
                    self.follow(name.symbol_id(), target);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn check_kept(&self, symbol: SymbolId) -> Result<()> {
        let semantic = &self.project.files[self.file].semantic;
        let last = self.changes_of(symbol).into_iter().max();
        let is_kept = semantic.symbol_references(symbol).any(|reference| {
            last.is_some_and(|last| semantic.reference_span(reference).start < last)
                && self.store_of(reference.node_id()).is_some_and(|store| {
                    !matches!(semantic.nodes().kind(store), AstKind::VariableDeclarator(_))
                })
        });
        match is_kept {
            true => stop(STORED),
            false => Ok(()),
        }
    }

    fn followed_place(
        &mut self,
        identifier: &BindingIdentifier<'a>,
        init: &Expression<'a>,
        lines: &mut Vec<String>,
    ) -> Result<Option<(Target, Term)>> {
        if let Some(Part::Call(call)) = part(init)
            && let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "find"
            && let [Some(test)] = call
                .arguments
                .iter()
                .map(Argument::as_expression)
                .collect::<Vec<_>>()[..]
            && let Ok(target) = self.target_of(&callee.object, Vec::new())
        {
            let list = self.value(&callee.object)?;
            let at = self.list(&list, "findIndex", test)?;
            let name = self.name(&format!("{}At", identifier.name));
            lines.push(format!("let {name} = {};", at.code));
            let place = format!("{}.prop({name})", self.place_of(&target));
            let target = target.deeper(vec![format!("&{name}.to_string()")]);
            return Ok(Some((target, Term::place(place, Kind::Json))));
        }
        let target = match self.last_of(init) {
            Some(target) => target,
            None => match self.target_of(init, Vec::new()) {
                Ok(target) => target,
                Err(_) => return Ok(None),
            },
        };
        let text = init
            .span()
            .source_text(self.project.files[self.file].source);
        let symbol = identifier.symbol_id();
        if let Some((list, _)) = text.rsplit_once('[').or_else(|| text.rsplit_once(".at("))
            && !self.keeps_order(symbol, init, list.trim_end_matches('?'))
        {
            return Ok(None);
        }
        let changing = target.keys().iter().rposition(|key| {
            let mut variables = self.variables.iter();
            variables.any(|name| mentions(key, name))
        });
        let target = match changing {
            Some(at) => match self.with_steady_key(target, (at, &identifier.name), lines) {
                Some(target) => target,
                None => return Ok(None),
            },
            None => target,
        };
        if let Target::Entry(entry, _) = &target {
            if self
                .reassigned
                .iter()
                .any(|name| mentions(&entry.key, name))
            {
                return Ok(None);
            }
            if is_state(&entry.map) && self.waits_until_last(identifier.symbol_id(), init) {
                return stop(format!(
                    "waits while it changes `{}`, which is kept in memory",
                    identifier.name
                ));
            }
        }
        let place = match changing {
            Some(_) => Term::place(self.place_of(&target), Kind::Json),
            None => Term {
                is_place: true,
                ..self.value(init)?
            },
        };
        Ok(Some((target, place)))
    }

    fn stores_with(&self, symbol: SymbolId, init: &Expression<'a>) -> Option<Vec<u32>> {
        let file = &self.project.files[self.file];
        let nodes = file.semantic.nodes();
        let text = |span: Span| span.source_text(file.source).replace("?.", ".");
        let place = text(init.get_inner_expression().span());
        let is_own = |value: &Expression<'a>| {
            matches!(value.get_inner_expression(), Expression::Identifier(name)
                if self.symbol(name) == Some(symbol))
        };
        let mut stores = Vec::new();
        let mut twins = Vec::new();
        let mut last = init.span().end;
        for reference in file.semantic.symbol_references(symbol) {
            let node = reference.node_id();
            last = last.max(nodes.kind(node).span().end);
            if !reference.is_write() {
                continue;
            }
            let AstKind::AssignmentExpression(assignment) = nodes.parent_kind(node) else {
                return None;
            };
            let mut value = &assignment.right;
            if let Expression::AssignmentExpression(inner) = value.get_inner_expression() {
                if text(inner.left.span()) != place {
                    return None;
                }
                stores.push(inner.span);
                value = &inner.right;
            } else {
                let outer = nodes.parent_id(nodes.parent_id(node));
                match nodes.kind(outer) {
                    AstKind::AssignmentExpression(outer) if text(outer.left.span()) == place => {
                        stores.push(outer.span);
                    }
                    AstKind::ExpressionStatement(statement) => {
                        let steps = match nodes.parent_kind(outer) {
                            AstKind::BlockStatement(block) => &block.body,
                            AstKind::FunctionBody(body) => &body.statements,
                            _ => return None,
                        };
                        let at = steps.iter().position(|own| own.span() == statement.span)?;
                        let Some(Statement::ExpressionStatement(next)) = steps.get(at + 1) else {
                            return None;
                        };
                        let is_store = match next.expression.get_inner_expression() {
                            Expression::AssignmentExpression(store) => {
                                text(store.left.span()) == place && is_own(&store.right)
                            }
                            Expression::CallExpression(store) => stored_place(store, file.source)
                                .is_some_and(|(own, value)| own == place && is_own(value)),
                            _ => false,
                        };
                        if !is_store {
                            return None;
                        }
                        stores.push(next.span);
                        twins.push(next.span.start);
                    }
                    _ => return None,
                }
            }
            if assignment.operator != AssignmentOperator::Assign || !self.is_new(value) {
                return None;
            }
        }
        let mut rest = String::new();
        let mut at = init.span().end;
        stores.sort_by_key(|span| span.start);
        for store in &stores {
            rest.push_str(&text(Span::new(at, store.start.max(at))));
            at = store.end.max(at);
        }
        rest.push_str(&text(Span::new(at, last.max(at))));
        let owner = match place.split_once(".get(") {
            Some((map, _)) => vec![
                format!("{map}.set("),
                format!("{map}.delete("),
                format!("{map}.clear("),
            ],
            None => vec![format!("{place} = "), "delete ".into()],
        };
        let is_kept = !owner.iter().any(|write| rest.contains(write));
        (is_kept && !stores.is_empty()).then_some(twins)
    }

    pub fn is_only_copy(
        &self,
        init: &Expression<'a>,
        end: u32,
        (steps, mut is_inner): (usize, bool),
    ) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut place = init.get_inner_expression();
        if let Expression::LogicalExpression(logical) = place
            && logical.operator != LogicalOperator::And
            && self.is_new(&logical.right)
        {
            place = logical.left.get_inner_expression();
        }
        let mut first = None;
        loop {
            place = match part(place) {
                Some(Part::Static(member)) => {
                    first = Some(member.property.name.as_str());
                    &member.object
                }
                Some(Part::Computed(member)) => {
                    first = None;
                    &member.object
                }
                _ => break,
            };
            is_inner = true;
        }
        let is_answer = |value: &Expression<'a>| {
            matches!(value.get_inner_expression(), Expression::AwaitExpression(awaited)
                if matches!(part(&awaited.argument), Some(Part::Call(_))))
        };
        let Expression::Identifier(name) = place.get_inner_expression() else {
            return is_answer(place)
                || match is_inner {
                    true => self.is_all_new(place),
                    false => steps > 0 && self.is_new(place),
                };
        };
        let Some(owner) = self.symbol(name).filter(|_| steps < MAX_STEPS) else {
            return false;
        };
        let is_read_later = semantic.symbol_references(owner).any(|reference| {
            let node = reference.node_id();
            let is_other = matches!(nodes.parent_kind(node), AstKind::StaticMemberExpression(member)
                if first.is_some_and(|first| member.property.name != first));
            nodes.kind(node).span().start >= end && !is_other
        });
        let declaration = nodes.ancestor_kinds(semantic.scoping().symbol_declaration(owner));
        let mut declaration = declaration.take_while(|kind| {
            matches!(
                kind,
                AstKind::VariableDeclaration(_) | AstKind::ForOfStatement(_)
            )
        });
        let AstKind::VariableDeclarator(declarator) = semantic.symbol_declaration(owner).kind()
        else {
            return false;
        };
        let looped = declaration.find_map(|kind| match kind {
            AstKind::ForOfStatement(statement) => Some(&statement.right),
            _ => None,
        });
        let is_in_loop = |own: Span| {
            let ancestors = nodes.ancestor_kinds(name.node_id());
            ancestors.into_iter().any(|kind| match kind {
                AstKind::ForOfStatement(statement) => {
                    let is_list = statement.right.span().contains_inclusive(name.span);
                    !is_list && !kind.span().contains_inclusive(own)
                }
                AstKind::ForInStatement(_)
                | AstKind::ForStatement(_)
                | AstKind::WhileStatement(_)
                | AstKind::DoWhileStatement(_)
                | AstKind::ArrowFunctionExpression(_)
                | AstKind::Function(_) => !kind.span().contains_inclusive(own),
                _ => false,
            })
        };
        !is_read_later
            && !semantic.scoping().symbol_is_mutated(owner)
            && !is_in_loop(declarator.span)
            && looped.or(declarator.init.as_ref()).is_some_and(|value| {
                match declarator.id.is_binding_identifier() {
                    true => self.is_only_copy(value, end, (steps + 1, is_inner)),
                    false => looped.is_none() && (is_answer(value) || self.is_all_new(value)),
                }
            })
    }

    fn is_stored_back(&self, symbol: SymbolId, init: &Expression<'a>) -> bool {
        let Expression::LogicalExpression(logical) = init.get_inner_expression() else {
            return false;
        };
        if logical.operator == LogicalOperator::And || !self.is_new(&logical.right) {
            return false;
        }
        let file = &self.project.files[self.file];
        let nodes = file.semantic.nodes();
        let text = |span: Span| span.source_text(file.source).replace("?.", ".");
        let place = text(logical.left.span());
        let block = nodes.ancestor_ids(file.semantic.scoping().symbol_declaration(symbol));
        let block: Vec<_> = block.take(2).collect();
        file.semantic.symbol_references(symbol).any(|reference| {
            let node = reference.node_id();
            let at = nodes.kind(node).span();
            let mut end = at.start;
            let is_store = match nodes.parent_kind(node) {
                AstKind::AssignmentExpression(store) => {
                    end = store.span.start;
                    store.operator == AssignmentOperator::Assign && text(store.left.span()) == place
                }
                AstKind::CallExpression(store) => {
                    end = store.span.start;
                    stored_place(store, file.source)
                        .is_some_and(|(own, value)| own == place && value.span() == at)
                }
                AstKind::ObjectProperty(property) => {
                    let object = nodes.kind(nodes.parent_id(nodes.parent_id(node)));
                    let key = json::key(&property.key);
                    match (object, place.rsplit_once('.')) {
                        (AstKind::ObjectExpression(object), Some((owner, name))) => {
                            key.as_deref() == Some(name)
                                && matches!(object.properties.first(),
                                    Some(ObjectPropertyKind::SpreadProperty(spread))
                                        if text(spread.argument.span()) == owner)
                        }
                        _ => false,
                    }
                }
                _ => false,
            };
            let own: Vec<_> = nodes.ancestor_ids(node).collect();
            let place_in_block = own.iter().position(|id| Some(id) == block.last());
            let is_certain = place_in_block.is_some_and(|depth| {
                own[..depth].iter().all(|id| {
                    matches!(
                        nodes.kind(*id),
                        AstKind::AssignmentExpression(_)
                            | AstKind::CallExpression(_)
                            | AstKind::ExpressionStatement(_)
                            | AstKind::ObjectExpression(_)
                            | AstKind::ObjectProperty(_)
                            | AstKind::ReturnStatement(_)
                            | AstKind::VariableDeclaration(_)
                            | AstKind::VariableDeclarator(_)
                    )
                })
            });
            let between = text(Span::new(init.span().end, end.max(init.span().end)));
            let map = place.split_once(".get(").map(|(map, _)| format!("{map}."));
            let leaves = ["return", "throw", "break", "continue", &place]
                .into_iter()
                .chain(map.as_deref())
                .any(|word| between.contains(word));
            is_store && is_certain && !leaves
        })
    }

    fn waits_until_last(&self, symbol: SymbolId, init: &Expression<'a>) -> bool {
        let file = &self.project.files[self.file];
        let references = file.semantic.symbol_references(symbol);
        let last = references.map(|own| file.semantic.reference_span(own).end);
        let end = last.max().unwrap_or_default().max(init.span().end);
        let steps = Span::new(init.span().end, end);
        steps.source_text(file.source).contains("await ")
    }

    pub fn capture(&mut self, symbol: SymbolId, term: Term) -> Result<Term> {
        if matches!(term.kind, Kind::Constant | Kind::Undefined | Kind::Data) {
            return Ok(term);
        }
        if term.code.starts_with(OUTER_JOB) {
            return Ok(self.at_present(term));
        }
        if is_state(&term.code) {
            return match term.code.contains(".get(") {
                true => stop("uses a value of the function around it"),
                false => Ok(term),
            };
        }
        let is_renewed = self.captures.as_ref().is_some_and(|own| own.is_renewed);
        let request = match is_renewed {
            true => self.request_of(&term.code),
            false => None,
        };
        let end = term
            .code
            .match_indices(|letter: char| !letter.is_alphanumeric() && !matches!(letter, '_' | '.'))
            .map(|(at, _)| at)
            .next()
            .unwrap_or(term.code.len());
        let root = match term.code.as_bytes().get(end) {
            Some(b'(') => term.code[..end].rsplit_once('.').map(|(root, _)| root),
            Some(_) => None,
            None => Some(&term.code[..]),
        };
        let root = request.as_deref().or(root);
        let is_value = |own: &Local| matches!(own, Local::Term(own) if own.code == "args" && matches!(own.kind, Kind::Document | Kind::Json));
        let is_own = |root: &str| match root {
            "" => false,
            "args" => self.locals.values().any(is_value),
            _ => true,
        };
        let Some(root) = root.filter(|root| is_own(root)) else {
            return stop("uses a value of the function around it");
        };
        let can_change = self.captures.as_ref().is_some_and(|own| own.can_change);
        let given = self.captures.as_ref().and_then(|own| own.given);
        let later = self.captures.as_ref().and_then(|own| own.later);
        let is_variable = self.variables.contains(root)
            && !self.only_reads(symbol, given)
            && !later.is_some_and(|span| {
                self.is_settled(symbol, span) || self.is_private(symbol, span, self.again)
            });
        if is_variable && !can_change {
            if later.is_some() {
                return stop(READS_LATER);
            }
            return match given {
                Some(_) if root.len() == term.code.len() => {
                    Err(Stop::Shares((self.file, symbol), CHANGES))
                }
                _ => stop(CHANGES),
            };
        }
        let kind = match request {
            Some(_) => Some(Kind::Request),
            None if root.len() == term.code.len() => Some(term.kind),
            None => {
                let is_lent = |own: &Local| matches!(own, Local::Term(own) if own.kind == Kind::Json && own.code == root);
                self.locals.values().any(is_lent).then_some(Kind::Json)
            }
        };
        let is_copied = matches!(
            term.kind,
            Kind::BigInt | Kind::Bool | Kind::Date | Kind::Integer | Kind::Json | Kind::Number
        ) && root.len() == term.code.len();
        let name = root.rsplit('.').next().unwrap_or(root).to_string();
        let name = match self.given.contains_key(root) {
            true => name,
            false => self.name_of_capture(root, name),
        };
        let code = format!("{name}{}", &term.code[root.len()..]);
        if is_variable {
            self.variables.insert(name.clone());
        }
        let taken = &mut self.captures.get_or_insert_default().taken;
        match taken.get_mut(&name) {
            Some(capture) if capture.code != root => {
                return stop(ONE_NAME);
            }
            Some(capture) => capture.kind = capture.kind.or(kind),
            None if self.names.contains(&name) => {
                return stop(ONE_NAME);
            }
            None => {
                let code = root.to_string();
                self.names.insert(name.clone());
                taken.insert(
                    name,
                    Capture {
                        code,
                        is_copied,
                        kind,
                        symbol,
                    },
                );
            }
        }
        Ok(Term { code, ..term })
    }

    fn name_of_capture(&self, root: &str, name: String) -> String {
        let taken = self.captures.as_ref().map(|own| &own.taken);
        let is_free = |own: &String| match taken.and_then(|taken| taken.get(own)) {
            Some(capture) => capture.code == root,
            None => !self.names.contains(own),
        };
        let base = match name.rsplit_once('_') {
            Some((base, end)) if end.parse::<u32>().is_ok() => base,
            _ => &name,
        };
        let others = (2..).map(|number| format!("{base}_{number}"));
        iter::once(name.clone())
            .chain(others)
            .find(is_free)
            .unwrap_or(name)
    }

    pub fn target(&mut self, expression: &Expression<'a>, path: Vec<String>) -> Result<Target> {
        self.is_unshared(expression, &path)?;
        self.target_of(expression, path)
    }

    pub fn target_of(&mut self, expression: &Expression<'a>, path: Vec<String>) -> Result<Target> {
        if let Some(target) = self.begun(expression)? {
            return Ok(target.deeper(path));
        }
        let term = self.value(expression);
        if let Expression::Identifier(name) = expression.get_inner_expression()
            && let Some(target) = self
                .symbol(name)
                .and_then(|symbol| self.aliases.get(&symbol))
        {
            let target = target.clone();
            term?;
            return Ok(target.deeper(path));
        }
        if let Ok(term) = &term
            && term.is_place
        {
            if term.code == OUTER_JOB {
                return Err(Stop::OwnsJob);
            }
            if is_field_data(term) && !path.is_empty() {
                return Ok(Target::Field(term.clone(), path));
            }
            if let Some(target) = self.operation_target(term, &path)? {
                return Ok(target);
            }
            let is_item = term.kind == Kind::Item
                && (term.code.starts_with("args.event") || term.code == "args.response.content");
            if term.kind == Kind::Document
                || is_item
                || (matches!(term.kind, Kind::Item | Kind::Owned)
                    && self.variables.contains(&term.code))
                || (term.kind == Kind::Context && !path.is_empty())
            {
                return Ok(match path.is_empty() {
                    true => Target::Variable(term.code.clone()),
                    false => Target::Property(term.clone(), path),
                });
            }
        }
        let (object, key) = match part(expression) {
            Some(Part::Call(call)) => {
                return match self.entry(call)? {
                    Some(entry) => Ok(Target::Entry(entry, path)),
                    None => match self.last_of(expression) {
                        Some(last) => Ok(last.deeper(path)),
                        None => stop(format!("sets a property of {}", self.snippet(expression))),
                    },
                };
            }
            Some(Part::Static(member)) => (&member.object, quote(member.property.name.as_str())),
            Some(Part::Computed(member)) => (&member.object, self.key(&member.expression)?),
            _ => {
                term?;
                return stop(format!("sets a property of {}", self.snippet(expression)));
            }
        };
        let mut path = path;
        path.insert(0, key);
        self.target_of(object, path)
    }

    pub fn key(&mut self, expression: &Expression<'a>) -> Result<String> {
        let key = self.value(expression)?;
        Ok(match &key.constant {
            Value::String(key) => quote(key),
            Value::Number(index) => quote(&index.to_string()),
            _ => self.name_text(&key)?,
        })
    }

    fn entry(&mut self, call: &CallExpression<'a>) -> Result<Option<Entry>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        if callee.property.name != "get" {
            return Ok(None);
        }
        self.entry_of(callee, call)
    }

    pub fn entry_of(
        &mut self,
        callee: &StaticMemberExpression<'a>,
        call: &CallExpression<'a>,
    ) -> Result<Option<Entry>> {
        let Some(key) = Self::first_argument(call) else {
            return Ok(None);
        };
        let map = self.value(&callee.object)?;
        if map.kind != Kind::Map || !map.is_place {
            return Ok(None);
        }
        if map.code.starts_with(CONSTANT) {
            return stop("changes a value of a constant");
        }
        let key = self.value(key)?;
        let key = self.by_reference(&key)?;
        self.change_collection(&map.code);
        Ok(Some(Entry { map: map.code, key }))
    }

    pub fn place_of(&self, target: &Target) -> String {
        let (root, path) = match target {
            Target::Entry(entry, path) => (format!("{}.get({})", entry.map, entry.key), path),
            Target::Field(object, path) | Target::Property(object, path) => {
                (object.code.clone(), path)
            }
            Target::Variable(name) => return name.clone(),
        };
        if let (Target::Property(object, _), [first, rest @ ..]) = (target, path.as_slice())
            && let Some(method) = match object.kind {
                Kind::Context => Some("get"),
                Kind::Fields(_) => Some("arg"),
                _ => None,
            }
        {
            return rest
                .iter()
                .fold(format!("{root}.{method}({first})"), |code, key| {
                    format!("{code}.prop({key})")
                });
        }
        path.iter()
            .fold(root, |code, key| format!("{code}.prop({key})"))
    }

    pub fn apart(&mut self, value: &Term, place: &str) -> Result<(String, String)> {
        if !mentions(&value.code, place) && !(is_state(place) && waits(&value.code)) {
            return Ok((String::new(), self.by_reference(value)?));
        }
        let code = match value.kind {
            Kind::Json | Kind::Document => self.json_option(value, false)?,
            _ => self.by_reference(value)?,
        };
        let name = self.name("value");
        self.names.remove(&name);
        Ok((format!("let {name} = {};\n", bare(&code)), name))
    }

    pub fn changed_target(&mut self, target: &Target) -> Result<()> {
        let place = self.place_of(target);
        self.forget_copies(&format!("{place}."));
        self.forget_computed(&place);
        match target {
            Target::Entry(entry, _) => {
                self.change_collection(&entry.map);
            }
            Target::Property(object, _) if object.kind != Kind::Context => {
                self.change(&object.code)?;
            }
            Target::Variable(name) => self.change(name)?,
            Target::Field(..) => return stop("changes a list of the document in its place"),
            Target::Property(..) => {}
        }
        Ok(())
    }

    pub fn append(
        &mut self,
        target: &Target,
        item: &Expression<'a>,
        is_spread: bool,
    ) -> Result<String> {
        let own = item;
        let item = self.value(item)?;
        let item = if is_spread { self.listed(&item) } else { item };
        if let Target::Variable(place) = target
            && place.ends_with(".response.content")
        {
            self.change(place)?;
            return Ok(match (is_spread, item.kind) {
                (true, _) => format!("{place}.extend({});", self.listed_as(own)?),
                (_, Kind::Constant) => {
                    format!("{place}.push({});", constant_value(&item.constant))
                }
                _ => format!("{place}.push({});", self.json(&item, true)?),
            });
        }
        let (first, item) = match target {
            Target::Entry(entry, _) => self.apart(&item, &entry.map)?,
            _ => (String::new(), self.by_reference(&item)?),
        };
        self.changed_target(target)?;
        let method = if is_spread { "append_all" } else { "append" };
        match target.call(method, &item) {
            Some(code) => Ok(format!("{first}{code};")),
            None => stop("adds to a list that cannot change in its place"),
        }
    }

    pub fn taken(
        &mut self,
        list: &Expression<'a>,
        term: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let own = match term.kind {
            Kind::Documents => Term::new(self.reference(term)?, Kind::Item),
            Kind::Item | Kind::Json | Kind::Owned => term.clone(),
            _ => return Ok(None),
        };
        match (method, arguments) {
            ("pop" | "shift", []) => {}
            ("splice", [_, ..]) => {}
            ("reverse", []) | ("sort", [] | [_]) => {
                if own.is_place && !self.is_last_use(list, method == "sort") {
                    let order = arguments.first().copied();
                    return self.rearranged(list, method, order).map(Some);
                }
                let list = self.reference(&own)?;
                let order = arguments.first().copied();
                let code = self.arranged(&list, method, order)?;
                return Ok(Some(Term::new(code, Kind::Owned)));
            }
            _ => return Ok(None),
        }
        if !own.is_place {
            let place = match method {
                "pop" => -1,
                "shift" => 0,
                _ => return Ok(None),
            };
            let list = self.reference(&own)?;
            return Ok(Some(Term::new(format!("{list}.at({place})"), Kind::Owned)));
        }
        let mut given = Vec::new();
        for argument in arguments {
            let term = self.value(argument)?;
            given.push(match given.len() {
                0 | 1 => self.by_reference(&term)?,
                _ => self.json(&term, false)?,
            });
        }
        let target = self.target(list, Vec::new())?;
        self.changed_target(&target)?;
        self.forget_inside(&target);
        let code = match (method, given.as_slice()) {
            ("pop", _) => target.call("take_last", ""),
            ("shift", _) => target.call("take_first", ""),
            (_, [start]) => target.call("splice", &format!("{start}, None::<Value>, Value::Null")),
            (_, [start, count]) => target.call("splice", &format!("{start}, {count}, Value::Null")),
            (_, [start, count, new @ ..]) => target.call(
                "splice",
                &format!("{start}, {count}, json!([{}])", new.join(", ")),
            ),
            _ => None,
        };
        match code {
            Some(code) => Ok(Some(Term::new(code, Kind::Owned))),
            None => stop("changes a list that cannot change in its place"),
        }
    }

    fn is_last_use(&self, list: &Expression<'a>, can_repeat: bool) -> bool {
        let file = &self.project.files[self.file];
        let text = list.span().source_text(file.source);
        let mut root = list.get_inner_expression();
        while let Some(member) = root.as_member_expression() {
            root = member.object().get_inner_expression();
        }
        let Expression::Identifier(name) = root else {
            return false;
        };
        let Some(symbol) = self.symbol(name) else {
            return false;
        };
        let is_own = matches!(self.locals.get(&symbol), Some(Local::Term(term))
            if !term.code.starts_with(&format!("{}.", self.root))
                && term.code != self.root
                && !self.aliases.contains_key(&symbol));
        let end = list.span().end;
        let is_used = file.semantic.symbol_references(symbol).any(|reference| {
            let rest = &file.source[file.semantic.reference_span(reference).start as usize..];
            let after = rest[name.name.len()..].trim_start();
            let is_other = after.starts_with('.') || after.starts_with("?.");
            file.semantic.reference_span(reference).start >= end
                && (rest.starts_with(text) || !is_other)
        });
        is_own && !is_used && (can_repeat || !self.is_in_loop)
    }

    fn arranged(
        &mut self,
        list: &str,
        method: &str,
        order: Option<&Expression<'a>>,
    ) -> Result<String> {
        Ok(match (method, order) {
            ("reverse", _) => format!("{list}.reversed()"),
            (_, None) => format!("{list}.sorted_as_texts()"),
            (_, Some(order)) => self.sorted(list, order)?,
        })
    }

    fn rearranged(
        &mut self,
        list: &Expression<'a>,
        method: &str,
        order: Option<&Expression<'a>>,
    ) -> Result<Term> {
        let target = self.target(list, Vec::new())?;
        if let Target::Field(..) = target {
            return stop("sorts a list of the document in its place and uses it");
        }
        self.changed_target(&target)?;
        self.forget_inside(&target);
        let name = self.name("list");
        let code = self.arranged(&name, method, order)?;
        self.names.remove(&name);
        if code.ends_with('?') {
            return stop(FAILS_IN_CALLBACK);
        }
        match target.call("rearrange", &format!("|{name}| {code}")) {
            Some(code) => Ok(Term::new(code, Kind::Owned)),
            None => stop("changes a list that cannot change in its place"),
        }
    }

    pub fn forget_inside(&mut self, target: &Target) {
        let place = format!("{}.prop(", self.place_of(target));
        self.forget(&place, "an item of a list");
    }

    pub fn unset(&mut self, target: Target) -> Result<String> {
        let place = self.place_of(&target);
        let path = target.keys().to_vec();
        if let Target::Field(object, path) = &target {
            return self.fill(object, path, None);
        }
        if let (Target::Property(object, path), [key]) = (&target, path.as_slice()) {
            let method = match object.kind {
                Kind::Context => Some("remove"),
                Kind::Document => Some("shift_remove"),
                _ => None,
            };
            if let Some(method) = method {
                if object.kind == Kind::Document {
                    self.change(&object.code)?;
                }
                self.forget(&place, &path[0]);
                return Ok(format!("{}.{method}({key});", object.code));
            }
        }
        if matches!(&target, Target::Property(object, _) if matches!(object.kind, Kind::Fields(_)))
        {
            return self.set(target, Term::new("None::<Value>", Kind::Owned));
        }
        self.changed_target(&target)?;
        self.forget(&place, path.last().map_or("a value", String::as_str));
        match target.call("assign", "None::<Value>") {
            Some(code) => Ok(format!("{code};")),
            None => stop("removes a value in an unusual way"),
        }
    }

    pub fn is_global_member(&self, callee: &Expression<'a>) -> bool {
        matches!(part(callee), Some(Part::Static(member)) if self.is_global(&member.object))
    }

    pub fn assign_all(&mut self, call: &CallExpression<'a>) -> Result<String> {
        let mut arguments = call.arguments.iter();
        let Some(object) = arguments.next().and_then(Argument::as_expression) else {
            return stop("changes several properties in an unusual way");
        };
        let mut lines = Vec::new();
        for values in arguments {
            let Some(Expression::ObjectExpression(values)) =
                values.as_expression().map(Expression::get_inner_expression)
            else {
                return stop("changes several properties in an unusual way");
            };
            for property in self.properties(values)? {
                let Property::Value(key, value) = property else {
                    return stop("changes several properties in an unusual way");
                };
                let target = self.target(object, vec![quote(&key)])?;
                let value = self.value(value)?;
                lines.push(self.set(target, value)?);
            }
        }
        Ok(lines.join("\n"))
    }

    pub fn rearrangement(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let (Some(Part::Static(callee)), Some(arguments)) =
            (part(&call.callee), only_expressions(&call.arguments))
        else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        let list = self.value(&callee.object)?;
        if list.kind == Kind::Documents
            && let ("sort", [order]) = (method, arguments.as_slice())
            && list.is_place
        {
            let code = self.sorted_documents(&list.code, order)?;
            let root = list.code.split('.').next().unwrap_or_default();
            self.change(root)?;
            return Ok(Some(code));
        }
        let order = arguments.first().copied();
        let code = match (method, arguments.as_slice()) {
            ("reverse", []) | ("sort", [] | [_]) => {
                let target = self.target(&callee.object, Vec::new())?;
                if let Target::Field(..) = target {
                    let own = self.reference(&list)?;
                    let code = self.arranged(&own, method, order)?;
                    return self.set(target, Term::new(code, Kind::Owned)).map(Some);
                }
                match self.rearranged(&callee.object, method, order) {
                    Err(Stop::Reason(reason)) if reason.is(FAILS_IN_CALLBACK) => {
                        let own = self.reference(&list)?;
                        let code = self.arranged(&own, method, order)?;
                        return self.set(target, Term::new(code, Kind::Owned)).map(Some);
                    }
                    list => list?.code,
                }
            }
            ("unshift", [item]) => {
                let item = self.value(item)?;
                let item = self.json(&item, false)?;
                let target = self.target(&callee.object, Vec::new())?;
                if let Target::Field(..) = target {
                    let own = self.reference(&list)?;
                    let code = format!("json!([{item}]).concat(&{own})");
                    return self.set(target, Term::new(code, Kind::Owned)).map(Some);
                }
                self.changed_target(&target)?;
                self.forget_inside(&target);
                match target.call("splice", &format!("0, 0, json!([{item}])")) {
                    Some(code) => code,
                    None => return stop("changes a list that cannot change in its place"),
                }
            }
            ("pop" | "shift", []) | ("splice", [_, ..]) => {
                match self.taken(&callee.object, &list, method, &arguments)? {
                    Some(term) => term.code,
                    None => return Ok(None),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(format!("{code};")))
    }

    fn alias_of(&self, place: &AssignmentTarget<'a>) -> Option<SymbolId> {
        let AssignmentTarget::AssignmentTargetIdentifier(name) = place else {
            return None;
        };
        let symbol = self.symbol(name)?;
        self.aliases.contains_key(&symbol).then_some(symbol)
    }

    pub fn begin(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        match (expression.get_inner_expression(), part(expression)) {
            (Expression::AssignmentExpression(start), _) if start.operator.is_logical() => {
                let line = self.assignment(start)?;
                self.begun.insert(start.span);
                Ok(Some(line))
            }
            (_, Some(Part::Static(member))) => self.begin(&member.object),
            (_, Some(Part::Computed(member))) => self.begin(&member.object),
            (_, Some(Part::Call(call))) => match part(&call.callee) {
                Some(Part::Static(callee)) => self.begin(&callee.object),
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    fn begin_target(&mut self, target: &AssignmentTarget<'a>) -> Result<String> {
        let object = match target {
            AssignmentTarget::StaticMemberExpression(member) => &member.object,
            AssignmentTarget::ComputedMemberExpression(member) => &member.object,
            _ => return Ok(String::new()),
        };
        let line = self.begin(object)?;
        Ok(line.map(|line| format!("{line}\n")).unwrap_or_default())
    }

    pub fn begun(&mut self, expression: &Expression<'a>) -> Result<Option<Target>> {
        match expression.get_inner_expression() {
            Expression::AssignmentExpression(start) if self.begun.contains(&start.span) => {
                self.assigned_place(&start.left).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn assignment(&mut self, assignment: &AssignmentExpression<'a>) -> Result<String> {
        let first = self.begin_target(&assignment.left)?;
        Ok(format!("{first}{}", self.assignment_of(assignment)?))
    }

    fn assignment_of(&mut self, assignment: &AssignmentExpression<'a>) -> Result<String> {
        let inner = match assignment.right.get_inner_expression() {
            Expression::AssignmentExpression(inner) => self.alias_of(&inner.left),
            _ => None,
        };
        let Some(symbol) = self.alias_of(&assignment.left).or(inner) else {
            return self.assigned(assignment, &assignment.right);
        };
        let place = self.locals.get(&symbol).cloned();
        let code = match assignment.right.get_inner_expression() {
            Expression::AssignmentExpression(own) if inner.is_some() => {
                self.assigned(assignment, &own.right)
            }
            Expression::AssignmentExpression(own) => self.assigned(own, &own.right),
            value => {
                let target = self.aliases[&symbol].clone();
                if self.is_latest(&target) {
                    return self.set_latest(&target, value);
                }
                self.value(value).and_then(|value| self.set(target, value))
            }
        };
        self.locals.extend(place.map(|place| (symbol, place)));
        code
    }

    fn assigned(
        &mut self,
        assignment: &AssignmentExpression<'a>,
        right: &Expression<'a>,
    ) -> Result<String> {
        if let AssignmentTarget::StaticMemberExpression(member) = &assignment.left
            && member.property.name == "responseHeaders"
            && let Ok(req) = self.value(&member.object)
            && req.kind == Kind::Request
        {
            return self.response_headers(&req, &assignment.right);
        }
        if let Some(code) = self.set_transaction(assignment, right)? {
            return Ok(code);
        }
        if let Some(code) = self.set_user(assignment, right)? {
            return Ok(code);
        }
        if let Some(code) = self.operation_change(assignment, right)? {
            return Ok(code);
        }
        if let AssignmentTarget::StaticMemberExpression(member) = &assignment.left
            && let key @ ("hash" | "pathname" | "search") = member.property.name.as_str()
            && assignment.operator == AssignmentOperator::Assign
            && let Ok(link) = self.value(&member.object)
            && link.kind == Kind::Link
        {
            self.changed.insert(link.code.clone());
            let value = self.value(&assignment.right)?;
            let value = self.by_reference(&value)?;
            return Ok(format!("{}.set_{key}({value});", link.code));
        }
        if let AssignmentTarget::StaticMemberExpression(member) = &assignment.left
            && assignment.operator == AssignmentOperator::Assign
            && let Expression::Identifier(_) = member.object.get_inner_expression()
            && let Ok(error) = self.value(&member.object)
            && matches!(error.kind, Kind::Error | Kind::Failure)
        {
            return self.set_error_part(&error, &member.property.name, right);
        }
        if let AssignmentTarget::ArrayAssignmentTarget(targets) = &assignment.left {
            return self.swapped(targets, &assignment.right);
        }
        let target = match &assignment.left {
            AssignmentTarget::AssignmentTargetIdentifier(name) => {
                let own = self.identifier(name)?;
                if own.kind == Kind::Raw {
                    if assignment.operator != AssignmentOperator::Assign {
                        return stop("keeps another value in place of bytes");
                    }
                    let value = self.value(right)?;
                    let code = self.bytes(&value)?;
                    self.change(&own.code)?;
                    return Ok(format!("{} = {code};", own.code));
                }
                if own.kind == Kind::Sql {
                    let value = self.value(right)?;
                    if value.kind != Kind::Sql || assignment.operator != AssignmentOperator::Assign
                    {
                        return stop("keeps another value in place of a query");
                    }
                    self.change(&own.code)?;
                    return Ok(format!("{} = {};", own.code, maybe::owned(&value)));
                }
                if own.kind == Kind::BigInt {
                    return self.set_big_int(&own, assignment, right);
                }
                if own.kind == Kind::Date {
                    return self.set_date_variable(&own, assignment);
                }
                if matches!(own.kind, Kind::MaybeDate(_)) {
                    return self.set_date_or_nothing(&own, assignment);
                }
                if own.kind == Kind::Failure {
                    return self.keep_failure(own, right);
                }
                if own.kind == Kind::Error && assignment.operator == AssignmentOperator::Assign {
                    self.changed.insert(own.code.clone());
                    return Ok(format!("{} = {};", own.code, self.error(right)?));
                }
                if matches!(own.kind, Kind::MaybeResponse | Kind::Response) {
                    if assignment.operator != AssignmentOperator::Assign {
                        return stop("changes a response in an unusual way");
                    }
                    let value = self.value(right)?;
                    let value = self.kept_response(&own, &value)?;
                    self.changed.insert(own.code.clone());
                    return Ok(format!("{} = {value};", own.code));
                }
                if matches!(own.kind, Kind::Link | Kind::MaybeLink) {
                    if assignment.operator != AssignmentOperator::Assign {
                        return stop("changes an address in an unusual way");
                    }
                    let value = self.value(right)?;
                    let value = self.kept_link(&own, &value)?;
                    self.changed.insert(own.code.clone());
                    return Ok(format!("{} = {value};", own.code));
                }
                Target::Variable(own.code)
            }
            place => self.assigned_place(place)?,
        };
        let own = match assignment.operator {
            AssignmentOperator::Assign => None,
            _ => {
                let own = self.present(&target)?;
                Some(self.with_target_count(own, assignment)?)
            }
        };
        let value = match self.arranged_anew(&assignment.left, right)? {
            Some(value) => value,
            None => self.value(right)?,
        };
        let value = match own {
            None => value,
            Some(own) => self.combined(assignment.operator, own, value)?,
        };
        self.set(target, value)
    }

    fn swapped(
        &mut self,
        targets: &ArrayAssignmentTarget<'a>,
        values: &Expression<'a>,
    ) -> Result<String> {
        let unknown = || stop("takes a list apart into other places");
        let Expression::ArrayExpression(values) = values.get_inner_expression() else {
            return unknown();
        };
        if targets.rest.is_some() || targets.elements.len() != values.elements.len() {
            return unknown();
        }
        let mut lines = Vec::new();
        let mut names = Vec::new();
        for value in &values.elements {
            let Some(value) = value.as_expression() else {
                return unknown();
            };
            let term = self.value(value)?;
            let code = self.json_option(&term, false)?;
            let name = self.name("value");
            lines.push(format!("let {name} = {};", bare(&code)));
            names.push(name);
        }
        for (target, name) in targets.elements.iter().zip(names) {
            let target = match target.as_assignment_target() {
                Some(target) => self.assigned_place(target)?,
                None => return unknown(),
            };
            lines.push(self.set(target, Term::new(name, Kind::Owned))?);
        }
        Ok(lines.join("\n"))
    }

    pub fn assigned_place(&mut self, place: &AssignmentTarget<'a>) -> Result<Target> {
        match place {
            AssignmentTarget::AssignmentTargetIdentifier(name) => {
                Ok(Target::Variable(self.identifier(name)?.code))
            }
            AssignmentTarget::StaticMemberExpression(member) => {
                let key = quote(member.property.name.as_str());
                self.target(&member.object, vec![key])
            }
            AssignmentTarget::ComputedMemberExpression(member) => {
                let key = self.key(&member.expression)?;
                self.target(&member.object, vec![key])
            }
            target => stop(format!("sets {}", self.snippet(target))),
        }
    }

    fn arranged_anew(
        &mut self,
        place: &AssignmentTarget<'a>,
        value: &Expression<'a>,
    ) -> Result<Option<Term>> {
        if let Some(Part::Call(call)) = part(value)
            && let Some(Part::Static(callee)) = part(&call.callee)
            && self.snippet(&callee.object) == self.snippet(place)
            && let (method @ ("reverse" | "sort"), Some(arguments)) = (
                callee.property.name.as_str(),
                only_expressions(&call.arguments),
            )
            && arguments.len() < 2
        {
            let list = self.value(&callee.object)?;
            let list = self.reference(&list)?;
            let code = self.arranged(&list, method, arguments.first().copied())?;
            return Ok(Some(Term::new(code, Kind::Owned)));
        }
        Ok(None)
    }

    pub fn present(&mut self, target: &Target) -> Result<Term> {
        if let Target::Field(object, path) = target
            && self.is_filled(&object.code, path[0].trim_matches('"'))
        {
            return stop(format!("reads {} after it changed", path[0]));
        }
        let kind = match target {
            Target::Variable(_) => Kind::Owned,
            _ => Kind::Json,
        };
        Ok(Term::place(self.place_of(target), kind))
    }

    pub fn step(&mut self, target: &SimpleAssignmentTarget<'a>, by: i64) -> Result<String> {
        let first = match target {
            SimpleAssignmentTarget::StaticMemberExpression(member) => self.begin(&member.object)?,
            SimpleAssignmentTarget::ComputedMemberExpression(member) => {
                self.begin(&member.object)?
            }
            _ => None,
        };
        let first = first.map(|line| format!("{line}\n")).unwrap_or_default();
        let target = match target {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(name) => {
                Target::Variable(self.identifier(name)?.code)
            }
            SimpleAssignmentTarget::StaticMemberExpression(member) => {
                self.target(&member.object, vec![quote(member.property.name.as_str())])?
            }
            SimpleAssignmentTarget::ComputedMemberExpression(member) => {
                let key = self.key(&member.expression)?;
                self.target(&member.object, vec![key])?
            }
            _ => return stop(format!("changes {}", self.snippet(target))),
        };
        let own = self.present(&target)?;
        let own = self.by_reference(&own)?;
        let code = self.set(target, Term::new(format!("add({own}, {by})"), Kind::Item))?;
        Ok(format!("{first}{code}"))
    }

    fn combined(&mut self, operator: AssignmentOperator, own: Term, value: Term) -> Result<Term> {
        use AssignmentOperator::{
            Addition, Division, Exponential, LogicalAnd, LogicalNullish, LogicalOr, Multiplication,
            Remainder, Subtraction,
        };
        let arithmetic = |this: &mut Self, sign: &str| {
            let (own, value) = (this.number(&own)?, this.number(&value)?);
            Ok(Term::new(format!("({own} {sign} {value})"), Kind::Number))
        };
        match operator {
            Addition => {
                let (own, value) = (self.by_reference(&own)?, self.by_reference(&value)?);
                Ok(Term::new(format!("add({own}, {value})"), Kind::Item))
            }
            Subtraction => arithmetic(self, "-"),
            Multiplication => arithmetic(self, "*"),
            Division => arithmetic(self, "/"),
            Remainder => arithmetic(self, "%"),
            Exponential => {
                let (own, value) = (self.number(&own)?, self.number(&value)?);
                Ok(Term::new(
                    format!("f64::powf({}, {})", bare(&own), bare(&value)),
                    Kind::Number,
                ))
            }
            LogicalOr | LogicalAnd | LogicalNullish if self.acts_on_need(&value.code) => {
                let operator = match operator {
                    LogicalOr => LogicalOperator::Or,
                    LogicalAnd => LogicalOperator::And,
                    _ => LogicalOperator::Coalesce,
                };
                self.when_needed(operator, &own, &value)
            }
            LogicalOr | LogicalAnd | LogicalNullish => {
                let method = match operator {
                    LogicalOr => "truthy_or",
                    LogicalAnd => "truthy_and",
                    _ => "defined_or",
                };
                let value = self.by_reference(&value)?;
                let own = self.reference(&own)?;
                Ok(Term::new(format!("{own}.{method}({value})"), Kind::Owned))
            }
            _ => match operator.to_binary_operator() {
                Some(operator) => self.bitwise(operator, &own, &value),
                None => stop("changes a value with an unusual operator"),
            },
        }
    }

    pub fn set(&mut self, target: Target, value: Term) -> Result<String> {
        let place = self.place_of(&target);
        let (object, path) = match target {
            Target::Variable(name) => {
                if !self.variables.contains(&name) {
                    return stop(format!("changes the variable `{name}`"));
                }
                let code = self.variable_code(&value, false)?;
                self.changed.insert(name.clone());
                for local in self.locals.values_mut() {
                    if matches!(local, Local::Term(term) if term.code != name && mentions(&term.code, &name))
                    {
                        *local = Local::Outdated(format!("reads `{name}` after it changed").into());
                    }
                }
                let code = bare(&code);
                return Ok(match (is_state(&name), waits(code)) {
                    (true, true) => format!("let value = {code};\n*{name} = value;"),
                    (true, false) => format!("*{name} = {code};"),
                    _ => format!("{name} = {code};"),
                });
            }
            Target::Entry(entry, path) => {
                let (first, value) = self.apart(&value, &entry.map)?;
                let own = format!("{}.get_mut({})", entry.map, entry.key);
                return Ok(match path.as_slice() {
                    [] => format!("{first}{}.set({}, {value});", entry.map, entry.key),
                    [key] => format!("{first}{own}.assign({key}, {value});"),
                    path => format!("{first}{own}.assign_at(&[{}], {value});", path.join(", ")),
                });
            }
            Target::Field(object, path) => return self.fill(&object, &path, Some(value)),
            Target::Property(object, path) => (object, path),
        };
        let root = object.code.clone();
        if object.kind != Kind::Context {
            self.change(&root)?;
        }
        self.forget(&place, path.last().map_or("a value", String::as_str));
        self.forget_copies(&place);
        self.forget_computed(&place);
        if let Some(list) = place.strip_suffix(".prop(\"length\")") {
            self.forget(&format!("{list}.prop("), "an item of a list");
        }
        if let Kind::Fields(_) = object.kind {
            self.must_throw()?;
            let (first, value) = self.apart(&value, &root)?;
            return Ok(match path.as_slice() {
                [key] => format!("{first}{root}.set_arg({key}, {value})?;"),
                path => format!(
                    "{first}{root}.set_arg_at(&[{}], {value})?;",
                    path.join(", ")
                ),
            });
        }
        let own = changeable(&root);
        let assign = |value: &str| match path.as_slice() {
            [key] => format!("{own}.assign({key}, {value});"),
            path => format!("{own}.assign_at(&[{}], {value});", path.join(", ")),
        };
        if object.kind == Kind::Context {
            let value = self.by_reference(&value)?;
            return Ok(assign(&value));
        }
        let (first, value) = self.apart(&value, owner(&root))?;
        Ok(format!("{first}{}", assign(&value)))
    }

    pub fn fill(&mut self, object: &Term, path: &[String], value: Option<Term>) -> Result<String> {
        if !self.mode.fills_output {
            let name = match object.code.as_str() {
                "args.data" => "data",
                _ => "siblingData",
            };
            return Err(Stop::Fills(name.into()));
        }
        if self.is_in_callback {
            return stop("changes the document inside of a callback");
        }
        let (list, set, remove) = match (object.code.as_str(), path) {
            ("args.data", _) => ("data", "set", "remove"),
            (_, [_]) => ("sibling_data", "set_sibling", "remove_sibling"),
            _ => return stop("sets a property inside of `siblingData`"),
        };
        let key = match path {
            [key] => key.trim_start_matches('&').into(),
            path if path.iter().all(|key| key.starts_with('"')) => quote(
                &path
                    .iter()
                    .map(|key| key.trim_matches('"'))
                    .collect::<Vec<_>>()
                    .join("."),
            ),
            _ => return stop("sets a property by a computed name"),
        };
        let code = match value {
            None => format!("output = output.{remove}({key});"),
            Some(term) => {
                let term = match term.kind {
                    Kind::Date => date_value(&term),
                    _ => term,
                };
                let is_known = matches!(
                    term.kind,
                    Kind::Bool | Kind::Constant | Kind::Integer | Kind::Number | Kind::Text
                ) || (term.kind == Kind::Item && !term.is_place);
                match is_known {
                    true => {
                        let value = match term.kind {
                            Kind::Constant => self.by_reference(&term)?,
                            _ => self.json(&term, false)?,
                        };
                        format!("output = output.{set}({key}, {});", bare(&value))
                    }
                    false => {
                        let value = self.json_option(&term, false)?;
                        format!("output.{list}.push(({key}.into(), {value}));")
                    }
                }
            }
        };
        self.forget(&format!("{}.prop({})", object.code, path[0]), &path[0]);
        self.filled.insert(place(object, &path[0]));
        Ok(code)
    }

    pub fn is_filled(&self, object: &str, key: &str) -> bool {
        self.filled.contains(&format!("{object}.{key}"))
            || self
                .filled
                .iter()
                .any(|place| place.starts_with(&format!("{object}.&")))
    }

    pub fn change(&mut self, root: &str) -> Result<()> {
        let root = owner(root);
        if !root.contains('.') {
            self.changed.insert(root.into());
            return Ok(());
        }
        if self.mode.kept.is_none() {
            return Err(Stop::Keeps(root.into()));
        }
        self.changes = true;
        Ok(())
    }

    fn only_reads(&self, symbol: SymbolId, given: Option<Span>) -> bool {
        let Some(given) = given else {
            return false;
        };
        let semantic = &self.project.files[self.file].semantic;
        let writes = semantic.symbol_references(symbol);
        let writes = writes.filter(|reference| reference.is_write());
        let mut changes = writes
            .map(|reference| semantic.reference_span(reference).start)
            .chain(self.changes_of(symbol));
        !changes.any(|at| (given.start..given.end).contains(&at))
    }

    pub fn is_private(&self, symbol: SymbolId, later: Span, again: Option<SymbolId>) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let own = semantic.scoping().symbol_span(symbol);
        let is_repeated = |node: NodeId| {
            nodes.ancestor_kinds(node).any(|around| {
                let span = around.span();
                let is_function = matches!(
                    around,
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                );
                (is_function || is_loop(around))
                    && !later.contains_inclusive(span)
                    && !span.contains_inclusive(own)
            })
        };
        let mut starts = again.into_iter().flat_map(|own| {
            let starts = semantic.symbol_references(own);
            starts.filter(|own| !later.contains_inclusive(semantic.reference_span(own)))
        });
        let is_once = starts.next().is_none_or(|own| !is_repeated(own.node_id()));
        is_once
            && starts.next().is_none()
            && semantic.symbol_references(symbol).all(|reference| {
                later.contains_inclusive(semantic.reference_span(reference))
                    && !is_repeated(reference.node_id())
            })
    }

    fn is_settled(&self, symbol: SymbolId, later: Span) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let own = semantic.scoping().symbol_span(symbol);
        let is_inside = |at: u32| (later.start..later.end).contains(&at);
        let mut changes = self.changes_of(symbol);
        let writes = semantic.symbol_references(symbol);
        let writes = writes.filter(|reference| reference.is_write());
        changes.extend(writes.map(|own| semantic.reference_span(own).start));
        if changes.iter().any(|at| is_inside(*at)) {
            return false;
        }
        let is_read_now = semantic.symbol_references(symbol).all(|reference| {
            let node = reference.node_id();
            let ancestors = nodes.ancestor_kinds(node);
            let mut inner = ancestors.take_while(|around| later.contains_inclusive(around.span()));
            !is_inside(semantic.reference_span(reference).start)
                || !inner.any(|around| {
                    matches!(
                        around,
                        AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                    )
                })
        });
        let is_done = |node: NodeId| {
            let mut ancestors = nodes.ancestor_kinds(node);
            !ancestors.any(|around| {
                let span = around.span();
                let is_function = matches!(
                    around,
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                );
                let has_change = || changes.iter().any(|at| (span.start..span.end).contains(at));
                is_loop(around)
                    && !span.contains_inclusive(own)
                    && (span.contains_inclusive(later) || is_function && has_change())
            })
        };
        is_read_now
            || changes.iter().all(|at| *at < later.start)
                && semantic
                    .symbol_references(symbol)
                    .all(|reference| is_done(reference.node_id()))
    }

    fn forget_copies(&mut self, place: &str) {
        let copies = self.origins.iter();
        let copies = copies.filter(|(_, code)| place.starts_with(&format!("{code}.")));
        let copies: Vec<_> = copies.map(|(name, _)| name.clone()).collect();
        for name in copies {
            self.forget(&name, &format!("`{name}`"));
        }
    }

    pub fn change_collection(&mut self, code: &str) {
        self.changed.insert(code.into());
        self.forget_computed(code);
    }

    fn forget_computed(&mut self, place: &str) {
        for local in self.locals.values_mut() {
            if matches!(local, Local::Term(term) if !term.is_place && is_around(&term.code, place))
            {
                *local =
                    Local::Outdated("reads a result after its list, map or object changed".into());
            }
        }
    }

    pub fn forget(&mut self, code: &str, key: &str) {
        for local in self.locals.values_mut() {
            if matches!(local, Local::Term(term) if term.code.contains(code) || is_inside(&term.code, code))
            {
                *local = Local::Outdated(format!("reads {key} after it changed").into());
            }
        }
    }

    pub fn outer_symbols(&self) -> BTreeSet<SymbolId> {
        self.locals.keys().copied().collect()
    }
}

fn stored_place<'b, 'a>(
    call: &'b CallExpression<'a>,
    source: &str,
) -> Option<(String, &'b Expression<'a>)> {
    let Some(Part::Static(callee)) = part(&call.callee) else {
        return None;
    };
    let [key, value] = call.arguments.as_slice() else {
        return None;
    };
    let text = |span: Span| span.source_text(source).replace("?.", ".");
    let place = format!("{}.get({})", text(callee.object.span()), text(key.span()));
    (callee.property.name == "set").then_some((place, value.as_expression()?))
}

fn place(object: &Term, key: &str) -> String {
    format!("{}.{}", object.code, key.trim_matches('"'))
}
