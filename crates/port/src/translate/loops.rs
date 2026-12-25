use oxc::{
    ast::ast::{
        BindingPattern, CallExpression, Expression, ForOfStatement, ForStatement, ForStatementInit,
        ForStatementLeft, SimpleAssignmentTarget, Statement, SwitchStatement, UpdateOperator,
        VariableDeclarationKind,
    },
    syntax::operator::{AssignmentOperator, BinaryOperator},
};

use super::{
    Body, Kind, Local, Part, Result, Source, Term, Translator, ends, mentions, outputs::Output,
    part, passed, source_of, statements::branch, stop, waits,
};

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
        pattern: &BindingPattern<'a>,
        body: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let name = match pattern {
            BindingPattern::BindingIdentifier(identifier) => self.name(identifier.name.as_str()),
            _ => self.name("item"),
        };
        let is_changed = matches!(pattern, BindingPattern::BindingIdentifier(identifier)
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
        self.bind(pattern, Ok(Term::place(&*name, kind)));
        let own = std::mem::replace(&mut self.first, first);
        let is_in_loop = std::mem::replace(&mut self.is_in_loop, true);
        let body = body(self);
        self.is_in_loop = is_in_loop;
        let mut body = body?;
        for line in own.iter().rev() {
            body = format!("{line}\n{body}");
        }
        let list = match (list.kind, list.is_place) {
            (Kind::Documents, true) if is_changed => format!("&mut {}", list.code),
            (Kind::Documents, true) => {
                body = passed(&body, &name);
                format!("&{}", list.code)
            }
            (Kind::Documents, false) => list.code.clone(),
            _ => {
                let own = self.reference(list)?;
                let root = own.split(".prop(").next().unwrap_or(&own);
                let is_changed = ["assign(", "assign_at(", "append(", "shift_remove("]
                    .iter()
                    .any(|method| body.contains(&format!("{root}.{method}")))
                    || body.contains(&format!("{root} = "));
                match is_changed {
                    true => format!("{own}.list().cloned().unwrap_or_default()"),
                    false => {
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
        Ok(format!("for {name} in {list} {{\n{body}\n}}"))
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
        let list = self.value(&statement.right)?;
        self.each(&list, &declarator.id, |own| {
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
        let [parameter] = source.parameters.items.as_slice() else {
            return stop("counts the items of a list");
        };
        let list = self.value(&callee.object)?;
        self.each(&list, &parameter.pattern, |own| {
            own.is_in_loop = false;
            match source.body {
                Body::Statements(statements) => own.statements(statements, None, None),
                Body::Value(value) => Ok(own.effect(value)?.unwrap_or_default()),
            }
        })
        .map(Some)
    }

    pub fn mapped(&mut self, list: &Term, source: &Source<'a>) -> Result<Term> {
        let [parameter] = source.parameters.items.as_slice() else {
            return stop("counts the items of a list");
        };
        let name = self.name("items");
        let code = self.each(list, &parameter.pattern, |own| {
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
        let [result, item] = source.parameters.items.as_slice() else {
            return stop("counts the items of a list");
        };
        let Some(result) = result.pattern.get_binding_identifier() else {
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
        let code = self.each(list, &item.pattern, |own| {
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
