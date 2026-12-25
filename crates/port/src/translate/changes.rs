use std::collections::HashSet;

use oxc::{
    ast::{
        AstKind,
        ast::{
            AssignmentExpression, AssignmentTarget, BindingIdentifier, Expression,
            SimpleAssignmentTarget,
        },
    },
    semantic::SymbolId,
    span::{GetSpan, Span},
    syntax::operator::{AssignmentOperator, UnaryOperator},
};
use serde_json::Value;

use super::{
    Capture, Kind, Local, OUTER_JOB, Part, Result, Stop, Term, Translator, mentions, part, stop,
    texts::date_value,
    values::{bare, constant_value},
};
use crate::rust::quote;

const CHANGING_METHODS: &[&str] = &["push"];
const COPYING_METHODS: &[&str] = &[
    "concat", "entries", "filter", "flat", "flatMap", "from", "keys", "map", "parse", "slice",
    "split", "values",
];

enum Target {
    Field(Term, Vec<String>),
    Property(Term, Vec<String>),
    Variable(String),
}

pub fn is_field_data(term: &Term) -> bool {
    matches!(term.kind, Kind::Object | Kind::Optional)
        && matches!(term.code.as_str(), "args.data" | "args.sibling_data")
}

impl<'a> Translator<'_, 'a> {
    pub fn is_changed(&self, symbol: SymbolId) -> bool {
        !self.changes_of(symbol).is_empty()
    }

    fn changes_of(&self, symbol: SymbolId) -> Vec<u32> {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut changes = Vec::new();
        for reference in semantic.symbol_references(symbol) {
            let mut node = reference.node_id();
            let is_change = loop {
                let parent = nodes.parent_id(node);
                if parent == node {
                    break false;
                }
                match nodes.kind(parent) {
                    AstKind::StaticMemberExpression(member)
                        if CHANGING_METHODS.contains(&member.property.name.as_str())
                            && matches!(nodes.parent_kind(parent), AstKind::CallExpression(_)) =>
                    {
                        break true;
                    }
                    AstKind::ComputedMemberExpression(member)
                        if member.span.start != nodes.kind(node).span().start =>
                    {
                        break false;
                    }
                    AstKind::StaticMemberExpression(_)
                    | AstKind::ComputedMemberExpression(_)
                    | AstKind::TSAsExpression(_)
                    | AstKind::TSNonNullExpression(_)
                    | AstKind::ParenthesizedExpression(_) => {}
                    AstKind::AssignmentExpression(assignment) => {
                        break matches!(
                            assignment.left,
                            AssignmentTarget::StaticMemberExpression(_)
                                | AssignmentTarget::ComputedMemberExpression(_)
                        ) && nodes.kind(node).span().start == assignment.span.start;
                    }
                    AstKind::UpdateExpression(_) => break true,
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

    pub fn is_changed_for_later(&self, symbol: SymbolId, task: Span) -> bool {
        let is_inside = |at: u32| (task.start..task.end).contains(&at);
        let semantic = &self.project.files[self.file].semantic;
        self.changes_of(symbol).into_iter().any(is_inside)
            && (self.is_in_loop
                || semantic
                    .symbol_references(symbol)
                    .any(|reference| semantic.reference_span(reference).start >= task.end))
    }

    fn is_stored_before(&self, symbol: SymbolId, change: u32) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        semantic.symbol_references(symbol).any(|reference| {
            let mut node = reference.node_id();
            let own = nodes.kind(node).span();
            loop {
                let parent = nodes.parent_id(node);
                match nodes.kind(parent) {
                    AstKind::ObjectProperty(_)
                    | AstKind::ObjectExpression(_)
                    | AstKind::ArrayExpression(_)
                    | AstKind::ConditionalExpression(_)
                    | AstKind::LogicalExpression(_)
                    | AstKind::TSAsExpression(_)
                    | AstKind::ParenthesizedExpression(_) => node = parent,
                    AstKind::AssignmentExpression(assignment) => {
                        return assignment.right.span().start <= own.start && own.start < change;
                    }
                    AstKind::VariableDeclarator(_) => return own.start < change,
                    AstKind::CallExpression(call) => {
                        return matches!(part(&call.callee), Some(Part::Static(callee))
                            if CHANGING_METHODS.contains(&callee.property.name.as_str()))
                            && call.callee.span().end <= own.start
                            && own.start < change;
                    }
                    _ => return false,
                }
            }
        })
    }

    fn is_new(&self, value: &Expression<'a>) -> bool {
        match value.get_inner_expression() {
            Expression::Identifier(_)
            | Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_) => false,
            Expression::ConditionalExpression(conditional) => {
                self.is_new(&conditional.consequent) && self.is_new(&conditional.alternate)
            }
            Expression::LogicalExpression(logical) => {
                self.is_new(&logical.left) && self.is_new(&logical.right)
            }
            Expression::CallExpression(_) | Expression::ChainExpression(_) => match part(value) {
                Some(Part::Call(call)) => match part(&call.callee) {
                    Some(Part::Static(callee)) => {
                        COPYING_METHODS.contains(&callee.property.name.as_str())
                    }
                    _ => self.snippet(&call.callee) == "`structuredClone`",
                },
                _ => false,
            },
            _ => true,
        }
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
        let term = match init {
            Some(init) => self.value(init)?,
            None => Term::undefined(),
        };
        if !is_reassigned && term.is_place && term.kind == Kind::Document {
            self.locals.insert(symbol, Local::Term(term));
            return Ok(());
        }
        let changes = self.changes_of(symbol);
        if !changes.is_empty() && init.is_some_and(|init| !self.is_new(init)) {
            return stop("changes a value that is also kept elsewhere");
        }
        if changes
            .iter()
            .any(|change| self.is_stored_before(symbol, *change))
        {
            return stop("changes a value after it was stored");
        }
        let name = self.name(identifier.name.as_str());
        let is_document = term.kind == Kind::Document || term.constant.is_object();
        let term = if is_document && !is_reassigned {
            let code = self.document(&term)?;
            lines.push(format!("let {name} = {code};"));
            Term::place(name, Kind::Document)
        } else {
            let code = match term.kind {
                Kind::Undefined => "None".into(),
                Kind::Constant => format!("Some({})", constant_value(&term.constant)),
                _ => self.json_option(&term, true)?,
            };
            lines.push(format!("let {name}: Option<Value> = {code};"));
            self.variables.insert(name.clone());
            Term::place(name, Kind::Owned)
        };
        self.locals.insert(symbol, Local::Term(term));
        Ok(())
    }

    pub fn capture(&mut self, symbol: SymbolId, term: Term) -> Result<Term> {
        if matches!(term.kind, Kind::Constant | Kind::Undefined | Kind::Data) {
            return Ok(term);
        }
        if term.code.starts_with(OUTER_JOB) {
            return Ok(self.at_present(term));
        }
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
        let Some(root) = root.filter(|root| !matches!(*root, "args" | "")) else {
            return stop("uses a value of the function around it");
        };
        if self.variables.contains(root) {
            return stop("changes a variable of the function around it");
        }
        let is_copied = matches!(term.kind, Kind::Bool | Kind::Integer | Kind::Number)
            && root.len() == term.code.len();
        let name = root.rsplit('.').next().unwrap_or(root).to_string();
        let code = format!("{name}{}", &term.code[root.len()..]);
        let taken = &mut self.captures.get_or_insert_default().taken;
        match taken.get(&name) {
            Some(capture) if capture.code != root => {
                return stop("uses two values with one name of the function around it");
            }
            Some(_) => {}
            None if self.names.contains(&name) => {
                return stop("uses two values with one name of the function around it");
            }
            None => {
                let code = root.to_string();
                self.names.insert(name.clone());
                taken.insert(
                    name,
                    Capture {
                        code,
                        is_copied,
                        symbol,
                    },
                );
            }
        }
        Ok(Term { code, ..term })
    }

    fn target(&mut self, expression: &Expression<'a>, path: Vec<String>) -> Result<Target> {
        let term = self.value(expression);
        if let Ok(term) = &term
            && term.is_place
        {
            if term.code == OUTER_JOB {
                return Err(Stop::OwnsJob);
            }
            if is_field_data(term) && !path.is_empty() {
                return Ok(Target::Field(term.clone(), path));
            }
            if term.kind == Kind::Document
                || (term.kind == Kind::Owned && self.variables.contains(&term.code))
                || (term.kind == Kind::Context && path.len() == 1)
            {
                return Ok(match path.is_empty() {
                    true => Target::Variable(term.code.clone()),
                    false => Target::Property(term.clone(), path),
                });
            }
        }
        let (object, key) = match part(expression) {
            Some(Part::Static(member)) => (&member.object, quote(member.property.name.as_str())),
            Some(Part::Computed(member)) => (&member.object, self.key(&member.expression)?),
            _ => {
                term?;
                return stop(format!("sets a property of {}", self.snippet(expression)));
            }
        };
        let mut path = path;
        path.insert(0, key);
        self.target(object, path)
    }

    fn key(&mut self, expression: &Expression<'a>) -> Result<String> {
        let key = self.value(expression)?;
        Ok(match &key.constant {
            Value::String(key) => quote(key),
            Value::Number(index) => quote(&index.to_string()),
            _ => format!("&{}", self.text(&key)?),
        })
    }

    pub fn append(&mut self, list: &Expression<'a>, item: &Expression<'a>) -> Result<String> {
        let item = self.value(item)?;
        let item = self.by_reference(&item)?;
        match self.target(list, Vec::new())? {
            Target::Variable(name) => {
                self.changed.insert(name.clone());
                Ok(format!("{name}.append({item});"))
            }
            Target::Field(..) => stop("adds to a list of the document"),
            Target::Property(object, _) if object.kind == Kind::Context => {
                stop("adds to a list of the context")
            }
            Target::Property(object, path) => {
                self.change(&object.code)?;
                Ok(format!(
                    "{}.append_at(&[{}], {item});",
                    object.code,
                    path.join(", ")
                ))
            }
        }
    }

    pub fn assignment(&mut self, assignment: &AssignmentExpression<'a>) -> Result<String> {
        if let AssignmentTarget::StaticMemberExpression(member) = &assignment.left
            && member.property.name == "responseHeaders"
            && let Ok(req) = self.value(&member.object)
            && req.kind == Kind::Request
        {
            return self.response_headers(&req, &assignment.right);
        }
        let target = match &assignment.left {
            AssignmentTarget::AssignmentTargetIdentifier(name) => {
                Target::Variable(self.identifier(name)?.code)
            }
            AssignmentTarget::StaticMemberExpression(member) => {
                self.target(&member.object, vec![quote(member.property.name.as_str())])?
            }
            AssignmentTarget::ComputedMemberExpression(member) => {
                let key = self.key(&member.expression)?;
                self.target(&member.object, vec![key])?
            }
            target => return stop(format!("sets {}", self.snippet(target))),
        };
        let own = match (&target, assignment.operator) {
            (_, AssignmentOperator::Assign) => None,
            (Target::Variable(name), _) => Some(Term::place(&**name, Kind::Owned)),
            (Target::Field(object, path), _) if self.filled.contains(&place(object, &path[0])) => {
                return stop(format!("reads {} after it changed", path[0]));
            }
            (Target::Field(object, path) | Target::Property(object, path), _) => Some(Term {
                is_place: true,
                ..Term::new(
                    path.iter().fold(object.code.clone(), |code, key| {
                        format!("{code}.prop({key})")
                    }),
                    Kind::Json,
                )
            }),
        };
        let value = self.value(&assignment.right)?;
        let value = match own {
            None => value,
            Some(own) => self.combined(assignment.operator, own, value)?,
        };
        self.set(target, value)
    }

    pub fn step(&mut self, target: &SimpleAssignmentTarget<'a>, by: i64) -> Result<String> {
        let SimpleAssignmentTarget::AssignmentTargetIdentifier(name) = target else {
            return stop(format!("changes {}", self.snippet(target)));
        };
        let name = self.identifier(name)?.code;
        self.set(
            Target::Variable(name.clone()),
            Term::new(format!("add(&{name}, {by})"), Kind::Item),
        )
    }

    fn combined(&mut self, operator: AssignmentOperator, own: Term, value: Term) -> Result<Term> {
        use AssignmentOperator::{
            Addition, Division, LogicalAnd, LogicalNullish, LogicalOr, Multiplication, Subtraction,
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
            LogicalOr | LogicalAnd | LogicalNullish => {
                let method = match operator {
                    LogicalOr => "truthy_or",
                    LogicalAnd => "truthy_and",
                    _ => "defined_or",
                };
                let value = self.by_reference(&value)?;
                Ok(Term::new(
                    format!("{}.{method}({value})", own.code),
                    Kind::Owned,
                ))
            }
            _ => stop("changes a value with an unusual operator"),
        }
    }

    fn set(&mut self, target: Target, value: Term) -> Result<String> {
        let (object, path) = match target {
            Target::Variable(name) => {
                if !self.variables.contains(&name) {
                    return stop(format!("changes the variable `{name}`"));
                }
                let code = self.json_option(&value, false)?;
                self.changed.insert(name.clone());
                for local in self.locals.values_mut() {
                    if matches!(local, Local::Term(term) if term.code != name && mentions(&term.code, &name))
                    {
                        *local = Local::Unavailable(format!("reads `{name}` after it changed"));
                    }
                }
                return Ok(format!("{name} = {code};"));
            }
            Target::Field(object, path) => return self.fill(&object, &path, Some(value)),
            Target::Property(object, path) => (object, path),
        };
        let root = object.code.clone();
        if object.kind != Kind::Context {
            self.change(&root)?;
        }
        if let [key] = path.as_slice() {
            self.forget(&format!("{root}.prop({key})"), key);
        }
        let assign = |value: &str| match path.as_slice() {
            [key] => format!("{root}.assign({key}, {value});"),
            path => format!("{root}.assign_at(&[{}], {value});", path.join(", ")),
        };
        if object.kind == Kind::Context || !mentions(&value.code, &root) {
            let value = self.by_reference(&value)?;
            return Ok(assign(&value));
        }
        let code = match value.kind {
            Kind::Json | Kind::Document => self.json_option(&value, false)?,
            _ => self.by_reference(&value)?,
        };
        let name = self.name("value");
        self.names.remove(&name);
        Ok(format!("let {name} = {code};\n{}", assign(&name)))
    }

    pub fn fill(&mut self, object: &Term, path: &[String], value: Option<Term>) -> Result<String> {
        if !self.mode.fills_output {
            let name = match object.code.as_str() {
                "args.data" => "data",
                _ => "siblingData",
            };
            return Err(Stop::Fills(name.into()));
        }
        if self.is_in_loop {
            return stop("changes the document inside of a loop");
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

    pub fn change(&mut self, root: &str) -> Result<()> {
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

    fn forget(&mut self, code: &str, key: &str) {
        for local in self.locals.values_mut() {
            if matches!(local, Local::Term(term) if term.code.contains(code)) {
                *local = Local::Unavailable(format!("reads {key} after it changed"));
            }
        }
    }

    pub fn outer_symbols(&self) -> HashSet<SymbolId> {
        self.locals.keys().copied().collect()
    }
}

fn place(object: &Term, key: &str) -> String {
    format!("{}.{}", object.code, key.trim_matches('"'))
}
