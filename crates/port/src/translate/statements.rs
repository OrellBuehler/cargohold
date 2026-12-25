use oxc::{
    ast::ast::{
        Argument, ArrayExpression, BindingPattern, CallExpression, Expression, NewExpression,
        Statement, UnaryOperator, VariableDeclaration, VariableDeclarationKind,
    },
    span::GetSpan,
    syntax::operator::UpdateOperator,
};
use serde_json::Value;

use super::{
    Body, Kind, Local, Output, Part, Result, Stop, Term, Translator, ends, inside,
    loops::CONTINUE_EACH,
    mentions, part, source_of, stop,
    values::{Property, bare, boolean},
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
        let mut lines = Vec::new();
        self.declare_functions(statements);
        for (at, statement) in statements.iter().enumerate() {
            let is_last = at + 1 == statements.len();
            let tail = tail.filter(|_| is_last);
            match statement {
                Statement::ReturnStatement(statement) => {
                    let Some(output) = output else {
                        return stop("returns early");
                    };
                    if output == Output::Next {
                        let code = self.collected(statement.argument.as_ref())?;
                        lines.extend(Some(code).filter(|code| !code.is_empty()));
                        if tail.is_none() {
                            lines.push(match self.jumps.can_continue {
                                true => CONTINUE_EACH.into(),
                                false => "continue;".into(),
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
                    let test = self.condition(&statement.test)?;
                    let yes = branch(&statement.consequent);
                    let no = statement.alternate.as_ref().map(branch);
                    if let Some(test) = test.as_constant() {
                        let taken = if test { Some(yes) } else { no };
                        let Some(taken) = taken else {
                            continue;
                        };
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
                    let yes_code = self.statements(yes, output, own_tail)?;
                    let mut code = format!("if {} {{\n{yes_code}\n}}", test.into_code());
                    if let Some(no) = no {
                        let no_code = self.statements(no, output, own_tail)?;
                        code.push_str(&match no {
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
                    if !self.is_like_let(declaration) {
                        return stop("uses `var`");
                    }
                    for declarator in &declaration.declarations {
                        if let BindingPattern::BindingIdentifier(identifier) = &declarator.id {
                            let symbol = identifier.symbol_id();
                            if matches!(
                                self.locals.get(&symbol),
                                Some(Local::Function(_) | Local::OwnFunction(_))
                            ) {
                                continue;
                            }
                            let scoping = self.project.files[self.file].semantic.scoping();
                            if scoping.symbol_is_mutated(symbol) || self.is_changed(symbol) {
                                self.declare_variable(
                                    identifier,
                                    declarator.init.as_ref(),
                                    &mut lines,
                                )?;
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
                                let (Some(pattern), Some(value)) =
                                    (pattern.as_binding_pattern(), value.as_expression())
                                else {
                                    return stop("takes a list apart");
                                };
                                let term = self.awaited(value);
                                let term = self.declare(pattern, term, &mut lines);
                                self.bind_here(pattern, term, &mut lines);
                            }
                            continue;
                        }
                        let term = match &declarator.init {
                            Some(value) => match self.value(value) {
                                Err(stop) if !matches!(stop, Stop::Reason(_)) => return Err(stop),
                                term => term,
                            },
                            None => stop("declares a variable without a value"),
                        };
                        let term = self.declare(&declarator.id, term, &mut lines);
                        self.bind_here(&declarator.id, term, &mut lines);
                        if let (BindingPattern::ObjectPattern(_), Some(value)) =
                            (&declarator.id, &declarator.init)
                        {
                            self.follow_parts(&declarator.id, value, &[]);
                        }
                    }
                }
                Statement::ExpressionStatement(statement) => {
                    let line = self.effect(&statement.expression)?;
                    lines.extend(line.filter(|line| !line.is_empty()));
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
                    let test = self.condition(&statement.test)?.negate().into_code();
                    lines.push(format!("loop {{\n{body}\nif {test} {{\nbreak;\n}}\n}}"));
                }
                Statement::ForOfStatement(statement) => lines.push(self.for_of(statement, output)?),
                Statement::ForStatement(statement) => {
                    lines.push(self.for_any(statement, output)?);
                }
                Statement::WhileStatement(statement) => {
                    let test = self.condition(&statement.test)?;
                    let body = self.looped(branch(&statement.body), output)?;
                    if test.as_constant() == Some(true) {
                        let is_endless = !body.contains("break");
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
                other => {
                    return stop(format!("uses {}", self.snippet(other)));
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
        term.map(|term| self.declare_as(name, term, lines))
    }

    pub fn declare_as(&mut self, name: &str, term: Term, lines: &mut Vec<String>) -> Term {
        let changes = self.reassigned.iter().any(|own| mentions(&term.code, own))
            || self.mode.copied.contains(&snake(name));
        let is_free = term.is_place
            && !changes
            && !(matches!(term.kind, Kind::Json) && term.code.matches(".prop(").count() > 1)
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
        let name = self.name(name);
        let is_borrowed = matches!(term.kind, Kind::Json) && (changes || !term.is_place);
        let (code, kind) = match is_borrowed {
            true => (format!("{}.cloned()", term.code), Kind::Owned),
            false if changes && term.is_place => (format!("{}.clone()", term.code), term.kind),
            false => (term.code.clone(), term.kind),
        };
        lines.push(format!("let {name} = {};", bare(&code)));
        match kind {
            Kind::Bool => boolean(name),
            Kind::Json => Term::new(name, kind),
            _ => Term::place(name, kind),
        }
    }

    pub fn effect(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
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
            _ => match part(expression) {
                Some(Part::Call(call)) => match self.try_effect(call) {
                    Err(Stop::Reason(reason)) => match self.started(expression, call)? {
                        Some(code) => Ok(Some(code)),
                        None => stop(reason),
                    },
                    result => result,
                },
                _ => stop(format!("uses {}", self.snippet(expression))),
            },
        }
    }

    pub fn awaited_effect(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        let Some(Part::Call(call)) = part(expression) else {
            let term = self.awaited(expression)?;
            return Ok(is_effect(&term).then(|| format!("{};", term.code)));
        };
        if self.snippet(&call.callee) == "`Promise.all`"
            && let Some(first) = Self::first_argument(call)
        {
            return self.all_effects(first).map(Some);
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
                "then" => return self.followed(&callee.object, handler).map(Some),
                _ => {}
            }
        }
        if let Some(code) = self.own_effect(call, true)? {
            return Ok(Some(code));
        }
        let term = self.awaited(expression)?;
        Ok(is_effect(&term).then(|| format!("{};", term.code)))
    }

    fn all_effects(&mut self, list: &Expression<'a>) -> Result<String> {
        if let Expression::ArrayExpression(array) = list.get_inner_expression() {
            let mut lines = Vec::new();
            for element in &array.elements {
                let Some(element) = element.as_expression() else {
                    return stop("spreads a list");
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
                own.visit(source.body, None)
            });
        }
        stop(format!("waits for {}", self.snippet(list)))
    }

    fn own_effect(
        &mut self,
        call: &CallExpression<'a>,
        is_awaited: bool,
    ) -> Result<Option<String>> {
        if !matches!(&call.callee, Expression::Identifier(_))
            || self.is_global(&call.callee)
            || self.package_function(&call.callee).is_some()
        {
            return Ok(None);
        }
        if let Some(term) = self.call_own(call)? {
            return Ok(Some(format!("{};", term.code)));
        }
        let Ok((mut inner, source)) = self.helper(call) else {
            return Ok(None);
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
        if matches!(&code, Err(Stop::Reason(reason)) if reason == "returns early") {
            let term = self.own_steps(call, source.gives())?;
            return Ok(Some(format!("{};", term.code)));
        }
        let code = code.map_err(|stop| inner.inside_of(call, stop))?;
        let code = inner.with_first(code);
        self.absorb(inner);
        Ok(Some(format!("{{\n{code}\n}}")))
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
        if let Some(code) = self.log(call)? {
            return Ok(Some(code));
        }
        if let Some(code) = self.for_each(call)? {
            return Ok(Some(code));
        }
        if let (Some("revalidatePath" | "revalidateTag"), Some(first)) = (
            self.package_function(&call.callee).as_deref(),
            Self::first_argument(call),
        ) {
            let name = snake(self.snippet(&call.callee).trim_matches('`'));
            let term = self.value(first)?;
            let code = self.by_reference(&term)?;
            return Ok(Some(format!("{name}({code});")));
        }
        if let Some(Part::Static(callee)) = part(&call.callee)
            && callee.property.name == "push"
        {
            let mut lines = Vec::new();
            for item in &call.arguments {
                lines.push(match item {
                    Argument::SpreadElement(items) => {
                        self.append(&callee.object, &items.argument, true)?
                    }
                    item => self.append(&callee.object, item.to_expression(), false)?,
                });
            }
            return Ok(Some(lines.join("\n")));
        }
        if self.snippet(&call.callee) == "`Object.assign`" && self.is_global_member(&call.callee) {
            return self.assign_all(call).map(Some);
        }
        if let Some(code) = self.collection_change(call)? {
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
        if let Some(code) = self.response_header_change(call)? {
            return Ok(Some(code));
        }
        self.header_change(call)
    }

    fn params_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let (Some(Part::Static(callee)), [name, value]) =
            (part(&call.callee), call.arguments.as_slice())
        else {
            return Ok(None);
        };
        let (Some(name), Some(value)) = (name.as_expression(), value.as_expression()) else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        let params = match self.value(&callee.object) {
            Ok(term) if term.kind == Kind::Params && matches!(method, "append" | "set") => term,
            _ => return Ok(None),
        };
        self.changed.insert(params.code.clone());
        let (name, value) = (self.value(name)?, self.value(value)?);
        let (name, value) = (self.by_reference(&name)?, self.by_reference(&value)?);
        Ok(Some(format!("{}.{method}({name}, {value});", params.code)))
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

    pub fn error(&mut self, expression: &Expression<'a>) -> Result<String> {
        if let Expression::Identifier(_) = expression.get_inner_expression() {
            let term = self.value(expression)?;
            return match term.kind {
                Kind::Error => Ok(term.code),
                _ => stop("throws an unknown error"),
            };
        }
        let Expression::NewExpression(new) = expression.get_inner_expression() else {
            return stop("throws an unknown error");
        };
        let Expression::Identifier(name) = &new.callee else {
            return stop("throws an unknown error");
        };
        if name.name == "ValidationError" {
            return self.validation_error(new);
        }
        if matches!(
            name.name.as_str(),
            "Forbidden" | "NotFound" | "UnauthorizedError"
        ) {
            let method = snake(name.name.trim_end_matches("Error"));
            let i18n = self.language(new.arguments.first())?;
            return Ok(format!("Error::{method}({i18n})"));
        }
        let message = match new
            .arguments
            .first()
            .and_then(|first| first.as_expression())
        {
            Some(message) => self.value(message)?,
            None => Term::constant("".into()),
        };
        let message = match (&message.constant, message.kind) {
            (Value::String(message), _) => quote(message),
            (_, Kind::Text) if message.is_place => format!("{}.clone()", message.code),
            (_, Kind::Text) => message.code,
            _ => self.text(&message)?,
        };
        match name.name.as_str() {
            "Error" => Ok(format!("Error::internal({message}).with_name(\"Error\")")),
            "APIError" => self.api_error(new, message),
            "JobCancelledError" => Ok(format!("Error::job_cancelled({message})")),
            name => stop(format!("throws `{name}`")),
        }
    }

    fn language(&mut self, translate: Option<&Argument<'a>>) -> Result<String> {
        match translate.and_then(Argument::as_expression) {
            Some(translate) => match self.value(translate)? {
                term if term.kind == Kind::Translate => Ok(format!("&{}", term.code)),
                _ => stop("throws an error in a computed language"),
            },
            None => Ok("&I18n::default()".into()),
        }
    }

    fn validation_error(&mut self, new: &NewExpression<'a>) -> Result<String> {
        let Some(Expression::ObjectExpression(options)) = new
            .arguments
            .first()
            .and_then(|options| options.as_expression())
            .map(Expression::get_inner_expression)
        else {
            return stop("throws an error with computed options");
        };
        let i18n = self.language(new.arguments.get(1))?;
        let (mut entity, mut id, mut errors) = ("None".into(), "None".into(), None);
        for property in self.properties(options)? {
            let Property::Value(key, value) = property else {
                return stop("throws an error with computed options");
            };
            match key.as_str() {
                "collection" | "global" => {
                    let term = self.value(value)?;
                    let Some(slug) = term.constant.as_str() else {
                        return stop("throws an error with computed options");
                    };
                    let kind = if key == "global" {
                        "Global"
                    } else {
                        "Collection"
                    };
                    entity = format!("Some(Entity::{kind}({}))", quote(slug));
                }
                "errors" => errors = Some(value),
                "id" => {
                    let term = self.value(value)?;
                    id = match term.kind == Kind::Scalar && term.is_place {
                        true => format!("{}.as_ref()", term.code),
                        false => return stop("throws an error with computed options"),
                    };
                }
                "req" => {}
                _ => return stop("throws an error with computed options"),
            }
        }
        let Some(Expression::ArrayExpression(errors)) =
            errors.map(Expression::get_inner_expression)
        else {
            return stop("throws an error with computed options");
        };
        let mut fields = Vec::new();
        for error in &errors.elements {
            let Some(Expression::ObjectExpression(error)) =
                error.as_expression().map(Expression::get_inner_expression)
            else {
                return stop("throws an error with computed options");
            };
            let (mut path, mut message) = (None, None);
            for property in self.properties(error)? {
                match property {
                    Property::Value(key, value) if key == "message" => message = Some(value),
                    Property::Value(key, value) if key == "path" => path = Some(value),
                    _ => return stop("throws an error with computed options"),
                }
            }
            let (Some(path), Some(message)) = (path, message) else {
                return stop("throws an error with computed options");
            };
            let (path, message) = (self.value(path)?, self.value(message)?);
            let (path, message) = (self.by_reference(&path)?, self.by_reference(&message)?);
            fields.push(format!("field_error({path}, {message})"));
        }
        Ok(format!(
            "Error::validation({i18n}, {entity}, {id}, vec![{}])",
            fields.join(", ")
        ))
    }

    fn api_error(&mut self, new: &NewExpression<'a>, message: String) -> Result<String> {
        let mut options = Vec::new();
        for argument in new.arguments.iter().skip(1) {
            let Some(argument) = argument.as_expression() else {
                return stop("throws an error with computed options");
            };
            let term = self.value(argument)?;
            if !matches!(term.kind, Kind::Constant | Kind::Undefined) {
                return stop("throws an error with computed options");
            }
            options.push(term.constant);
        }
        let status = options.first().and_then(Value::as_u64).unwrap_or(500);
        let mut code = match status {
            500 => format!("Error::internal({message})"),
            _ => format!(
                "Error::api({message}, StatusCode::{})",
                status_name(status)?
            ),
        };
        let has_data = options
            .get(1)
            .is_some_and(|data| data.as_object().is_some_and(|data| !data.is_empty()));
        if has_data {
            code.push_str(&format!(
                ".with_data(json!({}))",
                crate::rust::json(&options[1])
            ));
        }
        match options.get(2).and_then(Value::as_bool) {
            Some(is_public) if is_public != (status != 500) => {
                code.push_str(&format!(".public({is_public})"));
            }
            _ => {}
        }
        Ok(code)
    }
}

pub fn status_name(status: u64) -> Result<&'static str> {
    Ok(match status {
        200 => "OK",
        201 => "CREATED",
        202 => "ACCEPTED",
        204 => "NO_CONTENT",
        301 => "MOVED_PERMANENTLY",
        302 => "FOUND",
        303 => "SEE_OTHER",
        304 => "NOT_MODIFIED",
        307 => "TEMPORARY_REDIRECT",
        308 => "PERMANENT_REDIRECT",
        400 => "BAD_REQUEST",
        401 => "UNAUTHORIZED",
        403 => "FORBIDDEN",
        402 => "PAYMENT_REQUIRED",
        404 => "NOT_FOUND",
        405 => "METHOD_NOT_ALLOWED",
        409 => "CONFLICT",
        410 => "GONE",
        413 => "PAYLOAD_TOO_LARGE",
        415 => "UNSUPPORTED_MEDIA_TYPE",
        418 => "IM_A_TEAPOT",
        422 => "UNPROCESSABLE_ENTITY",
        429 => "TOO_MANY_REQUESTS",
        500 => "INTERNAL_SERVER_ERROR",
        501 => "NOT_IMPLEMENTED",
        502 => "BAD_GATEWAY",
        503 => "SERVICE_UNAVAILABLE",
        504 => "GATEWAY_TIMEOUT",
        _ => return stop(format!("uses the unusual status {status}")),
    })
}

pub fn branch<'a>(statement: &'a Statement<'a>) -> &'a [Statement<'a>] {
    match statement {
        Statement::BlockStatement(block) => &block.body,
        other => std::slice::from_ref(other),
    }
}

fn all_elements<'e, 'a>(expression: &'e Expression<'a>) -> Option<&'e ArrayExpression<'a>> {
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

fn is_effect(term: &Term) -> bool {
    term.code.contains(".await")
}
