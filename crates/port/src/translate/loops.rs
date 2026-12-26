use oxc::{
    ast::ast::{
        BindingPattern, CallExpression, Expression, ForOfStatement, ForStatement, ForStatementInit,
        ForStatementLeft, SimpleAssignmentTarget, Statement, SwitchStatement, UpdateOperator,
        VariableDeclarationKind,
    },
    syntax::operator::{AssignmentOperator, BinaryOperator},
};

use super::{
    Body, Kind, Local, Part, Result, Source, Term, Translator, changes::Target, ends, mentions,
    outputs::Output, part, passed, source_of, statements::branch, stop, waits,
};

const CHANGES: &[&str] = &[
    "append(",
    "append_at(",
    "assign(",
    "assign_at(",
    "shift_remove(",
];

impl<'a> Translator<'_, 'a> {
    pub fn function_at(&self, expression: &Expression<'a>) -> Option<Source<'a>> {
        let node = match expression.get_inner_expression() {
            Expression::ArrowFunctionExpression(arrow) => arrow.node_id(),
            Expression::FunctionExpression(function) => function.node_id(),
            _ => return None,
        };
        let nodes = self.project.files[self.file].semantic.nodes();
        source_of(nodes.kind(node))
    }

    pub fn each(
        &mut self,
        list: &Term,
        parameters: &[&BindingPattern<'a>],
        body: impl FnOnce(&mut Self, &str) -> Result<String>,
    ) -> Result<String> {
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
                self.change(list.code.split('.').next().unwrap_or_default())?;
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
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, true);
        let body = body(self, &name);
        self.is_in_loop = is_in_loop;
        let mut body = body?;
        for line in own.iter().rev() {
            body = format!("{line}\n{body}");
        }
        let is_counted = mentions(&body, &index);
        let list = match (list.kind, list.is_place, is_counted) {
            (Kind::Documents, true, _) if is_changed => match is_counted {
                true => format!("{}.iter_mut()", list.code),
                false => format!("&mut {}", list.code),
            },
            (Kind::Documents, true, _) => {
                body = passed(&body, &name);
                match is_counted {
                    true => format!("{}.iter()", list.code),
                    false => format!("&{}", list.code),
                }
            }
            (Kind::Documents, false, true) => format!("{}.into_iter()", list.code),
            (Kind::Documents, false, false) => list.code.clone(),
            _ => {
                let own = self.reference(list)?;
                let root = own.split(".prop(").next().unwrap_or(&own);
                let is_changed = CHANGES
                    .iter()
                    .any(|method| body.contains(&format!("{root}.{method}")))
                    || body.contains(&format!("{root} = "));
                match (is_changed, is_counted) {
                    (true, true) => {
                        format!("{own}.list().cloned().unwrap_or_default().into_iter()")
                    }
                    (true, false) => format!("{own}.list().cloned().unwrap_or_default()"),
                    (false, _) => {
                        body = passed(&body, &name);
                        format!("{own}.list().into_iter().flatten()")
                    }
                }
            }
        };
        let name = match mentions(&body, &name) {
            true => name,
            false => "_".into(),
        };
        Ok(match is_counted {
            true => format!("for ({name}, {index}) in {list}.zip(0i64..) {{\n{body}\n}}"),
            false => format!("for {name} in {list} {{\n{body}\n}}"),
        })
    }

    fn each_changed(
        &mut self,
        list: &Expression<'a>,
        parameters: &[&BindingPattern<'a>],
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
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, true);
        let code = body(self);
        self.is_in_loop = is_in_loop;
        let code = code?;
        if code.contains(&place) || code.contains("return ") {
            return stop("changes the items of a list while it is used");
        }
        let (pattern, counted) = match mentions(&code, &index) {
            true => (format!("({name}, {index})"), ".zip(0i64..)"),
            false => (name, ""),
        };
        let each = |list: &str| {
            format!("for {pattern} in objects_mut(&mut {list}){counted} {{\n{code}\n}}")
        };
        if let Target::Variable(name) = target {
            let code = each(&name);
            self.changed.insert(name);
            return Ok(code);
        }
        let copy = self.name("items");
        self.changed.insert(copy.clone());
        let last = self.set(target, Term::new(&*copy, Kind::Owned))?;
        Ok(format!(
            "let {copy} = {place}.cloned();\n{}\n{last}",
            each(&copy)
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
            declaration.kind != VariableDeclarationKind::Var,
        ) else {
            return stop("uses `var`");
        };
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
            if list.kind != Kind::Map {
                if self.is_item_changed(&list, Some(item)) {
                    return self.each_changed(&callee.object, &[item, index], |own| {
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
            return self.each_changed(&statement.right, &[&declarator.id], |own| {
                own.statements(branch(&statement.body), output, None)
            });
        }
        self.each(&list, &[&declarator.id], |own, _| {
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
        let Some(source) = callback
            .as_expression()
            .and_then(|callback| self.function_at(callback))
        else {
            return Ok(None);
        };
        let steps = |own: &mut Self| {
            own.is_in_loop = false;
            match source.body {
                Body::Statements(statements) => own.statements(statements, None, None),
                Body::Value(value) => Ok(own.effect(value)?.unwrap_or_default()),
            }
        };
        let parameters = source.patterns();
        let list = self.value(&callee.object)?;
        if list.kind == Kind::Map {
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
                .each_changed(&callee.object, &parameters, steps)
                .map(Some);
        }
        self.each(&list, &parameters, |own, _| steps(own)).map(Some)
    }

    pub fn mapped(&mut self, list: &Term, source: &Source<'a>) -> Result<Term> {
        let name = self.name("items");
        let code = self.each(list, &source.patterns(), |own, _| {
            own.is_in_loop = false;
            let (first, last) = match source.body {
                Body::Value(value) => (String::new(), Some(value)),
                Body::Statements(statements) => match statements.split_last() {
                    Some((Statement::ReturnStatement(last), first)) => {
                        (own.statements(first, None, None)?, last.argument.as_ref())
                    }
                    _ => (own.statements(statements, None, None)?, None),
                },
            };
            let value = match last {
                Some(last) => own.awaited(last)?,
                None => Term::undefined(),
            };
            let value = own.json_option(&value, false)?;
            Ok(format!(
                "{first}\n{name}.push({value}.unwrap_or_default());"
            ))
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
            own.is_in_loop = false;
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

    pub fn for_count(
        &mut self,
        statement: &'a ForStatement<'a>,
        output: Option<Output>,
    ) -> Result<String> {
        let unknown = || stop("counts in an unusual way");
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
        let is_step = match update {
            Expression::UpdateExpression(update) => {
                update.operator == UpdateOperator::Increment
                    && matches!(&update.argument,
                        SimpleAssignmentTarget::AssignmentTargetIdentifier(name)
                            if name.name == counter.name)
            }
            Expression::AssignmentExpression(assignment) => {
                assignment.operator == AssignmentOperator::Addition
                    && self.snippet(&assignment.left) == format!("`{}`", counter.name)
                    && self.snippet(&assignment.right) == "`1`"
            }
            _ => false,
        };
        let is_counter = self.snippet(&test.left) == format!("`{}`", counter.name);
        if writes != 1 || !is_step || !is_counter {
            return unknown();
        }
        let range = match test.operator {
            BinaryOperator::LessThan => "..",
            BinaryOperator::LessEqualThan => "..=",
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
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, true);
        let body = self.statements(branch(&statement.body), output, None);
        self.is_in_loop = is_in_loop;
        let body = body?;
        let name = match mentions(&body, &name) {
            true => name,
            false => "_".into(),
        };
        Ok(format!("for {name} in {start}{range}{end} {{\n{body}\n}}"))
    }

    pub fn switch(
        &mut self,
        statement: &'a SwitchStatement<'a>,
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<(String, bool)> {
        let value = self.value(&statement.discriminant)?;
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, false);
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
        self.is_in_loop = is_in_loop;
        Ok((code, own_tail.is_some() || (has_default && all_end)))
    }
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
