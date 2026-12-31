use oxc::{
    ast::ast::{
        Argument, ArrayExpression, ArrayExpressionElement, BindingPattern, CallExpression,
        Expression, Statement, UnaryOperator, VariableDeclaration, VariableDeclarationKind,
    },
    span::GetSpan,
    syntax::operator::UpdateOperator,
};
use serde_json::Value;

use super::{
    Body, Kind, Local, MAYBE_PARAMS, Output, Part, Result, Stop, Term, Translator,
    blocks::statements,
    callbacks::only_expressions,
    calls::is_plain,
    ends, inside, is_whole,
    limits::is_controller,
    loops::{CONTINUE_EACH, breaks},
    mentions,
    operations::FILE_PART,
    packages::Package,
    part, source_of,
    states::has_state,
    stop,
    values::{bare, boolean},
    waits,
};
use crate::rust::{quote, snake};

impl<'a> Translator<'_, 'a> {
    pub fn block(
        &mut self,
        statements: &'a [Statement<'a>],
        tail: Option<Output>,
    ) -> Result<String> {
        self.statements(statements, tail, tail)
    }

    pub fn statements(
        &mut self,
        statements: &'a [Statement<'a>],
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<String> {
        let tried = std::mem::take(&mut self.tried);
        let lines = self.lines(statements, output, tail);
        self.tried = tried;
        lines
    }

    fn lines(
        &mut self,
        statements: &'a [Statement<'a>],
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<String> {
        let mut lines = Vec::new();
        self.declare_functions(statements);
        let end = tail;
        let mut is_done = false;
        for (at, statement) in statements.iter().enumerate() {
            if std::mem::take(&mut is_done) {
                continue;
            }
            self.tried.clear();
            if self.ends_limit(statement) {
                continue;
            }
            let is_last = at + 1 == statements.len();
            let tail = end.filter(|_| is_last);
            match statement {
                Statement::ReturnStatement(statement) => {
                    let Some(output) = output else {
                        return stop("returns early");
                    };
                    if let Some(argument) = &statement.argument {
                        lines.extend(self.begin(argument)?);
                    }
                    if output == Output::Next {
                        let code = self.collected(statement.argument.as_ref())?;
                        lines.extend(Some(code).filter(|code| !code.is_empty()));
                        if tail.is_none() {
                            lines.push(match (&self.jumps.skips, self.jumps.can_continue) {
                                (Some(label), _) => format!("break '{label};"),
                                (None, true) => CONTINUE_EACH.into(),
                                (None, false) => "continue;".into(),
                            });
                        }
                        return Ok(lines.join("\n"));
                    }
                    let code = match &statement.argument {
                        Some(argument) => self.output(argument, output)?,
                        None => self.nothing(output)?,
                    };
                    lines.push(match (tail, code.as_str()) {
                        (Some(_), _) => inside(&code).map(Into::into).unwrap_or(code),
                        (None, "()") => "return;".into(),
                        (None, code) if let Some((first, last)) = last_line(code) => {
                            format!("{first}\nreturn {last};")
                        }
                        (None, _) => format!("return {code};"),
                    });
                    return Ok(lines.join("\n"));
                }
                Statement::ThrowStatement(statement) => {
                    if !self.mode.throws {
                        return Err(Stop::Throws);
                    }
                    let error = self.error(&statement.argument)?;
                    lines.push(match tail {
                        None | Some(Output::Next) => format!("return Err({error});"),
                        Some(_) => format!("Err({error})"),
                    });
                    return Ok(lines.join("\n"));
                }
                Statement::IfStatement(statement) => {
                    if output == Some(Output::Response)
                        && let Some(code) = self.early_response(statement)?
                    {
                        lines.push(code);
                        continue;
                    }
                    if let Some(code) = self.without_nothing(statement, output)? {
                        lines.push(code);
                        continue;
                    }
                    let test = self.condition(&statement.test)?;
                    let yes = branch(&statement.consequent);
                    let no = statement.alternate.as_ref().map(branch);
                    if let Some(test) = test.as_constant() {
                        let taken = if test { Some(yes) } else { no };
                        let Some(taken) = taken else {
                            continue;
                        };
                        let tail = if ends(taken) { end } else { tail };
                        lines.push(self.statements(taken, output, tail)?);
                        if ends(taken) || tail.is_some() {
                            return Ok(lines.join("\n"));
                        }
                        continue;
                    }
                    let own_tail = match &no {
                        Some(_) => tail,
                        None => None,
                    };
                    let locals = self.locals.clone();
                    let yes_code = self.statements(yes, output, own_tail)?;
                    if ends(yes) {
                        self.locals = locals;
                        if no.is_none() {
                            self.without_response(&statement.test);
                        }
                    }
                    let is_left_out = yes_code.is_empty() && !yes.is_empty() && no.is_none();
                    if is_left_out && !self.may_act(&statement.test) {
                        continue;
                    }
                    let mut code = format!("if {} {{\n{yes_code}\n}}", test.into_test());
                    if let Some(no) = no {
                        let no_code = self.statements(no, output, own_tail)?;
                        code.push_str(&match no {
                            [Statement::IfStatement(_)] if no_code.is_empty() => String::new(),
                            [Statement::IfStatement(_)] => format!(" else {no_code}"),
                            _ => format!(" else {{\n{no_code}\n}}"),
                        });
                        if own_tail.is_some() {
                            lines.push(code);
                            return Ok(lines.join("\n"));
                        }
                    }
                    lines.push(code);
                }
                Statement::BlockStatement(block) => {
                    lines.push(self.statements(&block.body, output, tail)?);
                    if ends(&block.body) || tail.is_some() {
                        return Ok(lines.join("\n"));
                    }
                }
                Statement::VariableDeclaration(declaration) => {
                    if !self.is_like_let(declaration) && !self.is_gap_at(declaration.span) {
                        return Err(Stop::Reason(self.at("uses `var`", declaration.span)));
                    }
                    let next = statements.get(at + 1);
                    if self.tried_value(declaration, next, output, &mut lines)? {
                        is_done = true;
                        continue;
                    }
                    for declarator in &declaration.declarations {
                        if self.belongs_to_limit(&declarator.id) {
                            continue;
                        }
                        if let Some(init) = &declarator.init {
                            lines.extend(self.begin(init)?);
                        }
                        if let BindingPattern::BindingIdentifier(identifier) = &declarator.id {
                            let symbol = identifier.symbol_id();
                            if matches!(
                                self.locals.get(&symbol),
                                Some(Local::Function(_) | Local::OwnFunction(_))
                            ) {
                                continue;
                            }
                            let scoping = self.project.files[self.file].semantic.scoping();
                            if scoping.symbol_is_mutated(symbol)
                                || self.is_changed(symbol)
                                || self.is_address_changed(symbol)
                                || self.moved.contains_key(&declaration.span.start)
                            {
                                let start = lines.len();
                                self.declare_variable(
                                    identifier,
                                    declarator.init.as_ref(),
                                    &mut lines,
                                )?;
                                self.check_copies(&declarator.id, &lines[start..])?;
                                self.share(identifier, &mut lines)?;
                                if let Some(moved) = self.moved.remove(&declaration.span.start) {
                                    self.declared_store(&declarator.id, moved)?;
                                }
                                continue;
                            }
                            if let Some(init) = &declarator.init
                                && (self.project.uses_sql
                                    && self.declare_sql_parts(identifier, init, &mut lines)?
                                    || self.declare_options(identifier, init, &mut lines)?)
                            {
                                continue;
                            }
                        }
                        if let (BindingPattern::ArrayPattern(pattern), Some(value)) =
                            (&declarator.id, &declarator.init)
                            && let Some(array) = all_elements(value)
                            && pattern.rest.is_none()
                            && pattern.elements.len() <= array.elements.len()
                        {
                            for (pattern, value) in pattern.elements.iter().zip(&array.elements) {
                                let Some(value) = value.as_expression() else {
                                    return stop("takes a list apart");
                                };
                                let Some(pattern) = pattern.as_binding_pattern() else {
                                    if self.may_act(value) {
                                        lines.extend(self.awaited_effect(value)?);
                                    }
                                    continue;
                                };
                                let term = self.awaited(value);
                                let term = self.unless_lost((self, pattern), value, term)?;
                                let term = self.declare(pattern, term, &mut lines);
                                self.bind_here(pattern, term, &mut lines);
                            }
                            for value in &array.elements[pattern.elements.len()..] {
                                match value.as_expression() {
                                    Some(value) if self.may_act(value) => {
                                        lines.extend(self.awaited_effect(value)?);
                                    }
                                    Some(_) => {}
                                    None => return stop("takes a list apart"),
                                }
                            }
                            continue;
                        }
                        if let Some(value) = &declarator.init
                            && self.keeps_maker(&declarator.id, value)
                        {
                            continue;
                        }
                        if let Some(value) = &declarator.init
                            && self.is_unused(&declarator.id)
                            && self.may_act(value)
                        {
                            let names = self.names.clone();
                            match self.effect(value) {
                                Ok(line) => {
                                    lines.extend(line.filter(|line| !line.is_empty()));
                                    continue;
                                }
                                Err(Stop::Reason(_)) => self.names = names,
                                Err(stop) => return Err(stop),
                            }
                        }
                        let term = match &declarator.init {
                            Some(value) => {
                                let date = match &declarator.id {
                                    BindingPattern::BindingIdentifier(name) => {
                                        self.compared_date(name.symbol_id(), value)?
                                    }
                                    _ => None,
                                };
                                let term = match date {
                                    Some(date) => Ok(date),
                                    None => self.any_value(value),
                                };
                                self.unless_lost((self, &declarator.id), value, term)?
                            }
                            None => stop("declares a variable without a value"),
                        };
                        let start = lines.len();
                        if let Ok(parts) = &term
                            && parts.kind == Kind::Several
                        {
                            self.declare_several(&declarator.id, parts, &mut lines)?;
                            self.check_copies(&declarator.id, &lines[start..])?;
                            continue;
                        }
                        let term = match term {
                            Ok(term) if self.acts(&term) && self.is_unused(&declarator.id) => {
                                lines.push(term.into_line());
                                continue;
                            }
                            term => self.declare(&declarator.id, term, &mut lines),
                        };
                        self.bind_here(&declarator.id, term, &mut lines);
                        self.check_copies(&declarator.id, &lines[start..])?;
                        if let BindingPattern::BindingIdentifier(identifier) = &declarator.id {
                            self.share(identifier, &mut lines)?;
                        }
                        if let (BindingPattern::ObjectPattern(_), Some(value)) =
                            (&declarator.id, &declarator.init)
                        {
                            self.follow_parts(&declarator.id, value, &[])?;
                        }
                        if let Some(moved) = self.moved.remove(&declaration.span.start) {
                            self.declared_store(&declarator.id, moved)?;
                        }
                    }
                }
                Statement::ExpressionStatement(statement)
                    if self.stored.contains(&statement.span.start) => {}
                Statement::ExpressionStatement(statement) => {
                    if let Some(code) = self.next_run(&statement.expression)? {
                        lines.push(code);
                        return Ok(lines.join("\n"));
                    }
                    let moved = self.moved.remove(&statement.span.start);
                    let targets = match &moved {
                        Some(moved) => {
                            let (line, targets) =
                                self.before_store(&statement.expression, moved)?;
                            lines.extend(line);
                            targets
                        }
                        None => Vec::new(),
                    };
                    let line = self.effect(&statement.expression)?;
                    lines.extend(line.filter(|line| !line.is_empty()));
                    self.after_store(moved.unwrap_or_default(), targets);
                }
                Statement::EmptyStatement(_) | Statement::FunctionDeclaration(_) => {}
                Statement::ContinueStatement(statement) => {
                    lines.push(self.jump("continue", statement.label.as_ref())?);
                    return Ok(lines.join("\n"));
                }
                Statement::BreakStatement(statement) => {
                    lines.push(self.jump("break", statement.label.as_ref())?);
                    return Ok(lines.join("\n"));
                }
                Statement::LabeledStatement(statement) => {
                    lines.push(self.labelled(statement, output)?);
                }
                Statement::ForInStatement(statement) => lines.push(self.for_in(statement, output)?),
                Statement::DoWhileStatement(statement) => {
                    let body = self.looped(branch(&statement.body), output)?;
                    if body.contains("continue") {
                        return stop("continues a `do` loop");
                    }
                    let test = self.condition(&statement.test)?.negate().into_test();
                    lines.push(format!("loop {{\n{body}\nif {test} {{\nbreak;\n}}\n}}"));
                }
                Statement::ForOfStatement(statement) => lines.push(self.for_of(statement, output)?),
                Statement::ForStatement(statement) => {
                    lines.push(self.for_any(statement, output)?);
                    if statement.test.is_none() && !breaks(&statement.body, true) {
                        return Ok(lines.join("\n"));
                    }
                }
                Statement::WhileStatement(statement) => {
                    let test = self.condition(&statement.test)?;
                    let body = self.looped(branch(&statement.body), output)?;
                    if test.as_constant().is_none() && waits(&body) && has_state(test.code()) {
                        let test = self.condition(&statement.test)?.negate().into_test();
                        lines.push(format!("loop {{\nif {test} {{\nbreak;\n}}\n{body}\n}}"));
                        continue;
                    }
                    if test.as_constant() == Some(true) {
                        let is_endless = !breaks(&statement.body, true);
                        lines.push(format!("loop {{\n{body}\n}}"));
                        if is_endless {
                            return Ok(lines.join("\n"));
                        }
                        continue;
                    }
                    lines.push(format!("while {} {{\n{body}\n}}", test.into_code()));
                }
                Statement::SwitchStatement(statement) => {
                    let (code, is_done) = self.switch(statement, output, tail)?;
                    lines.push(code);
                    if is_done {
                        return Ok(lines.join("\n"));
                    }
                }
                Statement::TryStatement(statement) => {
                    let (code, is_done) = self.try_catch(statement, output, tail)?;
                    lines.push(code);
                    if is_done {
                        return Ok(lines.join("\n"));
                    }
                }
                other if self.is_gap_at(other.span()) => {}
                other => {
                    let reason = format!("uses {}", self.snippet(other));
                    return Err(Stop::Reason(self.at(reason, other.span())));
                }
            }
        }
        if let Some(output) = tail {
            let nothing = self.nothing(output)?;
            if nothing != "()" {
                lines.push(nothing);
            }
        }
        Ok(lines.join("\n"))
    }

    pub fn is_like_let(&self, declaration: &VariableDeclaration<'a>) -> bool {
        if declaration.kind != VariableDeclarationKind::Var {
            return true;
        }
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let block = nodes.parent_kind(declaration.node_id()).span();
        let mut names = declaration
            .declarations
            .iter()
            .flat_map(|own| own.id.get_binding_identifiers());
        names.all(|name| {
            let symbol = name.symbol_id();
            semantic.scoping().symbol_redeclarations(symbol).is_empty()
                && semantic.symbol_references(symbol).all(|reference| {
                    let at = semantic.reference_span(reference).start;
                    (declaration.span.start..block.end).contains(&at)
                })
        })
    }

    fn declare_functions(&mut self, statements: &'a [Statement<'a>]) {
        let semantic = &self.project.files[self.file].semantic;
        let mut functions = Vec::new();
        for statement in statements {
            match statement {
                Statement::FunctionDeclaration(function) => {
                    let id = function.id.as_ref();
                    functions.extend(id.map(|id| (id.symbol_id(), function.node_id())));
                }
                Statement::VariableDeclaration(declaration) => {
                    for declarator in &declaration.declarations {
                        let node = match declarator
                            .init
                            .as_ref()
                            .map(Expression::get_inner_expression)
                        {
                            Some(Expression::ArrowFunctionExpression(arrow)) => arrow.node_id(),
                            Some(Expression::FunctionExpression(function)) => function.node_id(),
                            _ => continue,
                        };
                        let id = declarator.id.get_binding_identifier();
                        functions.extend(id.map(|id| (id.symbol_id(), node)));
                    }
                }
                _ => {}
            }
        }
        for (symbol, node) in functions {
            if !semantic.scoping().symbol_is_mutated(symbol)
                && let Some(source) = source_of(semantic.nodes().kind(node))
            {
                let local = match self.calls_itself(self.file, &source) {
                    true => Local::OwnFunction(source),
                    false => Local::Function(source),
                };
                self.locals.insert(symbol, local);
            }
        }
    }

    fn check_copies(&self, pattern: &BindingPattern<'a>, lines: &[String]) -> Result<()> {
        let is_declared = |code: &str| {
            let mut names = lines.iter().filter_map(|line| line.strip_prefix("let "));
            names.any(|line| {
                let rest = line.strip_prefix(code);
                rest.is_some_and(|rest| rest.starts_with([' ', ':']))
            })
        };
        for name in pattern.get_binding_identifiers() {
            let symbol = name.symbol_id();
            if let Some(Local::Term(term)) = self.locals.get(&symbol)
                && !self.aliases.contains_key(&symbol)
                && is_declared(&term.code)
            {
                self.check_copy(symbol)?;
            }
        }
        Ok(())
    }

    pub fn bind_here(
        &mut self,
        pattern: &BindingPattern<'a>,
        term: Result<Term>,
        lines: &mut Vec<String>,
    ) {
        let first = std::mem::take(&mut self.first);
        self.bind(pattern, term);
        lines.extend(std::mem::replace(&mut self.first, first));
    }

    pub fn declare(
        &mut self,
        pattern: &BindingPattern<'a>,
        term: Result<Term>,
        lines: &mut Vec<String>,
    ) -> Result<Term> {
        let name = match pattern {
            BindingPattern::BindingIdentifier(identifier) => identifier.name.as_str(),
            _ => "source",
        };
        term.map(|term| {
            let path = Some(term.known.clone()).filter(Value::is_string);
            let own = self.declare_as(name, term, lines);
            Term {
                known: path.unwrap_or(own.known),
                ..own
            }
        })
    }

    pub fn declare_as(&mut self, name: &str, term: Term, lines: &mut Vec<String>) -> Term {
        let changes = self.reassigned.iter().any(|own| mentions(&term.code, own))
            || self.mode.copied.contains(&snake(name))
            || self.is_renewed_later(&term);
        let term = match term.kind {
            Kind::Bytes => match self.bytes(&term) {
                Ok(code) => Term::new(code, Kind::Raw),
                Err(_) => term,
            },
            _ => term,
        };
        if term.kind == Kind::Undefined && !term.is_nothing() {
            lines.push(format!("{};", term.code));
            return Term::undefined();
        }
        let is_free = term.is_place
            && !changes
            && !(matches!(term.kind, Kind::Json) && term.code.matches(".prop(").count() > 1)
            || term.kind == Kind::BigInt && !term.constant.is_null()
            || matches!(
                term.kind,
                Kind::Collator
                    | Kind::Constant
                    | Kind::Data
                    | Kind::Pattern
                    | Kind::Translate
                    | Kind::Undefined
            );
        if is_free {
            return term;
        }
        let name = self.name(match (term.kind, name) {
            (Kind::Choice, "source") => "choice",
            _ => name,
        });
        let is_borrowed = matches!(term.kind, Kind::Json) && (changes || !term.is_place);
        let (code, kind) = match is_borrowed {
            true => (format!("{}.cloned()", term.code), Kind::Owned),
            false if changes && term.code.starts_with(FILE_PART) => {
                (format!("{}.map(str::to_string)", term.code), term.kind)
            }
            false if changes && term.is_place => (format!("{}.clone()", term.code), term.kind),
            false => (term.code.clone(), term.kind),
        };
        let is_copy = match kind {
            Kind::Choice | Kind::Text => code.ends_with("\" })") || code.ends_with("\",\n})"),
            Kind::Optional => code.ends_with(".first()") || code.ends_with(".last()"),
            Kind::Scalar => code.ends_with(".length()"),
            _ => false,
        };
        if is_copy {
            self.copies.insert(name.clone());
        }
        if term.code.contains(".context.get(") || term.code.starts_with("args.args.arg(") {
            self.origins.push((name.clone(), term.code.clone()));
        }
        lines.push(format!("let {name} = {};", bare(&code)));
        match kind {
            Kind::Bool => boolean(name),
            Kind::Answer | Kind::Choice | Kind::Dated | Kind::Fields(_) => Term {
                constant: term.constant,
                ..Term::place(name, kind)
            },
            Kind::Json => Term::new(name, kind),
            _ => Term::place(name, kind),
        }
    }

    pub fn effect(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        if self.is_gap(expression) {
            return Ok(None);
        }
        let effect = self.effect_of(expression);
        effect.map_err(|stop| self.placed(stop, expression))
    }

    fn effect_of(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        match expression.get_inner_expression() {
            Expression::AssignmentExpression(assignment) => self.assignment(assignment).map(Some),
            Expression::UpdateExpression(update) => {
                let by = match update.operator {
                    UpdateOperator::Increment => 1,
                    UpdateOperator::Decrement => -1,
                };
                self.step(&update.argument, by).map(Some)
            }
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::Delete => {
                if let Some(code) = self.unset_transaction(unary)? {
                    return Ok(Some(code));
                }
                let target = match part(&unary.argument) {
                    Some(Part::Static(member)) => {
                        let key = quote(member.property.name.as_str());
                        self.target(&member.object, vec![key])?
                    }
                    Some(Part::Computed(member)) => {
                        let key = self.key(&member.expression)?;
                        self.target(&member.object, vec![key])?
                    }
                    _ => return stop(format!("uses {}", self.snippet(expression))),
                };
                self.unset(target).map(Some)
            }
            Expression::SequenceExpression(sequence) => {
                let mut lines = Vec::new();
                for expression in &sequence.expressions {
                    lines.extend(self.effect(expression)?);
                }
                Ok(Some(lines.join("\n")))
            }
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::Void => {
                self.effect(&unary.argument)
            }
            Expression::AwaitExpression(awaited) => self.awaited_effect(&awaited.argument),
            Expression::NewExpression(_) if self.try_out(|own| own.error(expression)).is_ok() => {
                Ok(Some(String::new()))
            }
            Expression::NewExpression(_) => match self.value(expression)? {
                term if term.code.ends_with('?') => Ok(Some(format!("{};", term.code))),
                _ => stop(format!("uses {}", self.snippet(expression))),
            },
            _ => match part(expression) {
                Some(Part::Call(call)) => {
                    self.check_given(call)?;
                    let first = self.begin(expression)?;
                    let effect = match self.try_effect(call) {
                        Err(Stop::Reason(reason)) => match self.started(expression, call)? {
                            Some(code) => Some(code),
                            None => return stop(reason),
                        },
                        result => result?,
                    };
                    Ok(match (first, effect) {
                        (Some(first), Some(effect)) => Some(format!("{first}\n{effect}")),
                        (first, effect) => first.or(effect),
                    })
                }
                Some(Part::Static(_)) => {
                    let term = self.value(expression)?;
                    Ok(self.is_effect(&term).then(|| format!("{};", term.code)))
                }
                _ => stop(format!("uses {}", self.snippet(expression))),
            },
        }
    }

    pub fn awaited_effect(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        let Some(Part::Call(call)) = part(expression) else {
            let term = self.awaited(expression)?;
            return Ok(self.is_effect(&term).then(|| format!("{};", term.code)));
        };
        self.check_given(call)?;
        if self.snippet(&call.callee) == "`Promise.all`"
            && let Some(first) = Self::first_argument(call)
        {
            return self.all_effects(first).map(Some);
        }
        if matches!(self.package_of(&call.callee), Some((Package::Sentry, _))) {
            return self.call_effect(call);
        }
        if self.package_function(&call.callee).as_deref() == Some("addDataAndFileToRequest")
            && let Some(first) = Self::first_argument(call)
        {
            let req = self.value(first)?;
            return match req.kind == Kind::Request && !req.code.contains('.') {
                true => {
                    self.changes = true;
                    Ok(Some(format!("{0} = read_data(&{0}).await?;", req.code)))
                }
                false => stop("reads the body of a request"),
            };
        }
        if let Some(Part::Static(callee)) = part(&call.callee)
            && let [handler] = call.arguments.as_slice()
            && let Some(handler) = handler.as_expression()
        {
            match callee.property.name.as_str() {
                "catch" => return self.rescued_effect(&callee.object, handler).map(Some),
                "finally" => return self.finished_effect(&callee.object, handler).map(Some),
                "then" => return self.followed(&callee.object, handler).map(Some),
                _ => {}
            }
        }
        if let Some(code) = self.own_effect(call, true)? {
            return Ok(Some(code));
        }
        let term = self.awaited(expression)?;
        let code = term.code.strip_prefix("json!(");
        let code = code.and_then(|code| code.strip_suffix(')'));
        Ok(self
            .is_effect(&term)
            .then(|| format!("{};", code.unwrap_or(&term.code))))
    }

    fn is_effect(&self, term: &Term) -> bool {
        term.code.contains(".await") || self.acts(term)
    }

    fn all_effects(&mut self, list: &Expression<'a>) -> Result<String> {
        if let Expression::ArrayExpression(array) = list.get_inner_expression() {
            let mut lines = Vec::new();
            for element in &array.elements {
                if let ArrayExpressionElement::SpreadElement(all) = element {
                    lines.push(self.all_effects(&all.argument)?);
                    continue;
                }
                let Some(element) = element.as_expression() else {
                    return stop("leaves out an item of a list");
                };
                lines.extend(self.awaited_effect(element)?);
            }
            return Ok(lines.join("\n"));
        }
        if let Some(Part::Call(call)) = part(list)
            && let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "map"
            && let Some(first) = Self::first_argument(call)
            && self.is_own_function(first)
        {
            let list = self.value(&callee.object)?;
            return self.each_called(&list, first);
        }
        if let Some(Part::Call(call)) = part(list)
            && let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "map"
            && let Some(source) =
                Self::first_argument(call).and_then(|first| self.function_at(first))
        {
            let list = self.value(&callee.object)?;
            return self.each(&list, &source.patterns(), |own, _| {
                own.visit(source.body, None, false)
            });
        }
        let term = self.all_of(list)?;
        Ok(match self.is_effect(&term) {
            true => format!("{};", term.code),
            false => String::new(),
        })
    }

    fn own_effect(
        &mut self,
        call: &CallExpression<'a>,
        is_awaited: bool,
    ) -> Result<Option<String>> {
        self.while_called(call, |own| own.effect_of_own(call, is_awaited))
    }

    fn effect_of_own(
        &mut self,
        call: &CallExpression<'a>,
        is_awaited: bool,
    ) -> Result<Option<String>> {
        if !is_plain(&call.callee)
            && !self.is_own_member(&call.callee)
            && !self.is_made(&call.callee)
            || self.is_global(&call.callee)
            || self.package_function(&call.callee).is_some()
        {
            return Ok(None);
        }
        if let Some((_, work)) = self.given_term(&call.callee) {
            if work.is_async && !work.is_later && !is_awaited {
                return stop(format!("does not wait for {}", self.snippet(&call.callee)));
            }
            return Ok(Some(format!("{};", self.call(call)?.code)));
        }
        let is_waited_for = is_awaited || !self.is_shared_call(call);
        if (is_waited_for || !matches!(self.helper(call), Ok((_, source)) if source.is_async))
            && let Some(term) = self.call_own(call)?
        {
            return Ok(Some(format!("{};", term.code)));
        }
        let calls = format!("calls {}", self.snippet(&call.callee));
        let (mut inner, source) = match self.helper(call) {
            Err(Stop::Reason(reason)) if reason.is(&calls) => return Ok(None),
            helper => helper?,
        };
        if source.is_async && !is_awaited {
            return stop(format!("does not wait for {}", self.snippet(&call.callee)));
        }
        let code = match source.body {
            Body::Value(value) if is_awaited => {
                inner.awaited_effect(value).map(Option::unwrap_or_default)
            }
            body => inner.quiet_steps(body),
        };
        if matches!(&code, Err(Stop::Reason(reason)) if reason.is("returns early")) {
            let term = self.own_steps(call, source.gives())?;
            return Ok(Some(format!("{};", term.code)));
        }
        let code = code.map_err(|stop| self.inside_of(call, stop))?;
        let code = inner.with_first(code);
        self.absorb(inner);
        Ok(Some(match statements(&code).as_slice() {
            [only] if !only.starts_with("let ") => only.to_string(),
            _ => format!("{{\n{code}\n}}"),
        }))
    }

    fn try_effect(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let names = self.names.clone();
        let result = self.call_effect(call);
        if result.is_err() {
            self.names = names;
        }
        result
    }

    fn call_effect(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        if self.is_skipped(call) {
            return Ok(None);
        }
        if let Some(chosen) = self.chosen_call(call) {
            return self.call_effect(&chosen);
        }
        if self.is_made(&call.callee)
            && let Some(code) = self.own_effect(call, false)?
        {
            return Ok(Some(code));
        }
        if let Some(code) = self.log(call)? {
            return Ok(Some(code));
        }
        if self.snippet(&call.callee) == "`process.exit`" {
            let code = match call.arguments.first().and_then(Argument::as_expression) {
                Some(code) => self.value(code)?.constant.as_i64(),
                None => Some(0),
            };
            return match code {
                Some(code) => Ok(Some(format!("std::process::exit({code});"))),
                None => stop("ends the program with a computed code"),
            };
        }
        if self.is_global_member(&call.callee) && self.snippet(&call.callee) == "`JSON.parse`"
            || self.is_global(&call.callee) && self.snippet(&call.callee).starts_with("`decodeURI")
        {
            return Ok(Some(format!("{};", self.call(call)?.code)));
        }
        if matches!(
            self.package_of(&call.callee),
            Some((Package::Fs(_) | Package::Sentry, _))
        ) && let Some(term) = self.package_call(call)?
        {
            return Ok(Some(match term.kind {
                Kind::Constant => String::new(),
                _ => format!("{};", term.code),
            }));
        }
        if let Some(code) = self.for_each(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.timer_change(call)? {
            return Ok(Some(code));
        }
        if let Some(name @ ("revalidatePath" | "revalidateTag")) =
            self.package_function(&call.callee).as_deref()
        {
            return self.revalidate(name, call).map(Some);
        }
        if let Some(code) = self.sql_push(call)? {
            return Ok(Some(code));
        }
        if let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "push"
            && !self.holds_issues(&callee.object)
        {
            let mut lines = Vec::new();
            let list = self.target(&callee.object, Vec::new())?;
            for item in &call.arguments {
                lines.push(match item {
                    Argument::SpreadElement(items) => self.append(&list, &items.argument, true)?,
                    item => self.append(&list, item.to_expression(), false)?,
                });
            }
            return Ok(Some(lines.join("\n")));
        }
        if self.snippet(&call.callee) == "`Object.assign`" && self.is_global_member(&call.callee) {
            return self.assign_all(call).map(Some);
        }
        if let Some(code) = self.mark_change(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.collection_change(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.hash_change(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.date_change(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.rearrangement(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.own_effect(call, false)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.params_change(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.schema_effect(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.response_header_change(call)? {
            return Ok(Some(code));
        }
        self.header_change(call)
    }

    fn timer_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let name = self.snippet(&call.callee);
        if self.clears_limit(call) {
            return Ok(Some(String::new()));
        }
        if self.is_global(&call.callee) && matches!(&*name, "`clearInterval`" | "`clearTimeout`") {
            let Some(timer) = Self::first_argument(call) else {
                return Ok(Some(String::new()));
            };
            let timer = self.value(timer)?;
            let timer = self.by_reference(&timer)?;
            return Ok(Some(format!("clear_timer({timer});")));
        }
        if let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "abort"
            && call.arguments.is_empty()
            && let Ok(controller) = self.value(&callee.object)
            && is_controller(&controller)
        {
            return Ok(Some(format!("{}.abort();", controller.code)));
        }
        if let Some(Part::Static(callee)) = part(&call.callee)
            && matches!(callee.property.name.as_str(), "ref" | "unref")
            && call.arguments.is_empty()
        {
            return match part(&callee.object) {
                Some(Part::Call(timer)) if self.is_global(&timer.callee) => {
                    self.effect(&callee.object)
                }
                _ => {
                    let timer = self.value(&callee.object)?;
                    let is_known = matches!(timer.kind, Kind::Integer | Kind::Owned);
                    match is_known && timer.is_place {
                        true => Ok(Some(String::new())),
                        false => stop(format!("calls {name}")),
                    }
                }
            };
        }
        Ok(None)
    }

    fn revalidate(&mut self, name: &str, call: &CallExpression<'a>) -> Result<String> {
        let Some(arguments) = only_expressions(&call.arguments) else {
            return stop(format!("calls `{name}`"));
        };
        let mut given = vec![match &self.request {
            Some(own) if self.given.contains_key(own) => own.clone(),
            Some(own) => format!("&{own}"),
            None => "None::<&Req>".into(),
        }];
        for argument in &arguments {
            let term = self.value(argument)?;
            given.push(self.by_reference(&term)?);
        }
        let end = match arguments.len() {
            1 => "",
            2 => "_as",
            _ => return stop(format!("calls `{name}`")),
        };
        Ok(format!("{}{end}({});", snake(name), given.join(", ")))
    }

    fn params_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let (Some(Part::Static(callee)), Some(arguments)) =
            (part(&call.callee), only_expressions(&call.arguments))
        else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if !matches!(
            (method, arguments.len()),
            ("append" | "set", 2) | ("delete", 1)
        ) {
            return Ok(None);
        }
        let params = match self.value(&callee.object) {
            Ok(term) if matches!(term.kind, Kind::LinkParams | Kind::Params) => term,
            _ => return Ok(None),
        };
        if params.code.ends_with(MAYBE_PARAMS) {
            return stop("changes an address that can be missing");
        }
        let end = match params.kind == Kind::LinkParams || method == "append" {
            true => "_param",
            false => "",
        };
        self.changed.insert(params.code.clone());
        let mut given = Vec::new();
        for argument in arguments {
            let term = self.value(argument)?;
            given.push(self.by_reference(&term)?);
        }
        Ok(Some(format!(
            "{}.{method}{end}({});",
            params.code,
            given.join(", ")
        )))
    }

    fn header_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let unknown = || stop(format!("calls {}", self.snippet(&call.callee)));
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return unknown();
        };
        let method = match callee.property.name.as_str() {
            "append" => "append",
            "delete" => "remove",
            "set" => "insert",
            _ => return unknown(),
        };
        let mut arguments = call
            .arguments
            .iter()
            .filter_map(|item| item.as_expression());
        let Some(name) = arguments.next() else {
            return unknown();
        };
        let object = self.value(&callee.object)?;
        if object.kind != Kind::Headers || object.code != self.root {
            return stop(format!("calls {}", self.snippet(&call.callee)));
        }
        let Value::String(name) = self.value(name)?.constant else {
            return stop("sets a header by a computed name");
        };
        let name = quote(&name.to_ascii_lowercase());
        self.changes = true;
        if method == "remove" {
            return Ok(Some(format!("headers.remove({name});")));
        }
        let Some(value) = arguments.next() else {
            return stop("sets a header without a value");
        };
        match self.value(value)?.constant {
            Value::String(value) if value.chars().all(|letter| matches!(letter, ' '..='~')) => {
                Ok(Some(format!(
                    "headers.{method}({name}, HeaderValue::from_static({}));",
                    quote(&value)
                )))
            }
            _ => stop("sets a header to a computed value"),
        }
    }
}

fn last_line(code: &str) -> Option<(&str, &str)> {
    let (first, last) = inside(code)?.rsplit_once('\n')?;
    (first.ends_with(';') && is_whole(last)).then_some((first, last))
}

pub fn branch<'a>(statement: &'a Statement<'a>) -> &'a [Statement<'a>] {
    match statement {
        Statement::BlockStatement(block) => &block.body,
        other => std::slice::from_ref(other),
    }
}

pub fn all_elements<'e, 'a>(expression: &'e Expression<'a>) -> Option<&'e ArrayExpression<'a>> {
    match expression.get_inner_expression() {
        Expression::ArrayExpression(array) => Some(array),
        Expression::AwaitExpression(awaited) => {
            let Some(Part::Call(call)) = part(&awaited.argument) else {
                return None;
            };
            let Some(Part::Static(callee)) = part(&call.callee) else {
                return None;
            };
            let is_all = matches!(&callee.object, Expression::Identifier(name) if name.name == "Promise")
                && callee.property.name == "all";
            match call
                .arguments
                .first()?
                .as_expression()?
                .get_inner_expression()
            {
                Expression::ArrayExpression(array) if is_all => Some(array),
                _ => None,
            }
        }
        _ => None,
    }
}
