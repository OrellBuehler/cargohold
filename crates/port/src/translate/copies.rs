use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, ArrayExpressionElement, AssignmentOperator, AssignmentTarget, BindingPattern,
            CallExpression, Expression, ForStatementLeft, IdentifierReference, LogicalOperator,
            ObjectPropertyKind, UnaryOperator,
        },
    },
    semantic::{NodeId, Semantic, SymbolId},
    span::{GetSpan, Span},
};

use super::{
    Body, Part, Result, Source, Translator,
    functions::function_of,
    part,
    shares::{Step, is_loop, literal_key, step},
    source_of, stop,
};
use crate::{
    json,
    project::{FileId, Project, Resolved},
};

pub const KEPT: &str = "changes a value that is also kept elsewhere";
pub const COPYING: &[&str] = &[
    "concat",
    "filter",
    "flat",
    "slice",
    "toReversed",
    "toSorted",
];
pub const FINDING: &[&str] = &["at", "find", "findLast", "get", "pop", "shift"];
const GROWING: &[&str] = &["add", "push", "set", "splice", "unshift"];
const SHRINKING: &[&str] = &["clear", "delete", "pop", "shift"];
pub const SORTING: &[&str] = &["reverse", "sort"];
pub const VISITING: &[&str] = &[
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
const MAX_COUNT_STEPS: usize = 500;
const MAX_STEPS: usize = 12;
pub const PAIRS: &str = "[pairs]";

pub type Given = (usize, Vec<Step>);
pub type Losses = HashMap<(FileId, u32), Rc<Vec<Given>>>;
pub type Name = (FileId, SymbolId);

#[derive(Clone, Debug)]
enum Missed {
    No,
    Given(Vec<(SymbolId, Vec<Step>)>),
    Yes,
}

impl Missed {
    fn or(self, other: impl FnOnce() -> Self) -> Self {
        match self {
            Self::No => other(),
            Self::Yes => Self::Yes,
            Self::Given(mut own) => match other() {
                Self::No => Self::Given(own),
                Self::Yes => Self::Yes,
                Self::Given(others) => {
                    own.extend(others);
                    Self::Given(own)
                }
            },
        }
    }

    fn any<T>(items: impl IntoIterator<Item = T>, mut test: impl FnMut(T) -> Self) -> Self {
        let mut missed = Self::No;
        for item in items {
            missed = missed.or(|| test(item));
        }
        missed
    }
}

#[derive(Clone, Copy)]
pub struct At {
    pub node: NodeId,
    pub start: u32,
    pub end: u32,
}

pub struct Change {
    pub path: Vec<Step>,
    pub at: At,
    through: Vec<Name>,
}

pub struct Store<'a> {
    pub path: Vec<Step>,
    pub value: &'a Expression<'a>,
    pub is_all: bool,
    pub node: NodeId,
}

pub type AllUses<'a> = HashMap<Name, Rc<Uses<'a>>>;

#[derive(Default)]
pub struct Uses<'a> {
    pub changes: Vec<Change>,
    pub reads: Vec<Vec<Step>>,
    pub stores: Vec<Store<'a>>,
    through: Vec<Name>,
    steps: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Reading {
    Nothing,
    Part,
    Replaces,
}

#[derive(Default)]
pub struct Search {
    pub finds_gaps: bool,
    pub open: RefCell<HashSet<(Name, Vec<Step>)>>,
    steps: Cell<usize>,
    changed: Option<(Name, Vec<Step>)>,
    target: Option<(Name, Vec<Step>)>,
    through: Vec<Name>,
    seen: RefCell<HashSet<(Name, Vec<Step>)>>,
}

impl Search {
    pub fn for_gaps() -> Self {
        Self {
            finds_gaps: true,
            ..Self::default()
        }
    }

    pub fn can_go_on(&self) -> bool {
        self.steps.set(self.steps.get() + 1);
        self.steps.get() < MAX_COUNT_STEPS
    }
}

#[derive(Clone, Copy)]
pub struct Copies<'s, 't, 'a> {
    pub project: &'t Project<'a>,
    pub file: FileId,
    pub search: &'s Search,
}

fn is_like(one: &Step, two: &Step) -> bool {
    one == two || *one == Step::Any || *two == Step::Any
}

pub fn starts_like(path: &[Step], start: &[Step]) -> bool {
    start.len() <= path.len() && start.iter().zip(path).all(|(one, two)| is_like(one, two))
}

pub fn after(first: Step, path: &[Step]) -> Vec<Step> {
    [&[first], path].concat()
}

pub fn before(path: &[Step], last: Step) -> Vec<Step> {
    let mut path = [path, &[last]].concat();
    if let Some(at) = path.iter().position(|own| *own == Step::Key(PAIRS.into()))
        && path.len() == at + 3
    {
        path.drain(at..at + 2);
        path[at] = Step::Any;
    }
    path
}

fn is_wrapper(kind: AstKind<'_>) -> bool {
    matches!(
        kind,
        AstKind::ChainExpression(_)
            | AstKind::ParenthesizedExpression(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSTypeAssertion(_)
    )
}

pub fn is_function(kind: AstKind<'_>) -> bool {
    matches!(
        kind,
        AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
    )
}

fn method_of<'e>(call: &'e CallExpression<'_>) -> Option<&'e str> {
    match part(&call.callee) {
        Some(Part::Static(callee)) => Some(callee.property.name.as_str()),
        _ => None,
    }
}

pub fn argument<'e, 'a>(call: &'e CallExpression<'a>, at: usize) -> Option<&'e Expression<'a>> {
    call.arguments.get(at)?.as_expression()
}

pub fn path_in(pattern: &BindingPattern<'_>, symbol: SymbolId) -> Option<(Vec<Step>, bool)> {
    path_to(pattern, symbol, |_| Step::Any)
}

pub fn path_to(
    pattern: &BindingPattern<'_>,
    symbol: SymbolId,
    place: fn(usize) -> Step,
) -> Option<(Vec<Step>, bool)> {
    let deeper = |own: Step, pattern: &BindingPattern<'_>| {
        let (path, is_rest) = path_to(pattern, symbol, place)?;
        Some((after(own, &path), is_rest))
    };
    let (found, rest) = match pattern {
        BindingPattern::BindingIdentifier(name) => {
            return (name.symbol_id() == symbol).then(|| (Vec::new(), false));
        }
        BindingPattern::AssignmentPattern(own) => return path_to(&own.left, symbol, place),
        BindingPattern::ObjectPattern(own) => {
            let mut parts = own.properties.iter();
            let found = parts.find_map(|own| deeper(step(json::key(&own.key)), &own.value));
            (found, &own.rest)
        }
        BindingPattern::ArrayPattern(own) => {
            let mut parts = own.elements.iter().enumerate();
            let found = parts.find_map(|(at, own)| deeper(place(at), own.as_binding_pattern()?));
            (found, &own.rest)
        }
    };
    found.or_else(|| Some((path_to(&rest.as_ref()?.argument, symbol, place)?.0, true)))
}

impl<'s, 't, 'a> Copies<'s, 't, 'a> {
    pub fn new(project: &'t Project<'a>, file: FileId, search: &'s Search) -> Self {
        Self {
            project,
            file,
            search,
        }
    }

    pub fn semantic(&self) -> &'t Semantic<'a> {
        &self.project.files[self.file].semantic
    }

    pub fn symbol(&self, expression: &Expression<'a>) -> Option<SymbolId> {
        let Expression::Identifier(name) = expression.get_inner_expression() else {
            return None;
        };
        let scoping = self.semantic().scoping();
        scoping.get_reference(name.reference_id()).symbol_id()
    }

    pub fn is_unknown(&self, name: &IdentifierReference<'_>) -> bool {
        let scoping = self.semantic().scoping();
        scoping
            .get_reference(name.reference_id())
            .symbol_id()
            .is_none()
    }

    fn text(&self, span: Span) -> String {
        let text = span.source_text(self.project.files[self.file].source);
        text.replace("?.", ".").replace('!', "")
    }

    pub fn at(&self, node: NodeId) -> At {
        let span = self.semantic().nodes().kind(node).span();
        At {
            node,
            start: span.start,
            end: span.end,
        }
    }

    pub fn at_end(&self, node: NodeId) -> At {
        let own = self.at(node);
        At {
            start: own.end,
            ..own
        }
    }

    pub fn called(&self, callee: &Expression<'a>) -> Option<(Self, Source<'a>)> {
        let symbol = self.symbol(callee)?;
        let Resolved::Local(file, symbol) = self.project.resolve(self.file, symbol) else {
            return None;
        };
        let source = function_of(self.project, file, symbol)?;
        Some((Self { file, ..*self }, source))
    }

    pub fn function_in(&self, argument: &Expression<'a>) -> Option<(Self, Source<'a>)> {
        let node = match argument.get_inner_expression() {
            Expression::ArrowFunctionExpression(arrow) => arrow.node_id(),
            Expression::FunctionExpression(function) => function.node_id(),
            _ => return self.called(argument),
        };
        Some((*self, source_of(self.semantic().nodes().kind(node))?))
    }

    pub fn function_around(&self, node: NodeId) -> Option<NodeId> {
        let nodes = self.semantic().nodes();
        let mut around = nodes.ancestor_ids(node);
        around.find(|id| is_function(nodes.kind(*id)))
    }

    pub fn unwrapped(&self, mut node: NodeId) -> NodeId {
        let nodes = self.semantic().nodes();
        while is_wrapper(nodes.parent_kind(node)) {
            node = nodes.parent_id(node);
        }
        node
    }

    pub fn uses(&self, symbol: SymbolId) -> Rc<Uses<'a>> {
        let name = (self.file, symbol);
        if let Some(known) = self.project.uses.borrow().get(&name) {
            return known.clone();
        }
        let mut uses = Uses::default();
        self.uses_of(symbol, &[], false, &mut uses);
        let uses = Rc::new(uses);
        self.project.uses.borrow_mut().insert(name, uses.clone());
        uses
    }

    fn uses_of(&self, symbol: SymbolId, path: &[Step], is_copy: bool, uses: &mut Uses<'a>) {
        let name = (self.file, symbol);
        if uses.steps > MAX_STEPS || uses.through.contains(&name) {
            return;
        }
        uses.steps += 1;
        uses.through.push(name);
        let references = self.semantic().symbol_references(symbol);
        for reference in references.filter(|own| own.is_read()) {
            self.follow(reference.node_id(), path, is_copy, uses);
        }
        uses.through.pop();
        uses.steps -= 1;
    }

    fn uses_in(
        &self,
        pattern: &BindingPattern<'a>,
        path: &[Step],
        is_copy: bool,
        uses: &mut Uses<'a>,
    ) {
        let is_pair = matches!(pattern, BindingPattern::ArrayPattern(_));
        for name in pattern.get_binding_identifiers() {
            let symbol = name.symbol_id();
            let Some((own, is_rest)) = path_in(pattern, symbol) else {
                continue;
            };
            let is_copy = is_rest || is_copy && own.is_empty();
            let is_read = !own.is_empty();
            let path = match own.split_first() {
                Some((_, own)) if is_pair && path == [Step::Any] && self.is_map(uses) => {
                    [path, own].concat()
                }
                _ => own
                    .into_iter()
                    .fold(path.to_vec(), |path, own| before(&path, own)),
            };
            if is_read {
                uses.reads.push(path.clone());
            }
            self.uses_of(symbol, &path, is_copy, uses);
        }
    }

    fn is_map(&self, uses: &Uses<'a>) -> bool {
        let first = uses.through.first();
        first.is_some_and(|(file, symbol)| *file == self.file && self.is_made(*symbol, &["Map"]))
    }

    fn is_made(&self, symbol: SymbolId, names: &[&str]) -> bool {
        matches!(self.semantic().symbol_declaration(symbol).kind(),
            AstKind::VariableDeclarator(own)
                if matches!(&own.init, Some(Expression::NewExpression(new))
                    if names.contains(&self.text(new.callee.span()).as_str())))
    }

    fn uses_given(
        &self,
        node: NodeId,
        (other, pattern): (&Self, &BindingPattern<'a>),
        path: &[Step],
        uses: &mut Uses<'a>,
    ) {
        let at = self.at(node);
        let pattern_at = pattern.span();
        let is_here = at.start <= pattern_at.start && pattern_at.end <= at.end;
        if other.file == self.file && is_here {
            return self.uses_in(pattern, path, false, uses);
        }
        let mut inner = Uses {
            through: uses.through.clone(),
            steps: uses.steps + 1,
            ..Uses::default()
        };
        other.uses_in(pattern, path, false, &mut inner);
        let changes = inner.changes.into_iter();
        uses.changes.extend(changes.map(|own| Change { at, ..own }));
        uses.reads.extend(inner.reads);
    }

    fn uses_in_visitor(
        &self,
        node: NodeId,
        (call, at): (&CallExpression<'a>, usize),
        path: &[Step],
        uses: &mut Uses<'a>,
    ) {
        if let Some((other, source)) = argument(call, 0).and_then(|own| self.function_in(own))
            && let Some(pattern) = source.patterns().get(at)
        {
            let path = before(path, Step::Any);
            self.uses_given(node, (&other, pattern), &path, uses);
        }
    }

    fn follow(&self, node: NodeId, path: &[Step], is_copy: bool, uses: &mut Uses<'a>) {
        let nodes = self.semantic().nodes();
        let node = self.unwrapped(node);
        let own = nodes.kind(node).span();
        let parent = nodes.parent_id(node);
        match nodes.kind(parent) {
            AstKind::StaticMemberExpression(member) => {
                let key = step(Some(member.property.name.to_string()));
                self.follow_member(parent, key, (path, is_copy), uses);
            }
            AstKind::ComputedMemberExpression(member) if member.object.span() == own => {
                let key = step(literal_key(&member.expression));
                self.follow_member(parent, key, (path, is_copy), uses);
            }
            AstKind::VariableDeclarator(declarator) => {
                self.uses_in(&declarator.id, path, is_copy, uses);
            }
            AstKind::ForOfStatement(statement) if statement.right.span() == own => {
                if let ForStatementLeft::VariableDeclaration(declaration) = &statement.left {
                    for declarator in &declaration.declarations {
                        self.uses_in(&declarator.id, &before(path, Step::Any), false, uses);
                    }
                }
            }
            AstKind::LogicalExpression(logical)
                if logical.operator != LogicalOperator::And || logical.right.span() == own =>
            {
                self.follow(parent, path, is_copy, uses);
            }
            AstKind::ConditionalExpression(conditional) if conditional.test.span() != own => {
                self.follow(parent, path, is_copy, uses);
            }
            AstKind::AssignmentExpression(assignment) if assignment.right.span() == own => {
                if let AssignmentTarget::AssignmentTargetIdentifier(name) = &assignment.left {
                    let scoping = self.semantic().scoping();
                    let name = scoping.get_reference(name.reference_id()).symbol_id();
                    if let Some(name) = name {
                        self.uses_of(name, path, is_copy, uses);
                    }
                }
            }
            AstKind::CallExpression(call) => {
                self.follow_argument(parent, call, own, (path, is_copy), uses);
            }
            _ => {}
        }
    }

    fn follow_argument(
        &self,
        node: NodeId,
        call: &'a CallExpression<'a>,
        own: Span,
        (path, is_copy): (&[Step], bool),
        uses: &mut Uses<'a>,
    ) {
        let mut arguments = call.arguments.iter();
        let Some(at) = arguments.position(|argument| argument.span() == own) else {
            return;
        };
        if let Some((other, source)) = self.called(&call.callee) {
            if let Some(pattern) = source.patterns().get(at) {
                self.uses_given(node, (&other, pattern), path, uses);
            }
            return;
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return;
        };
        if self.symbol(&callee.object).is_some() {
            return;
        }
        match callee.property.name.as_str() {
            "assign" if at == 0 => {
                self.change(node, before(path, Step::Any), is_copy, uses);
                let values = call.arguments[1..].iter();
                let values = values.filter_map(Argument::as_expression);
                uses.stores.extend(values.map(|value| Store {
                    path: path.to_vec(),
                    value,
                    is_all: true,
                    node,
                }));
                self.follow(node, path, is_copy, uses);
            }
            "entries" => self.follow_pairs(node, path, uses),
            "from" | "values" => self.follow(node, path, true, uses),
            _ => {}
        }
    }

    fn follow_pairs(&self, node: NodeId, path: &[Step], uses: &mut Uses<'a>) {
        self.follow(node, &before(path, Step::Key(PAIRS.into())), true, uses);
    }

    fn change(&self, node: NodeId, path: Vec<Step>, is_copy: bool, uses: &mut Uses<'a>) {
        if !is_copy {
            uses.changes.push(Change {
                path,
                at: self.at(node),
                through: uses.through.clone(),
            });
        }
    }

    fn follow_member(
        &self,
        member: NodeId,
        key: Step,
        (path, is_copy): (&[Step], bool),
        uses: &mut Uses<'a>,
    ) {
        let nodes = self.semantic().nodes();
        let node = self.unwrapped(member);
        let own = nodes.kind(node).span();
        let parent = nodes.parent_id(node);
        let deeper = before(path, key.clone());
        match nodes.kind(parent) {
            AstKind::CallExpression(call) if call.callee.span() == own => {
                if let Step::Key(method) = &key {
                    self.follow_method(parent, (call, method), (path, is_copy), uses);
                }
            }
            AstKind::AssignmentExpression(assignment) if assignment.left.span() == own => {
                self.change(parent, deeper.clone(), is_copy, uses);
                let is_store = matches!(
                    assignment.operator,
                    AssignmentOperator::Assign
                        | AssignmentOperator::LogicalNullish
                        | AssignmentOperator::LogicalOr
                );
                if is_store {
                    uses.stores.push(Store {
                        path: deeper.clone(),
                        value: &assignment.right,
                        is_all: false,
                        node: parent,
                    });
                    self.follow(parent, &deeper, false, uses);
                }
            }
            AstKind::UpdateExpression(_) => self.change(parent, deeper, is_copy, uses),
            AstKind::UnaryExpression(unary) if unary.operator == UnaryOperator::Delete => {
                self.change(parent, deeper, is_copy, uses);
            }
            _ => {
                if key != Step::Key("length".into()) {
                    uses.reads.push(deeper.clone());
                }
                self.follow(node, &deeper, false, uses);
            }
        }
    }

    fn follow_method(
        &self,
        node: NodeId,
        (call, method): (&'a CallExpression<'a>, &str),
        (path, is_copy): (&[Step], bool),
        uses: &mut Uses<'a>,
    ) {
        let item = before(path, Step::Any);
        let is_growing = GROWING.contains(&method);
        if is_growing || SHRINKING.contains(&method) || SORTING.contains(&method) {
            self.change(node, item.clone(), is_copy, uses);
        }
        if is_growing {
            let first = match method {
                "set" => 1,
                "splice" => 2,
                _ => 0,
            };
            for argument in call.arguments.iter().skip(first) {
                let (value, is_all) = match argument {
                    Argument::SpreadElement(own) => (&own.argument, true),
                    own => match own.as_expression() {
                        Some(own) => (own, false),
                        None => continue,
                    },
                };
                uses.stores.push(Store {
                    path: if is_all { path.to_vec() } else { item.clone() },
                    value,
                    is_all,
                    node,
                });
            }
        }
        if VISITING.contains(&method) {
            self.uses_in_visitor(node, (call, 0), path, uses);
        }
        if matches!(method, "reduce" | "reduceRight") {
            self.uses_in_visitor(node, (call, 1), path, uses);
        }
        if FINDING.contains(&method) {
            self.follow(node, &item, false, uses);
        } else if method == "entries" {
            self.follow_pairs(node, path, uses);
        } else if COPYING.contains(&method) || method == "values" {
            self.follow(node, path, true, uses);
        } else if SORTING.contains(&method) {
            self.follow(node, path, is_copy, uses);
        }
    }

    fn missed(&self, value: &Expression<'a>, path: &[Step], at: At, steps: usize) -> Missed {
        if steps > MAX_STEPS {
            return Missed::No;
        }
        let steps = steps + 1;
        match part(value) {
            Some(Part::Static(member)) if member.property.name == "length" => return Missed::No,
            Some(Part::Static(member)) => {
                let key = step(Some(member.property.name.to_string()));
                return self.missed(&member.object, &after(key, path), at, steps);
            }
            Some(Part::Computed(member)) => {
                let key = step(literal_key(&member.expression));
                return self.missed(&member.object, &after(key, path), at, steps);
            }
            Some(Part::Call(call)) => return self.missed_in_call(call, path, at, steps),
            None => {}
        }
        let is_new = path.len() < 2;
        match value.get_inner_expression() {
            Expression::Identifier(_) => match self.symbol(value) {
                Some(symbol) => self.missed_at(symbol, path, at, steps),
                None => Missed::No,
            },
            Expression::AwaitExpression(own) => self.missed(&own.argument, path, at, steps),
            Expression::AssignmentExpression(own) => self.missed(&own.right, path, at, steps),
            Expression::ConditionalExpression(own) => {
                Missed::any([&own.consequent, &own.alternate], |own| {
                    self.missed(own, path, at, steps)
                })
            }
            Expression::LogicalExpression(own) => {
                let last = self.missed(&own.right, path, at, steps);
                match own.operator {
                    LogicalOperator::And => last,
                    _ => last.or(|| self.missed(&own.left, path, at, steps)),
                }
            }
            Expression::ObjectExpression(object) if !is_new => {
                let mut missed = Missed::No;
                for property in &object.properties {
                    match property {
                        ObjectPropertyKind::SpreadProperty(own) => {
                            missed = missed.or(|| self.missed(&own.argument, path, at, steps));
                        }
                        ObjectPropertyKind::ObjectProperty(own) => {
                            let key = step(json::key(&own.key));
                            if !is_like(&key, &path[0]) {
                                continue;
                            }
                            let own = self.missed(&own.value, &path[1..], at, steps);
                            missed = match key == path[0] && key != Step::Any {
                                true => own,
                                false => missed.or(|| own),
                            };
                        }
                        ObjectPropertyKind::MethodProperty(_) => {}
                    }
                }
                missed
            }
            Expression::ArrayExpression(array) if !is_new => {
                Missed::any(&array.elements, |element| match element {
                    ArrayExpressionElement::SpreadElement(own) => {
                        self.missed(&own.argument, path, at, steps)
                    }
                    own => match own.as_expression() {
                        Some(own) => self.missed(own, &path[1..], at, steps),
                        None => Missed::No,
                    },
                })
            }
            Expression::NewExpression(new) if !is_new => {
                let first = new.arguments.first().and_then(Argument::as_expression);
                match (self.text(new.callee.span()).as_str(), first) {
                    ("Map", Some(pairs)) => self.missed(pairs, &after(Step::Any, path), at, steps),
                    ("Set", Some(items)) => self.missed(items, path, at, steps),
                    _ => Missed::No,
                }
            }
            _ => Missed::No,
        }
    }

    fn missed_in_call(
        &self,
        call: &CallExpression<'a>,
        path: &[Step],
        at: At,
        steps: usize,
    ) -> Missed {
        let given = |index: usize, path: &[Step]| match argument(call, index) {
            Some(own) => self.missed(own, path, at, steps),
            None => Missed::No,
        };
        if let Some((other, source)) = self.called(&call.callee) {
            return other.missed_given(&source, path, steps, given);
        }
        let is_new = path.len() < 2;
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return match self.imported(&call.callee) {
                Some((package, name))
                    if package.starts_with("lodash") && name != "cloneDeep" && !is_new =>
                {
                    given(0, &vec![Step::Any; path.len()])
                }
                _ => Missed::No,
            };
        };
        let object = &callee.object;
        let method = callee.property.name.as_str();
        if self.imported(object).is_some() {
            return Missed::No;
        }
        if matches!(object.get_inner_expression(), Expression::Identifier(_))
            && self.symbol(object).is_none()
        {
            return match (method, call.arguments.len()) {
                ("assign", _) if is_new => given(0, path),
                ("assign", all) => Missed::any(0..all, |own| given(own, path)),
                _ if is_new => Missed::No,
                ("from", 2) => match (argument(call, 0), argument(call, 1)) {
                    (Some(list), Some(visitor)) => {
                        self.missed_in_map((list, visitor), path, at, steps)
                    }
                    _ => Missed::No,
                },
                ("all" | "from" | "values", _) => given(0, path),
                ("entries", _) if path.len() > 2 => given(0, &path[1..]),
                ("fromEntries", _) => given(0, &after(Step::Any, path)),
                _ => Missed::No,
            };
        }
        let first = argument(call, 0);
        let is_stored =
            matches!(part(object), Some(Part::Static(own)) if own.property.name == "kv");
        if is_stored
            || matches!(method, "find" | "findLast")
                && first.is_none_or(|own| self.function_in(own).is_none())
        {
            return Missed::No;
        }
        if matches!(method, "pop" | "shift") {
            return match self.place(object) {
                Some((symbol, chain)) => {
                    let path = [chain.as_slice(), &[Step::Any], path].concat();
                    self.missed_sources(symbol, &path, at, steps)
                }
                None => self.missed(object, &after(Step::Any, path), at, steps),
            };
        }
        if FINDING.contains(&method) {
            return self.missed(object, &after(Step::Any, path), at, steps);
        }
        if SORTING.contains(&method) {
            return self.missed(object, path, at, steps);
        }
        if is_new {
            return Missed::No;
        }
        match (method, first) {
            ("map", Some(visitor)) => self.missed_in_map((object, visitor), path, at, steps),
            ("flatMap", Some(visitor)) => {
                let path = after(Step::Any, path);
                self.missed_in_map((object, visitor), &path, at, steps)
            }
            ("reduce" | "reduceRight", Some(visitor)) => {
                self.missed_in_reduce((object, visitor), path, at, steps)
            }
            ("concat", _) => {
                let missed = self.missed(object, path, at, steps);
                missed.or(|| given(0, path))
            }
            ("entries", _) if path.len() > 2 => self.missed(object, &path[1..], at, steps),
            ("values", _) => self.missed(object, path, at, steps),
            _ if COPYING.contains(&method) => self.missed(object, path, at, steps),
            _ => Missed::No,
        }
    }

    fn imported(&self, expression: &Expression<'a>) -> Option<(String, String)> {
        match self.project.resolve(self.file, self.symbol(expression)?) {
            Resolved::Package(package, name) => Some((package, name)),
            _ => None,
        }
    }

    fn place(&self, expression: &Expression<'a>) -> Option<(SymbolId, Vec<Step>)> {
        let (object, key) = match part(expression) {
            Some(Part::Static(member)) => {
                let key = Some(member.property.name.to_string());
                (&member.object, step(key))
            }
            Some(Part::Computed(member)) => (&member.object, step(literal_key(&member.expression))),
            Some(Part::Call(_)) => return None,
            None => return Some((self.symbol(expression)?, Vec::new())),
        };
        let (symbol, path) = self.place(object)?;
        Some((symbol, before(&path, key)))
    }

    fn missed_in_map(
        &self,
        (list, visitor): (&Expression<'a>, &Expression<'a>),
        path: &[Step],
        at: At,
        steps: usize,
    ) -> Missed {
        let Some((other, source)) = self.function_in(visitor) else {
            return Missed::No;
        };
        other.missed_given(&source, &path[1..], steps, |index, path| match index {
            0 => self.missed(list, &after(Step::Any, path), at, steps),
            _ => Missed::No,
        })
    }

    fn missed_in_reduce(
        &self,
        (list, visitor): (&Expression<'a>, &Expression<'a>),
        path: &[Step],
        at: At,
        steps: usize,
    ) -> Missed {
        let Some((other, source)) = self.function_in(visitor) else {
            return Missed::No;
        };
        let item = |index: usize, path: &[Step]| match index {
            1 => self.missed(list, &after(Step::Any, path), at, steps),
            _ => Missed::No,
        };
        let returned = other.missed_given(&source, path, steps, item);
        returned.or(|| {
            let patterns = source.patterns();
            let Some(BindingPattern::BindingIdentifier(all)) = patterns.first() else {
                return Missed::No;
            };
            let node = other.node_of(&source);
            let uses = other.uses(all.symbol_id());
            Missed::any(&uses.stores, |own| {
                let missed = other.missed_store(own, path, other.at_end(node), steps);
                other.missed_outside(&source, missed, item)
            })
        })
    }

    pub fn node_of(&self, source: &Source<'a>) -> NodeId {
        let parameters = source.parameters.node_id();
        self.semantic().nodes().parent_id(parameters)
    }

    fn missed_given(
        &self,
        source: &Source<'a>,
        path: &[Step],
        steps: usize,
        argument: impl FnMut(usize, &[Step]) -> Missed,
    ) -> Missed {
        let missed = self.missed_in_returns(source, path, steps);
        self.missed_outside(source, missed, argument)
    }

    fn missed_outside(
        &self,
        source: &Source<'a>,
        missed: Missed,
        mut argument: impl FnMut(usize, &[Step]) -> Missed,
    ) -> Missed {
        match missed {
            Missed::Given(given) => Missed::any(given, |(symbol, path)| {
                match self.parameter_of(source, symbol) {
                    Some((index, own)) => argument(index, &[own, path].concat()),
                    None => Missed::No,
                }
            }),
            missed => missed,
        }
    }

    pub fn parameter_of(
        &self,
        source: &Source<'a>,
        symbol: SymbolId,
    ) -> Option<(usize, Vec<Step>)> {
        let mut patterns = source.patterns().into_iter().enumerate();
        patterns.find_map(|(at, pattern)| Some((at, path_in(pattern, symbol)?.0)))
    }

    fn missed_in_returns(&self, source: &Source<'a>, path: &[Step], steps: usize) -> Missed {
        let end = self.at_end(self.node_of(source));
        Missed::any(self.returned(source).iter(), |value| {
            self.missed(value, path, end, steps)
        })
    }

    pub fn returned(&self, source: &Source<'a>) -> Rc<Vec<&'a Expression<'a>>> {
        let place = (self.file, source.span.start);
        if let Some(known) = self.project.returned.borrow().get(&place) {
            return known.clone();
        }
        let returned = Rc::new(self.returned_by(source));
        let mut all = self.project.returned.borrow_mut();
        all.insert(place, returned.clone());
        returned
    }

    fn returned_by(&self, source: &Source<'a>) -> Vec<&'a Expression<'a>> {
        if let Body::Value(value) = source.body {
            return vec![value];
        }
        let function = self.node_of(source);
        let nodes = self.semantic().nodes();
        let values = nodes.iter().filter_map(|node| match node.kind() {
            AstKind::ReturnStatement(last)
                if source.span.contains_inclusive(last.span)
                    && self.function_around(node.id()) == Some(function) =>
            {
                last.argument.as_ref()
            }
            _ => None,
        });
        values.collect()
    }

    pub fn tested(
        &self,
        node: NodeId,
        name: &'static str,
        test: impl FnOnce(&Self) -> bool,
    ) -> bool {
        let place = (self.file, node, name);
        let known = self.project.tested.borrow().get(&place).copied();
        known.unwrap_or_else(|| {
            let found = test(self);
            self.project.tested.borrow_mut().insert(place, found);
            found
        })
    }

    fn missed_store(&self, store: &Store<'a>, path: &[Step], at: At, steps: usize) -> Missed {
        let left = store.path.len() + usize::from(store.is_all);
        if path.len() <= left || !starts_like(path, &store.path) {
            return Missed::No;
        }
        self.missed(store.value, &path[store.path.len()..], at, steps)
    }

    fn missed_at(&self, symbol: SymbolId, path: &[Step], at: At, steps: usize) -> Missed {
        if let Some((name, target)) = &self.search.target {
            let is_same = *name == (self.file, symbol)
                && target.len() == path.len()
                && starts_like(target, path);
            return match is_same {
                true => Missed::Yes,
                false => self.missed_sources(symbol, path, at, steps),
            };
        }
        if self.search.through.contains(&(self.file, symbol)) {
            return self.missed_sources(symbol, path, at, steps);
        }
        if self.is_put_back(symbol, path, at) {
            return Missed::No;
        }
        match self.read_later(symbol, path, at) {
            Reading::Part => Missed::Yes,
            Reading::Replaces => Missed::No,
            Reading::Nothing => {
                let missed = self.missed_holders(symbol, path, at, steps);
                missed.or(|| self.missed_sources(symbol, path, at, steps))
            }
        }
    }

    fn is_put_back(&self, symbol: SymbolId, path: &[Step], at: At) -> bool {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let through = self.search.through.iter();
        let mut through = through.filter(|(file, _)| *file == self.file);
        through.any(|(_, own)| {
            semantic.symbol_references(*own).any(|reference| {
                let node = reference.node_id();
                semantic.reference_span(reference).start >= at.end
                    && self.holder(node).is_some_and(|(holder, chain)| {
                        holder == symbol && chain.len() < path.len() && starts_like(path, &chain)
                    })
                    && nodes.ancestor_ids(node).any(|id| {
                        let AstKind::ExpressionStatement(_) = nodes.kind(id) else {
                            return false;
                        };
                        let block = nodes.kind(nodes.parent_id(id)).span();
                        block.start <= at.start && at.end <= block.end
                    })
            })
        })
    }

    fn missed_holders(&self, symbol: SymbolId, path: &[Step], at: At, steps: usize) -> Missed {
        if steps > MAX_STEPS {
            return Missed::No;
        }
        let references = self.semantic().symbol_references(symbol);
        let holders = references.filter_map(|own| {
            let (holder, chain) = self.holder(own.node_id())?;
            (holder != symbol).then_some((own.node_id(), holder, chain))
        });
        let holders: Vec<_> = holders.collect();
        Missed::any(&holders, |(node, holder, chain)| {
            let is_twice = || {
                self.is_put_again(symbol, *node)
                    || holders.iter().any(|(other, own, other_chain)| {
                        other != node
                            && (own, other_chain) == (holder, chain)
                            && !self.is_other_branch(*other, *node)
                    })
            };
            let path = [chain.as_slice(), path].concat();
            let name = (self.file, *holder);
            let is_other_place = match &self.search.changed {
                Some((own, changed)) if *own == name => {
                    chain.contains(&Step::Any) && is_twice()
                        || changed.len() != path.len()
                        || !starts_like(changed, &path)
                }
                _ => false,
            };
            match self.search.through.contains(&name) && !is_other_place {
                true => Missed::No,
                false => match self.read_later(*holder, &path, at) {
                    Reading::Part => Missed::Yes,
                    _ => Missed::No,
                },
            }
        })
    }

    fn is_put_again(&self, symbol: SymbolId, node: NodeId) -> bool {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.symbol_declaration(symbol).kind().span();
        let around = nodes.ancestor_ids(node).filter(|id| self.is_repeated(*id));
        let around = around.map(|id| nodes.kind(id).span());
        let mut around = around.take_while(|own| !own.contains_inclusive(declared));
        around.any(|own| {
            let mut references = semantic.symbol_references(symbol);
            !references.any(|other| {
                other.is_write() && own.contains_inclusive(semantic.reference_span(other))
            })
        })
    }

    fn is_other_branch(&self, one: NodeId, two: NodeId) -> bool {
        let nodes = self.semantic().nodes();
        let two = nodes.kind(two).span();
        let mut last = nodes.kind(one).span();
        for id in nodes.ancestor_ids(one) {
            let kind = nodes.kind(id);
            if kind.span().contains_inclusive(two) {
                let branches = match kind {
                    AstKind::IfStatement(own) => match &own.alternate {
                        Some(alternate) => [own.consequent.span(), alternate.span()],
                        None => return false,
                    },
                    AstKind::ConditionalExpression(own) => {
                        [own.consequent.span(), own.alternate.span()]
                    }
                    _ => return false,
                };
                return branches.contains(&last) && !last.contains_inclusive(two);
            }
            last = kind.span();
        }
        false
    }

    fn holder(&self, node: NodeId) -> Option<(SymbolId, Vec<Step>)> {
        let nodes = self.semantic().nodes();
        let mut node = node;
        let mut path = Vec::new();
        loop {
            node = self.unwrapped(node);
            let own = nodes.kind(node).span();
            let parent = nodes.parent_id(node);
            match nodes.kind(parent) {
                AstKind::ObjectProperty(property) if property.value.span() == own => {
                    path.insert(0, step(json::key(&property.key)));
                }
                AstKind::ArrayExpression(_) => path.insert(0, Step::Any),
                AstKind::NewExpression(new) => match self.text(new.callee.span()).as_str() {
                    "Map" if path.len() > 1 => {
                        path.remove(0);
                    }
                    "Set" => {}
                    _ => return None,
                },
                AstKind::ObjectExpression(_)
                | AstKind::ConditionalExpression(_)
                | AstKind::LogicalExpression(_) => {}
                AstKind::AssignmentExpression(assignment) if assignment.right.span() == own => {
                    let (object, key) = match &assignment.left {
                        AssignmentTarget::StaticMemberExpression(member) => {
                            let key = Some(member.property.name.to_string());
                            (&member.object, step(key))
                        }
                        AssignmentTarget::ComputedMemberExpression(member) => {
                            (&member.object, step(literal_key(&member.expression)))
                        }
                        _ => return None,
                    };
                    let (symbol, chain) = self.place(object)?;
                    return Some((symbol, [chain, vec![key], path].concat()));
                }
                AstKind::VariableDeclarator(declarator) if !path.is_empty() => {
                    let name = declarator.id.get_binding_identifier()?;
                    return Some((name.symbol_id(), path));
                }
                AstKind::CallExpression(call) if call.callee.span() != own => {
                    let Some(Part::Static(callee)) = part(&call.callee) else {
                        return None;
                    };
                    if !GROWING.contains(&callee.property.name.as_str()) {
                        return None;
                    }
                    let (symbol, chain) = self.place(&callee.object)?;
                    return Some((symbol, [chain, vec![Step::Any], path].concat()));
                }
                _ => return None,
            }
            node = parent;
        }
    }

    fn missed_sources(&self, symbol: SymbolId, path: &[Step], at: At, steps: usize) -> Missed {
        let place = ((self.file, symbol), path.to_vec());
        if steps > MAX_STEPS || !self.search.seen.borrow_mut().insert(place) {
            return Missed::No;
        }
        let steps = steps + 1;
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let is_before = |node: NodeId| {
            let own = nodes.kind(node).span();
            own.end <= at.start || self.search.target.is_none() && self.repeats(node, at)
        };
        let is_certain = |node: NodeId| {
            let statement = nodes.parent_id(node);
            let block = nodes.kind(nodes.parent_id(statement)).span();
            matches!(nodes.kind(statement), AstKind::ExpressionStatement(_))
                && block.start <= at.start
                && at.end <= block.end
                && nodes.kind(node).span().end <= at.start
        };
        let writes = semantic.symbol_references(symbol).filter_map(|reference| {
            let node = nodes.parent_id(reference.node_id());
            match nodes.kind(node) {
                AstKind::AssignmentExpression(own) if reference.is_write() => {
                    Some((node, own.operator, &own.right))
                }
                _ => None,
            }
        });
        let writes: Vec<_> = writes.filter(|(node, ..)| is_before(*node)).collect();
        let uses = self.uses(symbol);
        let stores = uses.stores.iter();
        let stores: Vec<_> = stores.filter(|own| is_before(own.node)).collect();
        let is_assignment = |node: NodeId| {
            matches!(nodes.kind(node), AstKind::AssignmentExpression(own)
                if own.operator == AssignmentOperator::Assign)
        };
        let renewals = stores.iter().filter(|own| {
            own.path.len() < path.len()
                && own
                    .path
                    .iter()
                    .zip(path)
                    .all(|(one, two)| one == two && *one != Step::Any)
        });
        let renewals = renewals.map(|own| own.node);
        let renewals = renewals.chain(writes.iter().map(|(node, ..)| *node));
        let renewals = renewals.filter(|node| is_assignment(*node) && is_certain(*node));
        let renewed = renewals.map(|node| nodes.kind(node).span().start).max();
        let is_alive = |node: NodeId| {
            let start = nodes.kind(node).span().start;
            renewed.is_none_or(|renewed| start >= renewed)
        };
        let when = |node: NodeId| match at.start < nodes.kind(node).span().start {
            true => at,
            false => self.at(node),
        };
        let writes = writes.iter().filter(|(node, ..)| is_alive(*node));
        let missed = Missed::any(writes, |(node, _, value)| {
            self.missed_value(symbol, value, path, (at, when(*node)), steps)
        });
        let stores = stores.iter().filter(|own| is_alive(own.node));
        let missed =
            missed.or(|| Missed::any(stores, |own| self.missed_store(own, path, at, steps)));
        match renewed {
            Some(_) => missed,
            None => missed.or(|| self.missed_start(symbol, path, at, steps)),
        }
    }

    fn missed_value(
        &self,
        symbol: SymbolId,
        value: &Expression<'a>,
        path: &[Step],
        (at, before): (At, At),
        steps: usize,
    ) -> Missed {
        let parts = match value.get_inner_expression() {
            _ if self.symbol(value) == Some(symbol) => {
                return self.missed_sources_before(symbol, path, before, steps);
            }
            Expression::LogicalExpression(own) if own.operator != LogicalOperator::And => {
                [&own.left, &own.right]
            }
            Expression::ConditionalExpression(own) => [&own.consequent, &own.alternate],
            _ => return self.missed(value, path, at, steps),
        };
        Missed::any(parts, |own| {
            self.missed_value(symbol, own, path, (at, before), steps)
        })
    }

    fn missed_sources_before(
        &self,
        symbol: SymbolId,
        path: &[Step],
        at: At,
        steps: usize,
    ) -> Missed {
        let place = ((self.file, symbol), path.to_vec());
        self.search.seen.borrow_mut().remove(&place);
        self.missed_sources(symbol, path, at, steps)
    }

    fn missed_start(&self, symbol: SymbolId, path: &[Step], at: At, steps: usize) -> Missed {
        let nodes = self.semantic().nodes();
        let declared = self.semantic().scoping().symbol_declaration(symbol);
        let is_outside = self.project.files[self.file].imports.contains_key(&symbol)
            || self.function_around(declared).is_none();
        if is_outside {
            return match self.search.target.is_some() || is_function(nodes.kind(declared)) {
                true => Missed::No,
                false => Missed::Yes,
            };
        }
        let own_path = |pattern: &BindingPattern<'a>| {
            let (own, is_rest) = path_in(pattern, symbol)?;
            let is_new = is_rest && path.len() < 2;
            (!is_new).then(|| [own.as_slice(), path].concat())
        };
        match nodes.kind(declared) {
            AstKind::VariableDeclarator(declarator) => {
                let Some(path) = own_path(&declarator.id) else {
                    return Missed::No;
                };
                let outer = nodes.parent_kind(nodes.parent_id(declared));
                match (outer, &declarator.init) {
                    (_, Some(init)) => {
                        let missed = self.missed(init, &path, at, steps);
                        missed.or(|| self.missed_beside((&declarator.id, init), &path, at))
                    }
                    (AstKind::ForOfStatement(statement), _) => {
                        self.missed(&statement.right, &after(Step::Any, &path), at, steps)
                    }
                    _ => Missed::No,
                }
            }
            AstKind::FormalParameter(parameter) => match own_path(&parameter.pattern) {
                Some(_) => self.missed_parameter(symbol, declared, path, at, steps),
                None => Missed::No,
            },
            _ => Missed::No,
        }
    }

    fn returned_keys(&self, source: &Source<'a>) -> Vec<Step> {
        let mut keys = Vec::new();
        for value in self.returned(source).iter() {
            let declared = self.symbol(value).and_then(|symbol| {
                match self.semantic().symbol_declaration(symbol).kind() {
                    AstKind::VariableDeclarator(own) => own.init.as_ref(),
                    _ => None,
                }
            });
            let value = declared.unwrap_or(value);
            if let Expression::ObjectExpression(object) = value.get_inner_expression() {
                keys.extend(object.properties.iter().filter_map(|own| match own {
                    ObjectPropertyKind::ObjectProperty(own) => Some(step(json::key(&own.key))),
                    _ => None,
                }));
            }
        }
        keys
    }

    fn missed_beside(
        &self,
        (pattern, init): (&BindingPattern<'a>, &Expression<'a>),
        path: &[Step],
        at: At,
    ) -> Missed {
        let init = match init.get_inner_expression() {
            Expression::AwaitExpression(own) => &own.argument,
            _ => init,
        };
        let Some(Part::Call(call)) = part(init) else {
            return Missed::No;
        };
        if self.search.target.is_some() || path.len() < 2 {
            return Missed::No;
        }
        let Some((other, source)) = self.called(&call.callee) else {
            return Missed::No;
        };
        let mut others = HashSet::new();
        for name in pattern.get_binding_identifiers() {
            let symbol = name.symbol_id();
            let Some((own, _)) = path_in(pattern, symbol) else {
                continue;
            };
            let keys: HashSet<_> = match own.first() {
                Some(key) => HashSet::from([key.clone()]),
                None => {
                    let uses = self.uses(symbol);
                    let keys = uses.reads.iter().filter_map(|own| own.first().cloned());
                    keys.chain(other.returned_keys(&source)).collect()
                }
            };
            for key in keys.iter().filter(|key| !is_like(key, &path[0])) {
                for (from, outer) in
                    (1..path.len()).flat_map(|from| (0..3).map(move |own| (from, own)))
                {
                    let beside = [
                        vec![key.clone()],
                        vec![Step::Any; outer],
                        path[from..].to_vec(),
                    ]
                    .concat();
                    if beside.len() > own.len()
                        && self.read_later(symbol, &beside[own.len()..], at) == Reading::Part
                    {
                        others.insert(beside);
                    }
                }
            }
        }
        if others.is_empty() {
            return Missed::No;
        }
        let nowhere = (usize::MAX, SymbolId::from_usize(0));
        let within = |target: (Name, Vec<Step>), path: &[Step]| {
            let search = Search {
                target: Some(target),
                ..Search::default()
            };
            let copies = Copies {
                search: &search,
                ..other
            };
            let missed = copies.missed_in_returns(&source, path, 0);
            (missed, search.seen.into_inner())
        };
        let (_, origins) = within((nowhere, Vec::new()), path);
        let is_shared = origins.into_iter().any(|origin| {
            let mut others = others.iter();
            others.any(|own| matches!(within(origin.clone(), own).0, Missed::Yes))
        });
        match is_shared {
            true => Missed::Yes,
            false => Missed::No,
        }
    }

    fn missed_parameter(
        &self,
        symbol: SymbolId,
        declared: NodeId,
        path: &[Step],
        at: At,
        steps: usize,
    ) -> Missed {
        let nodes = self.semantic().nodes();
        let given = Missed::Given(vec![(symbol, path.to_vec())]);
        let Some(function) = self.function_around(declared) else {
            return given;
        };
        let around = nodes.parent_id(self.unwrapped(function));
        let AstKind::CallExpression(call) = nodes.kind(around) else {
            return given;
        };
        let source = source_of(nodes.kind(function));
        let Some((index, own)) = source.and_then(|own| self.parameter_of(&own, symbol)) else {
            return given;
        };
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return match self.search.target {
                Some(_) => Missed::No,
                None => Missed::Yes,
            };
        };
        let method = callee.property.name.as_str();
        let is_item = VISITING.contains(&method) && index == 0
            || matches!(method, "reduce" | "reduceRight") && index == 1;
        if !is_item || self.is_replaced(around, &callee.object) {
            return Missed::No;
        }
        let path = [&[Step::Any], own.as_slice(), path].concat();
        let end = self.at_end(around);
        let at = if at.start > end.start { at } else { end };
        self.missed(&callee.object, &path, at, steps)
    }

    fn is_replaced(&self, node: NodeId, place: &Expression<'a>) -> bool {
        let nodes = self.semantic().nodes();
        let own = nodes.kind(node).span();
        for kind in nodes.ancestor_kinds(node) {
            match kind {
                AstKind::AssignmentExpression(assignment) => {
                    return assignment.right.span().contains_inclusive(own)
                        && assignment.operator == AssignmentOperator::Assign
                        && self.text(assignment.left.span()) == self.text(place.span());
                }
                AstKind::ExpressionStatement(_) | AstKind::VariableDeclarator(_) => return false,
                kind if is_function(kind) => return false,
                _ => {}
            }
        }
        false
    }

    fn is_repeated(&self, node: NodeId) -> bool {
        let nodes = self.semantic().nodes();
        match nodes.kind(node) {
            kind if is_function(kind) => {
                matches!(nodes.parent_kind(self.unwrapped(node)), AstKind::CallExpression(call)
                if method_of(call).is_some_and(|method| {
                    VISITING.contains(&method) || method.starts_with("reduce")
                }))
            }
            kind => is_loop(kind),
        }
    }

    pub fn repeats(&self, node: NodeId, at: At) -> bool {
        let nodes = self.semantic().nodes();
        nodes.ancestor_ids(node).any(|id| {
            let span = nodes.kind(id).span();
            span.start <= at.start && at.end <= span.end && self.is_repeated(id)
        })
    }

    fn read_later(&self, symbol: SymbolId, path: &[Step], at: At) -> Reading {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.scoping().symbol_declaration(symbol);
        let declared = nodes.kind(declared).span();
        let mut start = at.end;
        for id in nodes.ancestor_ids(at.node) {
            let own = nodes.kind(id).span();
            if own.contains_inclusive(declared) {
                break;
            }
            if self.is_repeated(id) {
                start = own.start;
            }
        }
        let references = semantic.symbol_references(symbol);
        let is_compared = |own: &(u32, NodeId)| {
            own.0 < at.end
                && matches!(nodes.parent_kind(own.1), AstKind::BinaryExpression(own)
                    if own.operator.is_equality())
        };
        let mut references: Vec<_> = references
            .map(|own| match own.is_write() {
                true => (nodes.parent_kind(own.node_id()).span().end, own.node_id()),
                false => (semantic.reference_span(own).start, own.node_id()),
            })
            .filter(|own| own.0 >= start && !is_compared(own))
            .collect();
        references.sort_unstable();
        for (_, node) in references {
            match self.reading(symbol, node, path) {
                Reading::Nothing => {}
                own => return own,
            }
        }
        Reading::Nothing
    }

    fn reading(&self, symbol: SymbolId, reference: NodeId, path: &[Step]) -> Reading {
        let nodes = self.semantic().nodes();
        let mut node = reference;
        let mut left = path;
        loop {
            node = self.unwrapped(node);
            let own = nodes.kind(node).span();
            let parent = nodes.parent_id(node);
            let key = match nodes.kind(parent) {
                AstKind::StaticMemberExpression(member) => {
                    match nodes.parent_kind(self.unwrapped(parent)) {
                        AstKind::CallExpression(call)
                            if call.callee.span().contains_inclusive(member.span) =>
                        {
                            return Reading::Part;
                        }
                        _ => step(Some(member.property.name.to_string())),
                    }
                }
                AstKind::ComputedMemberExpression(member) if member.object.span() == own => {
                    step(literal_key(&member.expression))
                }
                AstKind::AssignmentExpression(assignment) if assignment.left.span() == own => {
                    let statement = nodes.parent_id(parent);
                    let is_certain = assignment.operator == AssignmentOperator::Assign
                        && matches!(nodes.kind(statement), AstKind::ExpressionStatement(_))
                        && matches!(nodes.parent_kind(statement), AstKind::FunctionBody(_));
                    return match is_certain {
                        true => Reading::Replaces,
                        false => Reading::Nothing,
                    };
                }
                AstKind::SpreadElement(_) => {
                    let AstKind::ObjectExpression(object) = nodes.parent_kind(parent) else {
                        return Reading::Part;
                    };
                    let is_covered = object.properties.iter().any(|property| match property {
                        ObjectPropertyKind::ObjectProperty(property) => {
                            let key = step(json::key(&property.key));
                            property.span.start > own.start
                                && key != Step::Any
                                && left.first() == Some(&key)
                        }
                        _ => false,
                    });
                    return match is_covered {
                        true => Reading::Nothing,
                        false => Reading::Part,
                    };
                }
                AstKind::UnaryExpression(unary) => {
                    return match unary.operator {
                        UnaryOperator::Delete => Reading::Nothing,
                        _ if !left.is_empty() => Reading::Nothing,
                        _ => Reading::Part,
                    };
                }
                AstKind::IfStatement(_) if !left.is_empty() => return Reading::Nothing,
                _ => return Reading::Part,
            };
            let Some((next, rest)) = left.split_first() else {
                return Reading::Part;
            };
            let is_count = *next == Step::Any
                && matches!(&key, Step::Key(key)
                    if key == "length" || key == "size" && self.is_made(symbol, &["Map", "Set"]));
            if is_count || !is_like(next, &key) {
                return Reading::Nothing;
            }
            left = rest;
            node = parent;
        }
    }

    fn is_handed_back(&self, node: NodeId, steps: usize) -> bool {
        let nodes = self.semantic().nodes();
        if steps > MAX_STEPS {
            return false;
        }
        let of = |symbol: SymbolId| {
            let mut references = self.semantic().symbol_references(symbol);
            references.any(|own| self.is_handed_back(own.node_id(), steps + 1))
        };
        let mut node = node;
        loop {
            let parent = nodes.parent_id(node);
            match nodes.kind(parent) {
                AstKind::ReturnStatement(_) => return true,
                AstKind::ArrowFunctionExpression(_) => {
                    return !self.is_repeated(parent) || self.is_handed_back(parent, steps + 1);
                }
                AstKind::VariableDeclarator(own) => {
                    let names = own.id.get_binding_identifiers();
                    return names.iter().any(|own| of(own.symbol_id()));
                }
                AstKind::AssignmentExpression(own) => {
                    let place = match &own.left {
                        AssignmentTarget::StaticMemberExpression(member) => {
                            self.place(&member.object)
                        }
                        AssignmentTarget::ComputedMemberExpression(member) => {
                            self.place(&member.object)
                        }
                        _ => None,
                    };
                    return place.is_some_and(|(symbol, _)| of(symbol));
                }
                AstKind::ExpressionStatement(_) | AstKind::FunctionBody(_) => return false,
                _ => node = parent,
            }
        }
    }

    fn is_own_copy(&self, symbol: SymbolId) -> bool {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        if semantic.scoping().symbol_is_mutated(symbol) {
            return true;
        }
        let declared = semantic.scoping().symbol_declaration(symbol);
        let AstKind::VariableDeclarator(own) = nodes.kind(declared) else {
            return false;
        };
        let is_rest = path_in(&own.id, symbol).is_some_and(|(_, is_rest)| is_rest);
        is_rest || own.init.as_ref().is_some_and(|init| !self.is_place(init))
    }

    fn is_place(&self, expression: &Expression<'a>) -> bool {
        match part(expression) {
            Some(Part::Static(member)) => self.is_place(&member.object),
            Some(Part::Computed(member)) => self.is_place(&member.object),
            Some(Part::Call(call)) => match part(&call.callee) {
                Some(Part::Static(callee)) => {
                    matches!(
                        callee.property.name.as_str(),
                        "at" | "find" | "findLast" | "get"
                    ) && self.is_place(&callee.object)
                }
                _ => false,
            },
            None => self.symbol(expression).is_some(),
        }
    }

    fn sources_of(&self, symbol: SymbolId, sources: &mut Vec<SymbolId>) {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.scoping().symbol_declaration(symbol);
        let mut values = Vec::new();
        match nodes.kind(declared) {
            AstKind::VariableDeclarator(own) => match &own.init {
                Some(init) => values.push((declared, init.span())),
                None => {
                    let outer = nodes.parent_id(nodes.parent_id(declared));
                    if let AstKind::ForOfStatement(own) = nodes.kind(outer) {
                        values.push((outer, own.right.span()));
                    }
                }
            },
            AstKind::FormalParameter(_) => {
                let around = self.function_around(declared);
                let around = around.map(|own| nodes.parent_id(self.unwrapped(own)));
                if let Some(around) = around
                    && let AstKind::CallExpression(call) = nodes.kind(around)
                {
                    values.push((around, call.callee.span()));
                }
            }
            _ => {}
        }
        for reference in semantic.symbol_references(symbol) {
            let node = nodes.parent_id(reference.node_id());
            if reference.is_write()
                && let AstKind::AssignmentExpression(own) = nodes.kind(node)
            {
                values.push((node, own.right.span()));
            }
        }
        for (node, span) in values {
            for node in nodes.iter().skip(node.index()) {
                if node.kind().span().start >= span.end {
                    break;
                }
                let AstKind::IdentifierReference(name) = node.kind() else {
                    continue;
                };
                let name = semantic.scoping().get_reference(name.reference_id());
                if let Some(source) = name.symbol_id()
                    && span.contains_inclusive(node.kind().span())
                    && self
                        .function_around(semantic.scoping().symbol_declaration(source))
                        .is_some()
                    && !sources.contains(&source)
                {
                    sources.push(source);
                    self.sources_of(source, sources);
                }
            }
        }
    }

    fn is_stale(&self, symbol: SymbolId, is_moved: impl Fn(SymbolId) -> bool) -> bool {
        let declared = self.semantic().scoping().symbol_declaration(symbol);
        let declared = self.at(declared).end;
        let mut sources = vec![symbol];
        self.sources_of(symbol, &mut sources);
        let mut sources = sources[1..].iter().filter(|own| !is_moved(**own));
        sources.any(|source| {
            let uses = self.uses(*source);
            let mut changes = uses.changes.iter().filter(|own| {
                own.at.start >= declared && !own.through.contains(&(self.file, symbol))
            });
            changes.any(|change| {
                let own = (0..change.path.len()).flat_map(|at| {
                    let path = &change.path[at..];
                    (0..3).map(move |outer| [&vec![Step::Any; outer], path].concat())
                });
                own.into_iter().any(|own| {
                    let search = Search {
                        target: Some(((self.file, *source), change.path.clone())),
                        ..Search::default()
                    };
                    let copies = Copies {
                        search: &search,
                        ..*self
                    };
                    self.read_later(symbol, &own, change.at) == Reading::Part
                        && matches!(
                            copies.missed_sources(symbol, &own, change.at, 0),
                            Missed::Yes
                        )
                })
            })
        })
    }

    fn is_known(&self, expression: &Expression<'a>) -> bool {
        match expression.get_inner_expression() {
            Expression::LogicalExpression(own) => {
                self.is_known(&own.left) && self.is_known(&own.right)
            }
            Expression::ConditionalExpression(own) => {
                self.is_known(&own.consequent) && self.is_known(&own.alternate)
            }
            Expression::ArrayExpression(_) | Expression::ObjectExpression(_) => true,
            own => json::literal(own).is_some() || self.is_place(own),
        }
    }

    fn losses(&self, source: &Source<'a>) -> Vec<Given> {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let mut losses = Vec::new();
        let mut note = |missed: Missed| {
            if let Missed::Given(given) = missed {
                losses.extend(given.into_iter().filter_map(|(symbol, path)| {
                    let (index, own) = self.parameter_of(source, symbol)?;
                    Some((index, [own, path].concat()))
                }));
            }
        };
        for symbol in semantic.scoping().symbol_ids() {
            let declared = nodes.kind(semantic.scoping().symbol_declaration(symbol));
            if source.span.contains_inclusive(declared.span())
                && declared.span() != source.span
                && self.is_own_copy(symbol)
            {
                for change in &self.uses(symbol).changes {
                    note(lost_by(self.project, self.file, symbol, change));
                }
            }
        }
        for node in nodes.iter() {
            if let AstKind::CallExpression(call) = node.kind()
                && source.span.contains_inclusive(call.span)
            {
                note(self.lost_by_call(node.id(), call));
            }
        }
        losses
    }

    fn lost_by_call(&self, node: NodeId, call: &CallExpression<'a>) -> Missed {
        let at = self.at(node);
        let end = At {
            start: at.end,
            ..at
        };
        if let Some((other, source)) = self.called(&call.callee) {
            let losses = losses_of(self.project, other.file, &source);
            return Missed::any(losses.iter(), |(index, path)| {
                match argument(call, *index) {
                    Some(own) if !self.is_replaced(node, own) => self.missed(own, path, end, 0),
                    _ => Missed::No,
                }
            });
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Missed::No;
        };
        let method = callee.property.name.as_str();
        let Some((other, source)) = argument(call, 0).and_then(|own| self.called(own)) else {
            return Missed::No;
        };
        if !VISITING.contains(&method) || self.is_replaced(node, &callee.object) {
            return Missed::No;
        }
        let losses = losses_of(self.project, other.file, &source);
        Missed::any(losses.iter(), |(index, path)| match index {
            0 => self.missed(&callee.object, &after(Step::Any, path), end, 0),
            _ => Missed::No,
        })
    }
}

fn lost_by<'a>(project: &Project<'a>, file: FileId, symbol: SymbolId, change: &Change) -> Missed {
    let search = Search {
        changed: Some(((file, symbol), change.path.clone())),
        through: change.through.clone(),
        ..Search::default()
    };
    let copies = Copies::new(project, file, &search);
    copies.missed_sources(symbol, &change.path, change.at, 0)
}

fn losses_of<'a>(project: &Project<'a>, file: FileId, source: &Source<'a>) -> Rc<Vec<Given>> {
    let place = (file, source.span.start);
    if let Some(known) = project.losses.borrow().get(&place) {
        return known.clone();
    }
    project.losses.borrow_mut().insert(place, Rc::default());
    let search = Search::default();
    let copies = Copies::new(project, file, &search);
    let losses = Rc::new(copies.losses(source));
    project.losses.borrow_mut().insert(place, losses.clone());
    losses
}

impl<'a> Translator<'_, 'a> {
    pub fn is_fresh_part(&self, symbol: SymbolId) -> bool {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let AstKind::VariableDeclarator(own) = copies.semantic().symbol_declaration(symbol).kind()
        else {
            return false;
        };
        !own.id.is_binding_identifier()
            && self.is_changed(symbol)
            && own.init.as_ref().is_some_and(|init| !copies.is_place(init))
    }

    pub fn check_replaced(&self, symbol: SymbolId, init: &Expression<'a>) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        match copies.is_known(init) {
            true => self.check_bound(symbol),
            false => stop(KEPT),
        }
    }

    pub fn check_copy(&self, symbol: SymbolId) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        if copies.is_stale(symbol, |own| self.is_moved(own)) {
            let name = copies.semantic().scoping().symbol_name(symbol);
            return stop(format!("reads `{name}` after it changed"));
        }
        let is_handed_back = || {
            let mut references = copies.semantic().symbol_references(symbol);
            references.any(|own| copies.is_handed_back(own.node_id(), 0))
        };
        for change in &copies.uses(symbol).changes {
            let missed = lost_by(self.project, self.file, symbol, change);
            self.stop_if(&copies, missed, is_handed_back)?;
        }
        Ok(())
    }

    pub fn check_bound(&self, symbol: SymbolId) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let missed = Missed::any(&copies.uses(symbol).changes, |own| {
            copies.missed_holders(symbol, &own.path, own.at, 0)
        });
        match missed {
            Missed::Yes => stop(KEPT),
            _ => self.check_copy(symbol),
        }
    }

    pub fn check_given(&self, call: &CallExpression<'a>) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let node = call.node_id();
        let missed = copies.lost_by_call(node, call);
        self.stop_if(&copies, missed, || copies.is_handed_back(node, 0))
    }

    pub fn check_parts(&self, parts: &[&Expression<'a>]) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let end = parts.last().map_or(0, |own| own.span().end);
        for (at, value) in parts.iter().enumerate() {
            let is_plain = |own: &&Expression<'a>| {
                matches!(own.get_inner_expression(), Expression::Identifier(_))
                    || json::literal(own).is_some()
            };
            if parts[at + 1..].iter().all(is_plain) {
                break;
            }
            let start = value.span().end;
            if let Some((symbol, path)) = copies.place(value)
                && copies.uses(symbol).changes.iter().any(|own| {
                    let is_later = start <= own.at.start && own.at.end <= end;
                    is_later && path.len() < own.path.len() && starts_like(&own.path, &path)
                })
            {
                return stop(KEPT);
            }
        }
        Ok(())
    }

    pub fn check_returned(&self, call: &CallExpression<'a>) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let semantic = copies.semantic();
        let nodes = semantic.nodes();
        let node = copies.unwrapped(call.node_id());
        let is_read_at_once = matches!(
            nodes.parent_kind(node),
            AstKind::ComputedMemberExpression(_)
                | AstKind::ExpressionStatement(_)
                | AstKind::StaticMemberExpression(_)
        );
        let Some(symbol) = copies.symbol(&call.callee).filter(|_| !is_read_at_once) else {
            return Ok(());
        };
        let Some(source) = function_of(self.project, self.file, symbol) else {
            return Ok(());
        };
        let is_repeated = semantic.symbol_references(symbol).count() > 1
            || nodes.ancestor_ids(node).any(|own| copies.is_repeated(own));
        let is_inside = |span: Span| source.span.contains_inclusive(span);
        let is_shared = |value: &&Expression<'a>| {
            copies.place(value).is_some_and(|(own, path)| {
                let declared = semantic.scoping().symbol_declaration(own);
                !is_inside(nodes.kind(declared).span())
                    && copies.function_around(declared).is_some()
                    && copies.uses(own).changes.iter().any(|change| {
                        is_inside(nodes.kind(change.at.node).span())
                            && path.len() < change.path.len()
                            && starts_like(&change.path, &path)
                    })
            })
        };
        match is_repeated && copies.returned(&source).iter().any(is_shared) {
            true => stop(KEPT),
            false => Ok(()),
        }
    }

    fn stop_if(
        &self,
        copies: &Copies<'_, '_, 'a>,
        missed: Missed,
        is_handed_back: impl Fn() -> bool,
    ) -> Result<()> {
        let is_lost = match missed {
            Missed::No => false,
            Missed::Yes => true,
            Missed::Given(given) => {
                let is_first = given.iter().any(|(symbol, _)| {
                    let declared = copies.semantic().scoping().symbol_declaration(*symbol);
                    let function = copies.function_around(declared);
                    function.is_some_and(|own| copies.function_around(own).is_none())
                });
                self.is_entry && is_first && !is_handed_back()
            }
        };
        match is_lost {
            true => stop(KEPT),
            false => Ok(()),
        }
    }
}
