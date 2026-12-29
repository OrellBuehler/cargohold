use oxc::{
    ast::ast::{
        BindingIdentifier, BindingPattern, CallExpression, Expression, ForInStatement,
        ForOfStatement, ForStatement, ForStatementInit, ForStatementLeft, LabelIdentifier,
        LabeledStatement, SimpleAssignmentTarget, Statement, SwitchStatement, UpdateOperator,
    },
    syntax::operator::{AssignmentOperator, BinaryOperator},
};

use super::{
    Body, Jumps, Kind, Local, Part, Result, Source, Stop, Term, Translator,
    changes::Target,
    collections::has_pairs,
    conditions::Condition,
    ends, is_whole, mentions,
    operations::{DOCS, RESULT, TOTAL, changeable},
    outputs::Output,
    part, passed, source_of,
    statements::branch,
    stop, waits,
    waits::WAITS_IN_CALLBACK,
};
use crate::{
    json,
    rust::{quote, snake},
};

const UNUSUAL_COUNT: &str = "counts in an unusual way";

pub const CONTINUE_EACH: &str = "continue '\0;";
const CHANGES: &[&str] = &[
    "append",
    "assign",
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
        .any(|method| body.contains(&format!("{root}.{method}")))
        || body.contains(&format!("{root} = "))
}

impl<'a> Translator<'_, 'a> {
    pub fn function_at(&self, expression: &Expression<'a>) -> Option<Source<'a>> {
        let node = match expression.get_inner_expression() {
            Expression::ArrowFunctionExpression(arrow) => arrow.node_id(),
            Expression::FunctionExpression(function) => function.node_id(),
            Expression::Identifier(identifier) => {
                return match self.locals.get(&self.symbol(identifier)?) {
                    Some(Local::Function(source)) => Some(*source),
                    _ => None,
                };
            }
            _ => return None,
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

    fn inside_loop(&mut self, work: impl FnOnce(&mut Self) -> Result<String>) -> Result<String> {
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

    pub fn visit(&mut self, body: Body<'a>, collects: Option<&str>) -> Result<String> {
        self.jumps = Jumps {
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
        self.pushed(&list, &value)
    }

    fn pushed(&mut self, list: &str, value: &Term) -> Result<String> {
        let value = self.json_option(value, false)?;
        let whole = value
            .strip_prefix("Some(")
            .and_then(|code| code.strip_suffix(')'));
        Ok(
            match (value.as_str(), whole.filter(|code| is_whole(code))) {
                ("None", _) => format!("{list}.push(Value::Null);"),
                (_, Some(code)) => format!("{list}.push({code});"),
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

    fn each_changed(
        &mut self,
        list: &Expression<'a>,
        parameters: &[&BindingPattern<'a>],
        can_leave: bool,
        body: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let list = match list.get_inner_expression() {
            Expression::LogicalExpression(logical) if is_empty_list(&logical.right) => {
                &logical.left
            }
            _ => list,
        };
        let target = self.target(list, Vec::new())?;
        let place = self.place_of(&target);
        let name = self.name(name_of(parameters.first().copied(), "item"));
        let index = self.name(name_of(parameters.get(1).copied(), "index"));
        let given = [
            Term::place(&*name, Kind::Document),
            Term::place(&*index, Kind::Integer),
        ];
        for (at, pattern) in parameters.iter().enumerate() {
            let term = match given.get(at) {
                Some(term) => Ok(term.clone()),
                None => stop("uses the list of a callback"),
            };
            self.bind(pattern, term);
        }
        let code = self.inside_loop(body)?;
        if code.contains(&place) {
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
        let (pattern, counted) = match mentions(&code, &index) {
            true => (format!("({name}, {index})"), ".zip(0i64..)"),
            false => (name, ""),
        };
        let each = |list: &str| {
            format!("{label}for {pattern} in objects_mut({list}){counted} {{\n{code}\n}}")
        };
        match &target {
            Target::Variable(name) => {
                self.changed.insert(name.clone());
                return Ok(each(&format!("{name}.as_mut()")));
            }
            Target::Property(object, _)
                if object.kind != Kind::Context && !mentions(&code, &object.code) =>
            {
                self.change(&object.code)?;
                let list = target.call("place", "").unwrap_or_default();
                return Ok(each(&list));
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
            each(&format!("{copy}.as_mut()"))
        ))
    }

    fn is_item_changed(&self, list: &Term, item: Option<&BindingPattern<'a>>) -> bool {
        list.kind != Kind::Documents
            && matches!(item, Some(BindingPattern::BindingIdentifier(item))
                if self.is_changed(item.symbol_id()))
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
                if self.is_item_changed(&list, Some(item)) {
                    return self.each_changed(&callee.object, &[item, index], can_leave, |own| {
                        own.statements(branch(&statement.body), output, None)
                    });
                }
                return self.each(&list, &[item, index], |own, _| {
                    own.statements(branch(&statement.body), output, None)
                });
            }
        }
        let list = self.value(&statement.right)?;
        if self.is_item_changed(&list, Some(&declarator.id)) {
            return self.each_changed(&statement.right, &[&declarator.id], can_leave, |own| {
                own.statements(branch(&statement.body), output, None)
            });
        }
        let code = self.each_part(&list, &[&declarator.id], true, |own, _| {
            own.statements(branch(&statement.body), output, None)
        })?;
        if let Ok(target) = self.try_out(|own| own.target(&statement.right, Vec::new()))
            && ["append", "splice", "take_first", "take_last"]
                .iter()
                .filter_map(|method| target.call(method, "\0"))
                .any(|call| code.contains(call.trim_end_matches("\0)")))
        {
            return stop("changes a list while it loops over it");
        }
        Ok(code)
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
        let steps = |own: &mut Self| own.visit(source.body, None);
        let parameters = source.patterns();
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
        if self.is_item_changed(&list, parameters.first().copied()) {
            return self
                .each_changed(&callee.object, &parameters, false, steps)
                .map(Some);
        }
        self.each(&list, &parameters, |own, _| steps(own)).map(Some)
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

    pub fn mapped_by_own(&mut self, list: &Term, callback: &Expression<'a>) -> Result<Term> {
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
            own.pushed(&name, &term)
        })?;
        Ok(Term::new(
            format!("{{\nlet mut {name} = Vec::new();\n{code}\nValue::Array({name})\n}}"),
            Kind::Item,
        ))
    }

    pub fn mapped(&mut self, list: &Term, source: &Source<'a>) -> Result<Term> {
        let name = self.name("items");
        let code = self.each(list, &source.patterns(), |own, _| {
            own.visit(source.body, Some(&name))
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
        let start = self.json_option(&start, false)?;
        let name = self.name(result.name.as_str());
        self.variables.insert(name.clone());
        self.changed.insert(name.clone());
        self.locals.insert(
            result.symbol_id(),
            Local::Term(Term::place(&*name, Kind::Owned)),
        );
        let throws = std::mem::replace(&mut self.mode.throws, false);
        let code = self.each(list, items, |own, _| {
            own.jumps = Jumps::default();
            let body = own.body(source.body, Output::FieldValue)?;
            Ok(format!("{name} = run(|| {{\n{body}\n}});"))
        });
        self.mode.throws = throws;
        let code = code?;
        if waits(&code) {
            return stop("waits inside of `reduce`");
        }
        Ok(Term::new(
            format!("run(|| {{\nlet {name}: Option<Value> = {start};\n{code}\n{name}\n}})"),
            Kind::Owned,
        ))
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
            _ if step < 0 => Ok(format!("{}.max(-1.0) as i64", own.number(term)?)),
            _ => {
                let number = own.number(term)?;
                let round = if range == ".." { "ceil" } else { "floor" };
                Ok(format!("{number}.{round}() as i64"))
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
        self.jumps = jumps;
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
