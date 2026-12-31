use oxc::{
    ast::ast::{
        ArrayExpressionElement, BindingIdentifier, BindingPattern, CallExpression, Expression,
        ForInStatement, ForOfStatement, ForStatement, ForStatementInit, ForStatementLeft,
        LabelIdentifier, LabeledStatement, SimpleAssignmentTarget, Statement, SwitchStatement,
        UpdateOperator,
    },
    span::GetSpan,
    syntax::operator::{AssignmentOperator, BinaryOperator},
};

use super::{
    Body, CONSTANT, Jumps, Kind, Local, Part, Result, Source, Stop, Term, Translator,
    changes::{Target, is_storing_in},
    collections::has_pairs,
    conditions::Condition,
    copies::KEPT,
    ends, is_whole, mentions,
    operations::{DOCS, RESULT, TOTAL, changeable},
    outputs::Output,
    part, passed, source_of,
    statements::branch,
    stop,
    stores::has_place,
    texts::{calculated, has_words},
    values::bare,
    waits,
    waits::WAITS_IN_CALLBACK,
};
use crate::{
    json,
    rust::{quote, snake},
};

const COUNTS_LEFT: &str = "counts the items of a filtered list while it changes them";
const GROWN: &str = "changes a list while it loops over it";
const UNUSUAL_COUNT: &str = "counts in an unusual way";

pub const NOTHING: &str = "\u{5}nothing";
pub const CONTINUE_EACH: &str = "continue '\0;";
const CHANGES: &[&str] = &[
    "add_item",
    "append",
    "as_mut",
    "assign",
    "clear_items",
    "delete_item",
    "place_at",
    "rearrange",
    "shift_remove",
    "splice",
    "take_first",
    "take_last",
];

pub fn is_changed_in(body: &str, root: &str) -> bool {
    let root = &changeable(root);
    CHANGES
        .iter()
        .any(|method| has_place(body, &format!("{root}.{method}")))
        || has_place(body, &format!("{root} = "))
}

const SHRINKS: [&str; 3] = ["splice", "take_first", "take_last"];

fn calls_any(code: &str, target: &Target, methods: &[&str]) -> bool {
    let mut calls = methods.iter().filter_map(|own| target.call(own, "\0"));
    calls.any(|call| code.contains(call.trim_end_matches("\0)")))
}

#[derive(Clone, Copy, PartialEq)]
enum PartKind {
    Entries,
    Items,
    Pairs,
    Values,
}

struct Parts<'e, 'a> {
    list: &'e Expression<'a>,
    kind: PartKind,
    is_map: bool,
    tests: Vec<&'e Expression<'a>>,
}

type Pattern<'e, 'a> = Option<&'e BindingPattern<'a>>;

impl<'a> Parts<'_, 'a> {
    fn named<'p>(
        &self,
        parameters: &[&'p BindingPattern<'a>],
    ) -> (Pattern<'p, 'a>, Pattern<'p, 'a>, Pattern<'p, 'a>) {
        let [first, second] = [0, 1].map(|at| parameters.get(at).copied());
        match (self.kind, first) {
            (PartKind::Pairs, _) => (first, second, None),
            (PartKind::Entries, Some(BindingPattern::ArrayPattern(pair))) => {
                let mut parts = pair.elements.iter().map(|own| own.as_binding_pattern());
                let key = parts.next().flatten();
                (parts.next().flatten(), key, second)
            }
            (PartKind::Entries, _) => (None, None, None),
            _ => (first, None, second),
        }
    }
}

pub fn breaks(statement: &Statement<'_>, is_own: bool) -> bool {
    let any = |own: &[Statement<'_>]| own.iter().any(|own| breaks(own, is_own));
    match statement {
        Statement::BreakStatement(own) => is_own || own.label.is_some(),
        Statement::BlockStatement(own) => any(&own.body),
        Statement::IfStatement(own) => {
            let other = own.alternate.as_ref();
            breaks(&own.consequent, is_own) || other.is_some_and(|other| breaks(other, is_own))
        }
        Statement::LabeledStatement(own) => breaks(&own.body, is_own),
        Statement::TryStatement(own) => {
            let blocks = [
                own.handler.as_ref().map(|own| &own.body),
                own.finalizer.as_ref(),
            ];
            let mut blocks = blocks.into_iter().flatten();
            any(&own.block.body) || blocks.any(|own| any(&own.body))
        }
        Statement::DoWhileStatement(own) => breaks(&own.body, false),
        Statement::ForInStatement(own) => breaks(&own.body, false),
        Statement::ForOfStatement(own) => breaks(&own.body, false),
        Statement::ForStatement(own) => breaks(&own.body, false),
        Statement::WhileStatement(own) => breaks(&own.body, false),
        Statement::SwitchStatement(own) => {
            let mut steps = own.cases.iter().flat_map(|case| &case.consequent);
            steps.any(|own| breaks(own, false))
        }
        _ => false,
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn function_at(&self, expression: &Expression<'a>) -> Option<Source<'a>> {
        let node = match expression.get_inner_expression() {
            Expression::ArrowFunctionExpression(arrow) => arrow.node_id(),
            Expression::FunctionExpression(function) => function.node_id(),
            own => {
                return match self.local_of(own) {
                    Some(Local::Function(source)) => Some(*source),
                    _ => None,
                };
            }
        };
        let nodes = self.project.files[self.file].semantic.nodes();
        source_of(nodes.kind(node))
    }

    pub fn looped(
        &mut self,
        statements: &'a [Statement<'a>],
        output: Option<Output>,
    ) -> Result<String> {
        self.inside_loop(|own| own.statements(statements, output, None))
    }

    pub fn inside_loop(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let filled = self.filled.clone();
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, true);
        let jumps = self.jumps.in_loop();
        let jumps = std::mem::replace(&mut self.jumps, jumps);
        let body = work(self);
        self.is_in_loop = is_in_loop;
        self.jumps = jumps;
        let body = body?;
        for place in self.filled.difference(&filled) {
            let (object, key) = place.rsplit_once('.').unwrap_or_default();
            let is_read = |code: &str| body.contains(&format!("{object}{code}"));
            let read = format!(".prop({})", quote(key));
            if key.starts_with('&') || [read.as_str(), ")", ",", ";"].into_iter().any(is_read) {
                return stop(format!("changes `{key}` in a loop which also reads it"));
            }
        }
        Ok(body)
    }

    pub fn jump(&mut self, kind: &str, label: Option<&LabelIdentifier<'a>>) -> Result<String> {
        let is_possible = match (label, kind) {
            (Some(label), _) => {
                let name = label.name.as_str();
                let found = self.jumps.labels.iter().find(|(own, _)| own == name);
                return match found {
                    Some((_, label)) => Ok(format!("{kind} '{label};")),
                    None => stop("leaves a loop from an unusual place"),
                };
            }
            (None, "continue") if let Some(label) = &self.jumps.skips => {
                return Ok(format!("break '{label};"));
            }
            (None, "break") => self.jumps.can_break,
            (None, _) => self.jumps.can_continue,
        };
        if !is_possible && let Some(tries) = &mut self.jumps.tries {
            if tries.is_last && kind == "continue" {
                return Ok(format!("return Ok({NOTHING});"));
            }
            let is_first = tries.left.as_ref().is_none_or(|own| own == kind);
            if is_first && !(tries.in_switch && kind == "break") {
                tries.left = Some(kind.into());
                return Ok("return Ok(true);".into());
            }
        }
        match is_possible {
            true => Ok(format!("{kind};")),
            false => stop("leaves a loop from an unusual place"),
        }
    }

    pub fn labelled(
        &mut self,
        statement: &'a LabeledStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let name = statement.label.name.to_string();
        let label = snake(&name);
        self.jumps.labels.push((name, label.clone()));
        let code = self.statements(std::slice::from_ref(&statement.body), output, None);
        self.jumps.labels.pop();
        let code = code?;
        let is_loop = ["for ", "loop ", "while "]
            .iter()
            .any(|start| code.starts_with(start));
        match (code.contains(&format!(" '{label};")), is_loop) {
            (false, _) => Ok(code),
            (true, true) => Ok(format!("'{label}: {code}")),
            (true, false) => stop("leaves an unusual loop"),
        }
    }

    pub fn visit(
        &mut self,
        body: Body<'a>,
        collects: Option<&str>,
        drops_missing: bool,
    ) -> Result<String> {
        self.jumps = Jumps {
            drops_missing,
            skips: self.jumps.skips.take(),
            ..Jumps::in_callback(collects.map(Into::into))
        };
        match body {
            Body::Value(value) => self.collected(Some(value)),
            Body::Statements(statements) => {
                self.statements(statements, Some(Output::Next), Some(Output::Next))
            }
        }
    }

    pub fn collected(&mut self, value: Option<&'a Expression<'a>>) -> Result<String> {
        let Some(list) = self.jumps.collects.clone() else {
            return match value {
                Some(value) => self.quiet_steps(Body::Value(value)),
                None => Ok(String::new()),
            };
        };
        let value = match value {
            Some(value) => self.awaited(value)?,
            None => Term::undefined(),
        };
        self.pushed(&list, &value, self.jumps.drops_missing)
    }

    fn pushed(&mut self, list: &str, value: &Term, drops: bool) -> Result<String> {
        let value = self.json_option(value, false)?;
        let whole = value
            .strip_prefix("Some(")
            .and_then(|code| code.strip_suffix(')'));
        Ok(
            match (value.as_str(), whole.filter(|code| is_whole(code))) {
                ("None", _) if drops => String::new(),
                ("None", _) => format!("{list}.push(Value::Null);"),
                (_, Some(code)) => format!("{list}.push({code});"),
                _ if drops => format!("{list}.extend({});", bare(&value)),
                _ => format!("{list}.push({value}.unwrap_or_default());"),
            },
        )
    }

    pub fn each(
        &mut self,
        list: &Term,
        parameters: &[&BindingPattern<'a>],
        body: impl FnMut(&mut Self, &str) -> Result<String>,
    ) -> Result<String> {
        self.each_part(list, parameters, false, body)
    }

    fn each_part(
        &mut self,
        list: &Term,
        parameters: &[&BindingPattern<'a>],
        with_letters: bool,
        mut body: impl FnMut(&mut Self, &str) -> Result<String>,
    ) -> Result<String> {
        if let Some(items) = self.known_items(list) {
            return self.each_known(list, items, parameters, body);
        }
        let list = &self.listed(list);
        let (item, rest) = match parameters {
            [] => (None, parameters),
            [item, rest @ ..] => (Some(*item), rest),
        };
        let name = self.name(name_of(item, "item"));
        let index = self.name(name_of(rest.first().copied(), "index"));
        let is_changed = matches!(item, Some(BindingPattern::BindingIdentifier(identifier))
            if self.is_changed(identifier.symbol_id()));
        let kind = match (list.kind, list.is_place) {
            (Kind::Documents, true) if is_changed => {
                match list.code.as_str() {
                    DOCS => self.change(DOCS)?,
                    code => self.change(code.split('.').next().unwrap_or_default())?,
                }
                Kind::Document
            }
            (Kind::Documents, true) => Kind::Object,
            (Kind::Documents, false) => Kind::Document,
            (Kind::SqlParts, _) => Kind::Sql,
            _ => Kind::Item,
        };
        let first = std::mem::take(&mut self.first);
        let all = match list.is_place {
            true => Ok(list.clone()),
            false => stop("uses the list of a callback"),
        };
        let given = [
            Ok(Term::place(&*name, kind)),
            Ok(Term::place(&*index, Kind::Integer)),
            all,
        ];
        for (pattern, term) in parameters.iter().zip(given) {
            self.bind(pattern, term);
        }
        let own = std::mem::replace(&mut self.first, first);
        let mut body = self.inside_loop(|own| body(own, &name))?;
        let mut label = String::new();
        if body.contains(CONTINUE_EACH) {
            let name = self.name("each");
            body = body.replace(CONTINUE_EACH, &format!("continue '{name};"));
            label = format!("'{name}: ");
        }
        for line in own.iter().rev() {
            body = format!("{line}\n{body}");
        }
        let mut first = String::new();
        if list.code == DOCS && is_changed && body.contains(RESULT) {
            let name = self.name("total_docs");
            body = body.replace(TOTAL, &name);
            first = format!("let {name} = {TOTAL};\n");
            if body.contains(RESULT) {
                return stop("reads the result while it changes its documents");
            }
        }
        let is_counted = mentions(&body, &index);
        let list = match (list.kind, list.is_place, is_counted) {
            (Kind::Documents, true, _) if is_changed => match is_counted {
                true => format!("{}.iter_mut()", changeable(&list.code)),
                false if list.code == DOCS => changeable(&list.code),
                false => format!("&mut {}", list.code),
            },
            (Kind::Documents, true, _) => {
                body = passed(&body, &name);
                match is_counted {
                    true => format!("{}.iter()", list.code),
                    false if list.code == DOCS => list.code.clone(),
                    false => format!("&{}", list.code),
                }
            }
            (Kind::Documents, false, true) => format!("{}.into_iter()", list.code),
            (Kind::Documents, false, false) => list.code.clone(),
            (Kind::SqlParts, _, true) => format!("{}.iter()", list.code),
            (Kind::SqlParts, ..) => format!("&{}", list.code),
            _ => {
                let own = self.reference(list)?;
                let root = own.split(".prop(").next().unwrap_or(&own);
                let is_changed = is_changed_in(&body, root);
                if !is_changed {
                    body = passed(&body, &name);
                }
                let items = match (with_letters, is_changed) {
                    (true, true) => "each().into_owned()",
                    (true, false) => "each().iter()",
                    (false, true) => "list().cloned().unwrap_or_default()",
                    (false, false) => "list().into_iter().flatten()",
                };
                match is_changed && is_counted {
                    true => format!("{own}.{items}.into_iter()"),
                    false => format!("{own}.{items}"),
                }
            }
        };
        let name = match mentions(&body, &name) {
            true => name,
            false => "_".into(),
        };
        Ok(match is_counted {
            true => {
                format!("{first}{label}for ({name}, {index}) in {list}.zip(0i64..) {{\n{body}\n}}")
            }
            false => format!("{first}{label}for {name} in {list} {{\n{body}\n}}"),
        })
    }

    fn each_known(
        &mut self,
        list: &Term,
        items: Vec<Result<Term>>,
        parameters: &[&BindingPattern<'a>],
        mut body: impl FnMut(&mut Self, &str) -> Result<String>,
    ) -> Result<String> {
        let label = self.name("each");
        let mut steps = Vec::new();
        for (at, item) in items.into_iter().enumerate() {
            let item = item?;
            let name = item.code.clone();
            let first = std::mem::take(&mut self.first);
            let given = [item, Term::constant(at.into()), list.clone()];
            for (pattern, term) in parameters.iter().zip(given) {
                self.bind(pattern, Ok(term));
            }
            let own = std::mem::replace(&mut self.first, first);
            let code = self.inside_loop(|inner| {
                inner.jumps.can_break = false;
                inner.jumps.skips = Some(label.clone());
                body(inner, &name)
            })?;
            let leaves = format!("break '{label};");
            let code = [own, vec![code.replace(CONTINUE_EACH, &leaves)]].concat();
            let code = code.join("\n");
            let code = code.strip_suffix(&leaves).unwrap_or(&code).trim_end();
            if code.is_empty() {
                continue;
            }
            steps.push(match (code.contains(&leaves), code.contains("let ")) {
                (true, _) => format!("'{label}: {{\n{code}\n}}"),
                (_, true) => format!("{{\n{code}\n}}"),
                _ => code.into(),
            });
        }
        self.names.remove(&label);
        Ok(steps.join("\n"))
    }

    fn parts_of<'e>(&mut self, list: &'e Expression<'a>, visits: bool) -> Parts<'e, 'a> {
        let as_items = Parts {
            list,
            kind: PartKind::Items,
            is_map: false,
            tests: Vec::new(),
        };
        match (list.get_inner_expression(), part(list)) {
            (Expression::LogicalExpression(logical), _) if is_empty_list(&logical.right) => {
                self.parts_of(&logical.left, visits)
            }
            (Expression::ArrayExpression(array), _) => match array.elements.as_slice() {
                [ArrayExpressionElement::SpreadElement(all)] => self.parts_of(&all.argument, false),
                _ => as_items,
            },
            (_, Some(Part::Call(call))) => {
                let Some(Part::Static(callee)) = part(&call.callee) else {
                    return as_items;
                };
                if let ("filter", [test]) =
                    (callee.property.name.as_str(), call.arguments.as_slice())
                    && let Some(test) = test.as_expression()
                {
                    let mut parts = self.parts_of(&callee.object, false);
                    if matches!(parts.kind, PartKind::Items | PartKind::Values) {
                        parts.tests.push(test);
                        return parts;
                    }
                    return as_items;
                }
                let kind = match callee.property.name.as_str() {
                    "entries" => PartKind::Entries,
                    "values" => PartKind::Values,
                    "from" => PartKind::Items,
                    _ => return as_items,
                };
                let own = Self::first_argument(call);
                match own.filter(|_| call.arguments.len() == 1 && self.is_global(&callee.object)) {
                    Some(own) if kind == PartKind::Items => self.parts_of(own, false),
                    Some(list) => Parts {
                        list,
                        kind,
                        is_map: false,
                        tests: Vec::new(),
                    },
                    None => {
                        let map = self.value(&callee.object);
                        match map.is_ok_and(|map| map.kind == Kind::Map) {
                            true => Parts {
                                list: &callee.object,
                                kind,
                                is_map: true,
                                tests: Vec::new(),
                            },
                            false => as_items,
                        }
                    }
                }
            }
            _ => match self.value(list) {
                Ok(map) if map.kind == Kind::Map => Parts {
                    list,
                    kind: match visits {
                        true => PartKind::Pairs,
                        false => PartKind::Entries,
                    },
                    is_map: true,
                    tests: Vec::new(),
                },
                _ => as_items,
            },
        }
    }

    fn left_out(&mut self, tests: &[&Expression<'a>], item: &Term) -> Result<Vec<String>> {
        let given = std::slice::from_ref(item);
        let mut lines = Vec::new();
        for test in tests {
            let test = self.test(test, given)?;
            lines.push(format!("if {} {{\ncontinue;\n}}", test.negate().code()));
        }
        Ok(lines)
    }

    fn each_changed(
        &mut self,
        parts: &Parts<'_, 'a>,
        parameters: &[&BindingPattern<'a>],
        can_leave: bool,
        body: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let (item, key, index) = parts.named(parameters);
        let target = match parts.is_map {
            true => {
                let map = self.value(parts.list)?;
                if !map.is_place || map.code.starts_with(CONSTANT) {
                    return stop("changes the values of a map in an unusual way");
                }
                self.change_collection(&map.code);
                Target::Variable(map.code)
            }
            false => self.target(parts.list, Vec::new())?,
        };
        let place = self.place_of(&target);
        let name = self.name(name_of(item, "item"));
        let own_key = self.name(name_of(key, "key"));
        let own_index = self.name(name_of(index, "index"));
        let is_list = matches!(item, Some(BindingPattern::BindingIdentifier(item))
            if self.is_list_changed(item.symbol_id()));
        let kind = match parts.kind == PartKind::Items && !is_list {
            true => Kind::Document,
            false => {
                self.variables.insert(name.clone());
                Kind::Item
            }
        };
        let key_kind = if parts.is_map { Kind::Item } else { Kind::Text };
        let given = [
            (item, Term::place(&*name, kind)),
            (key, Term::place(&*own_key, key_kind)),
            (index, Term::place(&*own_index, Kind::Integer)),
        ];
        let mut tests = self.left_out(&parts.tests, &Term::place(&*name, kind))?;
        if index.is_some() && !tests.is_empty() {
            return stop(COUNTS_LEFT);
        }
        for (pattern, term) in given {
            if let Some(pattern) = pattern {
                self.bind(pattern, Ok(term));
            }
        }
        if parts.kind != PartKind::Pairs
            && let Some(pattern) = parameters.get(2)
        {
            self.bind(pattern, stop("uses the list of a callback"));
        }
        tests.push(self.inside_loop(body)?);
        let mut code = tests.join("\n");
        if parts.is_map {
            code = passed(&code, &own_key);
        }
        if match parts.is_map {
            true => mentions(&code, &place),
            false => code.contains(&place),
        } {
            return stop("changes the items of a list while it is used");
        }
        let (code, label) = match code.contains(CONTINUE_EACH) {
            true => {
                let name = self.name("each");
                let code = code.replace(CONTINUE_EACH, &format!("continue '{name};"));
                (code, format!("'{name}: "))
            }
            false => (code, String::new()),
        };
        let has_key = key.is_some() && mentions(&code, &own_key);
        let (pattern, method) = match has_key {
            true => (format!("({own_key}, {name})"), "entries_mut"),
            false => (name, "values_mut"),
        };
        let (pattern, counted) = match mentions(&code, &own_index) {
            true => (format!("({pattern}, {own_index})"), ".zip(0i64..)"),
            false => (pattern, ""),
        };
        let each = |list: &str, is_place: bool| {
            let list = match (parts.kind, parts.is_map, is_place) {
                (_, true, _) => format!("{list}.{method}()"),
                (PartKind::Items, _, true) if is_list => format!("values_mut(&mut {list})"),
                (PartKind::Items, _, true) => format!("objects_mut({list})"),
                (PartKind::Items, ..) if is_list => format!("values_mut(&mut {list})"),
                (PartKind::Items, ..) => format!("objects_mut({list}.as_mut())"),
                _ => format!("{method}(&mut {list})"),
            };
            format!("{label}for {pattern} in {list}{counted} {{\n{code}\n}}")
        };
        match &target {
            Target::Variable(name) => {
                self.changed.insert(name.clone());
                return Ok(each(name, false));
            }
            Target::Property(object, _)
                if object.kind != Kind::Context && !mentions(&code, &object.code) =>
            {
                self.change(&object.code)?;
                let list = target.call("place", "").unwrap_or_default();
                return Ok(each(&list, true));
            }
            _ => {}
        }
        if can_leave && code.replace("return Err(", "").contains("return ") {
            return stop("leaves a loop that changes the items of a list");
        }
        let copy = self.name("items");
        self.changed.insert(copy.clone());
        let last = self.set(target, Term::new(&*copy, Kind::Owned))?;
        Ok(format!(
            "let {copy} = {place}.cloned();\n{}\n{last}",
            each(&copy, false)
        ))
    }

    fn each_or_changed(
        &mut self,
        list: &Expression<'a>,
        parameters: &[&BindingPattern<'a>],
        (visits, can_leave): (bool, bool),
        mut body: impl FnMut(&mut Self) -> Result<String>,
    ) -> Result<Option<String>> {
        let parts = self.parts_of(list, visits);
        let (Some(BindingPattern::BindingIdentifier(item)), ..) = parts.named(parameters) else {
            return Ok(None);
        };
        if !self.is_changed(item.symbol_id()) {
            return Ok(None);
        }
        let all = self.value(parts.list)?;
        if all.kind != Kind::Documents {
            return self
                .each_changed(&parts, parameters, can_leave, body)
                .map(Some);
        }
        if !all.is_place {
            let end = list.span().end;
            return match self.items_shared_with(list) {
                Some(own) if !self.is_only_copy(own, end, (0, false)) => stop(KEPT),
                _ => Ok(None),
            };
        }
        if parts.kind != PartKind::Items || parameters.len() > 1 && !parts.tests.is_empty() {
            return stop(COUNTS_LEFT);
        }
        self.each_part(&all, parameters, true, |own, name| {
            let item = Term::place(name, Kind::Document);
            let mut lines = own.left_out(&parts.tests, &item)?;
            lines.push(body(own)?);
            Ok(lines.join("\n"))
        })
        .map(Some)
    }

    pub fn for_of(
        &mut self,
        statement: &'a ForOfStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let ForStatementLeft::VariableDeclaration(declaration) = &statement.left else {
            return stop("loops with a variable from outside");
        };
        let ([declarator], true) = (
            declaration.declarations.as_slice(),
            self.is_like_let(declaration),
        ) else {
            return stop("uses `var`");
        };
        let can_leave = output.is_some_and(|output| output != Output::Next);
        let source = self.project.files[self.file].source;
        let body = statement.body.span().source_text(source);
        let is_growing = |list: &Expression| is_storing_in(body, list.span().source_text(source));
        if let Some(Part::Call(call)) = part(&statement.right)
            && let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "entries"
            && call.arguments.is_empty()
            && let BindingPattern::ArrayPattern(pattern) = &declarator.id
            && let [index, item] = pattern.elements.as_slice()
            && let (Some(index), Some(item)) =
                (index.as_binding_pattern(), item.as_binding_pattern())
        {
            let list = self.value(&callee.object)?;
            if !has_pairs(&list) {
                let steps = |own: &mut Self| own.statements(branch(&statement.body), output, None);
                if is_growing(&callee.object) {
                    return self.each_grown(&callee.object, item, Some(index), steps);
                }
                let ways = (false, can_leave);
                if let Some(code) =
                    self.each_or_changed(&callee.object, &[item, index], ways, steps)?
                {
                    return Ok(code);
                }
                return self.each(&list, &[item, index], |own, _| {
                    own.statements(branch(&statement.body), output, None)
                });
            }
        }
        let steps = |own: &mut Self| own.statements(branch(&statement.body), output, None);
        let ways = (false, can_leave);
        if is_growing(&statement.right) {
            return self.each_grown(&statement.right, &declarator.id, None, steps);
        }
        if self.changes_while_visited(&statement.right, &[&declarator.id], body) {
            return stop(GROWN);
        }
        let changed = self.each_or_changed(&statement.right, &[&declarator.id], ways, steps)?;
        let code = match changed {
            Some(code) => code,
            None => {
                let list = self.value(&statement.right)?;
                self.each_part(&list, &[&declarator.id], true, |own, _| steps(own))?
            }
        };
        if let Ok(target) = self.try_out(|own| own.target(&statement.right, Vec::new()))
            && (calls_any(&code, &target, &SHRINKS) || calls_any(&code, &target, &["append"]))
        {
            return stop(GROWN);
        }
        Ok(code)
    }

    fn changes_while_visited(
        &mut self,
        list: &Expression<'a>,
        parameters: &[&BindingPattern<'a>],
        body: &str,
    ) -> bool {
        let (place, view) = match part(list) {
            Some(Part::Call(call)) if call.arguments.is_empty() => match part(&call.callee) {
                Some(Part::Static(callee)) => (&callee.object, callee.property.name.as_str()),
                _ => return false,
            },
            _ => (list, ""),
        };
        let kind = self.try_out(|own| own.value(place)).map(|term| term.kind);
        let first = parameters.first().copied();
        let key = match (kind, first, parameters.get(1).copied()) {
            (Ok(Kind::Map), _, Some(key)) if view.is_empty() => Some(key),
            (Ok(Kind::Map), Some(BindingPattern::ArrayPattern(pair)), _) if view != "values" => {
                let key = pair.elements.first();
                key.and_then(|key| key.as_binding_pattern())
            }
            (Ok(Kind::Map), first, _) if view == "keys" => first,
            (Ok(Kind::Set), first, _) if view != "entries" => first,
            (Ok(Kind::Map | Kind::Set), ..) => None,
            _ => return false,
        };
        let key = key.and_then(BindingPattern::get_identifier_name);
        let text = place
            .span()
            .source_text(self.project.files[self.file].source);
        ["add", "clear", "delete", "set"].iter().any(|method| {
            let change = format!("{text}.{method}(");
            body.match_indices(&change).any(|(at, _)| {
                let given = body[at + change.len()..].trim_start();
                let rest = key.and_then(|key| given.strip_prefix(key.as_str()));
                !rest.is_some_and(|rest| rest.trim_start().starts_with([',', ')']))
            })
        })
    }

    fn each_grown(
        &mut self,
        list: &Expression<'a>,
        pattern: &BindingPattern<'a>,
        index: Option<&BindingPattern<'a>>,
        steps: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let target = self.target(list, Vec::new())?;
        let list = self.value(list)?;
        if !list.is_place || !matches!(list.kind, Kind::Json | Kind::Owned) {
            return stop(GROWN);
        }
        let own = self.reference(&list)?;
        let name = self.name(name_of(Some(pattern), "item"));
        let names = pattern.get_binding_identifiers();
        let is_changed = names.iter().any(|name| self.is_changed(name.symbol_id()));
        let mut lines = Vec::new();
        let (next, at) = match index.is_some() || is_changed {
            true => (self.name("next"), self.name(name_of(index, "at"))),
            false => (self.name("at"), String::new()),
        };
        let at = match at.is_empty() {
            true => next.clone(),
            false => {
                lines.push(format!("let {at} = {next};\n{next} += 1;"));
                at
            }
        };
        if let Some(index) = index {
            self.bind(index, Ok(Term::place(&*at, Kind::Integer)));
        }
        match pattern {
            BindingPattern::BindingIdentifier(item) if is_changed => {
                let target = target.clone().deeper(vec![format!("&{at}.to_string()")]);
                let place = Term::place(self.place_of(&target), Kind::Json);
                self.locals.insert(item.symbol_id(), Local::Term(place));
                self.aliases.insert(item.symbol_id(), target);
            }
            _ if is_changed => return stop(GROWN),
            _ => {
                lines.push(format!("let {name} = {own}.prop({at}).cloned();"));
                if at == next {
                    lines.push(format!("{next} += 1;"));
                }
                self.bind_here(pattern, Ok(Term::place(&*name, Kind::Owned)), &mut lines);
            }
        }
        let code = self.inside_loop(steps)?;
        let is_part = own.contains(".prop(");
        if code.contains(&format!("{own} = "))
            || is_part && calls_any(&code, &target, &["assign"])
            || is_changed && calls_any(&code, &target, &SHRINKS)
        {
            return stop(GROWN);
        }
        lines.push(code);
        self.changed.insert(next.clone());
        let start = if at == next { "0" } else { "0i64" };
        Ok(format!(
            "let {next} = {start};\nwhile {own}.prop({next}).is_some() {{\n{}\n}}",
            lines.join("\n")
        ))
    }

    pub fn for_in(
        &mut self,
        statement: &'a ForInStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let ForStatementLeft::VariableDeclaration(declaration) = &statement.left else {
            return stop("loops with a variable from outside");
        };
        let ([declarator], true) = (
            declaration.declarations.as_slice(),
            self.is_like_let(declaration),
        ) else {
            return stop("uses `var`");
        };
        let object = self.value(&statement.right)?;
        let object = self.by_reference(&object)?;
        let keys = Term::new(format!("keys({object})"), Kind::Item);
        self.each(&keys, &[&declarator.id], |own, _| {
            own.statements(branch(&statement.body), output, None)
        })
    }

    pub fn for_each(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let ("forEach", [callback]) = (callee.property.name.as_str(), call.arguments.as_slice())
        else {
            return Ok(None);
        };
        let Some(callback) = callback.as_expression() else {
            return Ok(None);
        };
        if self.is_own_function(callback) {
            let list = self.value(&callee.object)?;
            return self.each_called(&list, callback).map(Some);
        }
        let Some(source) = self.function_at(callback) else {
            return Ok(None);
        };
        let steps = |own: &mut Self| own.visit(source.body, None, false);
        let parameters = source.patterns();
        let ways = (true, false);
        let body = source
            .span
            .source_text(self.project.files[self.file].source);
        if self.changes_while_visited(&callee.object, &parameters, body) {
            return stop(GROWN);
        }
        if let Some(code) = self.each_or_changed(&callee.object, &parameters, ways, steps)? {
            return Ok(Some(code));
        }
        let list = self.value(&callee.object)?;
        if has_pairs(&list) {
            return self
                .each(&list, &[], |own, name| {
                    let pair = Term::place(name, Kind::Item);
                    for (pattern, at) in parameters.iter().zip([1, 0]) {
                        let term = own.computed(&pair, &Term::constant(at.into()));
                        own.bind(pattern, term);
                    }
                    steps(own)
                })
                .map(Some);
        }
        let code = self.each(&list, &parameters, |own, _| steps(own))?;
        if let Ok(target) = self.try_out(|own| own.target(&callee.object, Vec::new()))
            && calls_any(&code, &target, &SHRINKS)
        {
            return stop(GROWN);
        }
        Ok(Some(code))
    }

    pub fn each_called(&mut self, list: &Term, callback: &Expression<'a>) -> Result<String> {
        self.each(list, &[], |own, name| {
            let item = Term::place(name, Kind::Item);
            Ok(match own.call_with(callback, &[item])? {
                term if term.code.is_empty() => String::new(),
                term => format!("{};", term.code),
            })
        })
    }

    pub fn mapped_by_own(
        &mut self,
        list: &Term,
        callback: &Expression<'a>,
        drops: bool,
    ) -> Result<Term> {
        let source = self.function_called(callback).map(|(_, source)| source);
        let count = match self.given_term(callback) {
            Some((_, work)) => Some(work.arity),
            None => source.map(|source| source.parameters.items.len()),
        };
        if count.is_none_or(|count| count > 1) {
            return stop(WAITS_IN_CALLBACK);
        }
        let name = self.name("items");
        let code = self.each(list, &[], |own, item| {
            let item = Term::place(item, Kind::Item);
            let term = own.converted(callback, &[item])?;
            own.pushed(&name, &term, drops)
        })?;
        Ok(Term::new(
            format!("{{\nlet mut {name} = Vec::new();\n{code}\nValue::Array({name})\n}}"),
            Kind::Item,
        ))
    }

    pub fn mapped(&mut self, list: &Term, source: &Source<'a>, drops: bool) -> Result<Term> {
        let name = self.name("items");
        let code = self.each(list, &source.patterns(), |own, _| {
            own.visit(source.body, Some(&name), drops)
        })?;
        Ok(Term::new(
            format!("{{\nlet mut {name} = Vec::new();\n{code}\nValue::Array({name})\n}}"),
            Kind::Item,
        ))
    }

    pub fn reduced(
        &mut self,
        list: &Term,
        callback: &Expression<'a>,
        start: &Expression<'a>,
    ) -> Result<Term> {
        let before = self.clone();
        match self.reduced_with(list, callback, start, false) {
            Err(Stop::Throws) if before.mode.throws => {
                *self = before;
                self.reduced_with(list, callback, start, true)
            }
            result => result,
        }
    }

    fn reduced_with(
        &mut self,
        list: &Term,
        callback: &Expression<'a>,
        start: &Expression<'a>,
        can_fail: bool,
    ) -> Result<Term> {
        let Some(source) = self.function_at(callback) else {
            return stop(format!("calls a list with {}", self.snippet(callback)));
        };
        let patterns = source.patterns();
        let [result, items @ ..] = patterns.as_slice() else {
            return stop("collects nothing");
        };
        let Some(result) = result.get_binding_identifier() else {
            return stop("takes a result apart");
        };
        let start = self.value(start)?;
        if let (Some(start), Body::Value(text)) = (start.constant.as_str(), source.body)
            && is_text(text)
        {
            return self.reduced_text(list, (result, items), start, text);
        }
        let start = self.variable_code(&start, false)?;
        let name = self.name(result.name.as_str());
        self.variables.insert(name.clone());
        self.changed.insert(name.clone());
        self.locals.insert(
            result.symbol_id(),
            Local::Term(Term::place(&*name, Kind::Owned)),
        );
        if source.is_async {
            if self.is_in_callback {
                return stop(WAITS_IN_CALLBACK);
            }
            self.must_throw()?;
        }
        let throws = std::mem::replace(&mut self.mode.throws, source.is_async || can_fail);
        let code = self.each(list, items, |own, _| {
            own.jumps = Jumps::default();
            let body = own.body(source.body, Output::FieldValue)?;
            Ok(match (source.is_async, can_fail) {
                (true, _) => format!("{name} = run_async(async {{\n{body}\n}}).await?;"),
                (_, true) => {
                    format!("{name} = run(|| -> Result<Option<Value>> {{\n{body}\n}})?;")
                }
                _ => format!("{name} = run(|| {{\n{body}\n}});"),
            })
        });
        self.mode.throws = throws;
        let code = code?;
        let body = format!("{{\nlet {name}: Option<Value> = {start};\n{code}\n{name}\n}}");
        let code = match source.is_async || can_fail && !waits(&code) {
            true => body,
            false if waits(&code) => return stop("waits inside of `reduce`"),
            false => format!("run(|| {body})"),
        };
        let term = self.with_endless(Term::new(code, Kind::Owned), result.symbol_id())?;
        match term.kind {
            Kind::Scalar => stop("uses `Infinity` as a value"),
            _ => Ok(term),
        }
    }

    fn reduced_text(
        &mut self,
        list: &Term,
        (result, items): (&BindingIdentifier<'a>, &[&'a BindingPattern<'a>]),
        start: &str,
        text: &Expression<'a>,
    ) -> Result<Term> {
        let name = self.name(result.name.as_str());
        let local = Local::Term(Term::place(&*name, Kind::Text));
        self.locals.insert(result.symbol_id(), local);
        let throws = std::mem::replace(&mut self.mode.throws, false);
        let code = self.each(list, items, |own, _| {
            let text = own.value(text)?;
            Ok(format!("{name} = {};", own.string(&text)?))
        });
        self.mode.throws = throws;
        let start = match start.is_empty() {
            true => "String::new()".into(),
            false => format!("{}.to_string()", quote(start)),
        };
        Ok(Term::new(
            format!("{{\nlet mut {name} = {start};\n{}\n{name}\n}}", code?),
            Kind::Text,
        ))
    }

    pub fn for_any(
        &mut self,
        statement: &'a ForStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let names = self.names.clone();
        match self.for_count(statement, output) {
            Err(Stop::Reason(reason)) if reason.is(UNUSUAL_COUNT) => {
                self.names = names;
                self.for_steps(statement, output)
            }
            result => result,
        }
    }

    fn for_steps(
        &mut self,
        statement: &'a ForStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let mut lines = Vec::new();
        match &statement.init {
            Some(ForStatementInit::VariableDeclaration(declaration)) => {
                for declarator in &declaration.declarations {
                    let Some(name) = declarator.id.get_binding_identifier() else {
                        return stop(UNUSUAL_COUNT);
                    };
                    self.declare_variable(name, declarator.init.as_ref(), &mut lines)?;
                }
            }
            Some(init) => lines.extend(self.effect(init.to_expression())?),
            None => {}
        }
        let test = match &statement.test {
            Some(test) => self.condition(test)?,
            None => Condition::constant(true),
        };
        let mut body = self.looped(branch(&statement.body), output)?;
        if body.contains("continue") {
            return stop("continues a loop that counts in an unusual way");
        }
        if let Some(update) = &statement.update
            && let Some(update) = self.effect(update)?
        {
            body = format!("{body}\n{update}");
        }
        lines.push(match test.as_constant() {
            Some(true) => format!("loop {{\n{body}\n}}"),
            _ => format!("while {} {{\n{body}\n}}", test.into_code()),
        });
        Ok(lines.join("\n"))
    }

    fn for_count(
        &mut self,
        statement: &'a ForStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let unknown = || stop(UNUSUAL_COUNT);
        let Some(ForStatementInit::VariableDeclaration(declaration)) = &statement.init else {
            return unknown();
        };
        let ([declarator], Some(Expression::BinaryExpression(test)), Some(update)) = (
            declaration.declarations.as_slice(),
            &statement.test,
            &statement.update,
        ) else {
            return unknown();
        };
        let (Some(counter), Some(start)) =
            (declarator.id.get_binding_identifier(), &declarator.init)
        else {
            return unknown();
        };
        let semantic = &self.project.files[self.file].semantic;
        let writes = semantic
            .symbol_references(counter.symbol_id())
            .filter(|reference| reference.is_write())
            .count();
        let is_counter = |snippet: &str| is_named(snippet, counter.name.as_str());
        let step = match update {
            Expression::UpdateExpression(update) => {
                let is_own = matches!(&update.argument,
                    SimpleAssignmentTarget::AssignmentTargetIdentifier(name)
                        if name.name == counter.name);
                match update.operator {
                    _ if !is_own => 0,
                    UpdateOperator::Increment => 1,
                    UpdateOperator::Decrement => -1,
                }
            }
            Expression::AssignmentExpression(assignment)
                if is_counter(&self.snippet(&assignment.left)) =>
            {
                let step = json::literal(&assignment.right).and_then(|step| step.as_i64());
                match assignment.operator {
                    AssignmentOperator::Addition => step.unwrap_or_default(),
                    AssignmentOperator::Subtraction => -step.unwrap_or_default(),
                    _ => 0,
                }
            }
            _ => 0,
        };
        if writes != 1 || step == 0 || !is_counter(&self.snippet(&test.left)) {
            return unknown();
        }
        let range = match (test.operator, step > 0) {
            (BinaryOperator::LessThan, true) | (BinaryOperator::GreaterThan, false) => "..",
            (BinaryOperator::LessEqualThan, true) | (BinaryOperator::GreaterEqualThan, false) => {
                "..="
            }
            _ => return unknown(),
        };
        let start = self.value(start)?;
        let end = self.value(&test.right)?;
        let bound = |own: &mut Self, term: &Term| match (term.kind, term.constant.as_i64()) {
            (Kind::Constant, Some(number)) => Ok(number.to_string()),
            (Kind::Integer, _) if term.code.ends_with(".len()") => {
                Ok(format!("{} as i64", term.code))
            }
            (Kind::Integer, _) => Ok(term.code.clone()),
            _ if step < 0 => {
                let number = own.number(term)?;
                let number = match has_words(&number) {
                    true => format!("{number}.max("),
                    false => format!("f64::max({}, ", bare(&number)),
                };
                Ok(format!("{number}-1.0) as i64"))
            }
            _ => {
                let number = own.number(term)?;
                let round = if range == ".." { "ceil" } else { "floor" };
                Ok(format!("{} as i64", calculated(&number, round)))
            }
        };
        let (start, end) = (bound(self, &start)?, bound(self, &end)?);
        let name = self.name(counter.name.as_str());
        self.locals.insert(
            counter.symbol_id(),
            Local::Term(Term::place(&*name, Kind::Integer)),
        );
        let body = self.looped(branch(&statement.body), output)?;
        let limit = end.trim_start_matches(['(', '&']);
        let limit = limit.split(".prop(").next().unwrap_or(limit);
        let limit = limit.strip_suffix(".length()").unwrap_or(limit);
        let limit = limit.split(".length()").next().unwrap_or(limit);
        if !limit.is_empty() && is_changed_in(&body, limit) {
            return unknown();
        }
        let name = match mentions(&body, &name) {
            true => name,
            false => "_".into(),
        };
        let mut range = match (step > 0, range) {
            (true, _) => format!("{start}{range}{end}"),
            (false, "..") => format!("({end} + 1..={start}).rev()"),
            (false, _) => format!("({end}..={start}).rev()"),
        };
        if step.abs() != 1 {
            range = match step > 0 {
                true => format!("({range}).step_by({step})"),
                false => format!("{range}.step_by({})", -step),
            };
        }
        Ok(format!("for {name} in {range} {{\n{body}\n}}"))
    }

    pub fn switch(
        &mut self,
        statement: &'a SwitchStatement<'a>,
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<(String, bool)> {
        let value = self.value(&statement.discriminant)?;
        let jumps = self.jumps.in_switch();
        let jumps = std::mem::replace(&mut self.jumps, jumps);
        let mut tests = Vec::new();
        let mut code = String::new();
        let mut is_default_last = false;
        let mut all_end = true;
        let has_default = statement.cases.iter().any(|case| case.test.is_none());
        let own_tail = tail.filter(|_| has_default);
        for (at, case) in statement.cases.iter().enumerate() {
            let is_last = at + 1 == statement.cases.len();
            let test = match &case.test {
                Some(test) => Some(self.value(test)?),
                None if is_last => {
                    is_default_last = true;
                    None
                }
                None => return stop("has a `default` before other cases"),
            };
            if let Some(test) = test {
                tests.push(self.same(&value, &test, false)?.into_code());
            }
            if case.consequent.is_empty() && !is_last {
                continue;
            }
            let body: &'a [Statement<'a>] = match case.consequent.as_slice() {
                [Statement::BlockStatement(block)] => &block.body,
                statements => statements,
            };
            let body = match body.split_last() {
                Some((Statement::BreakStatement(last), rest)) if last.label.is_none() => {
                    all_end = false;
                    rest
                }
                _ if ends(body) => body,
                _ if is_last => {
                    all_end = false;
                    body
                }
                _ => return stop("runs into the next case"),
            };
            let own = self.statements(body, output, own_tail)?;
            let start = if code.is_empty() { "" } else { " else " };
            code.push_str(&match is_default_last && is_last {
                true if code.is_empty() => own,
                true => format!("{start}{{\n{own}\n}}"),
                false => format!("{start}if {} {{\n{own}\n}}", tests.join(" || ")),
            });
            tests.clear();
        }
        let left = self.jumps.tries.take().and_then(|own| own.left);
        self.jumps = jumps;
        if let Some(tries) = &mut self.jumps.tries {
            tries.left = left;
        }
        Ok((code, own_tail.is_some() || (has_default && all_end)))
    }
}

fn is_named(snippet: &str, name: &str) -> bool {
    snippet.trim_matches('`') == name
}

fn name_of<'e>(pattern: Option<&'e BindingPattern<'_>>, default: &'e str) -> &'e str {
    match pattern {
        Some(BindingPattern::BindingIdentifier(identifier)) => identifier.name.as_str(),
        _ => default,
    }
}

fn is_empty_list(expression: &Expression<'_>) -> bool {
    matches!(expression.get_inner_expression(),
        Expression::ArrayExpression(array) if array.elements.is_empty())
}

fn is_text(expression: &Expression<'_>) -> bool {
    match expression.get_inner_expression() {
        Expression::TemplateLiteral(_) => true,
        Expression::BinaryExpression(binary) => binary.operator == BinaryOperator::Addition,
        _ => false,
    }
}
