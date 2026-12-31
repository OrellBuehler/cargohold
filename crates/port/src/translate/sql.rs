use oxc::{
    ast::{
        AstKind,
        ast::{Argument, BindingIdentifier, CallExpression, Expression, TaggedTemplateExpression},
    },
    span::GetSpan,
};

use super::{
    HELPER, Kind, Local, Part, Result, Stop, Term, Translator, big_ints,
    callbacks::only_expressions,
    calls::single,
    functions::{Function, function_of},
    maybe::{optional, owned, whole},
    part, states, stop,
    transactions::{is_transaction, lent},
    values::{Property, bare},
};
use serde_json::Value;

use crate::{
    graph::{Item, Node, NodeKind},
    project::{FileId, Resolved},
    rust::quote,
};

pub fn session_of(test: &str, yes: &Term, no: &Term) -> Option<Term> {
    let id = test.strip_suffix(".is_some()")?;
    let is_same = yes
        .code
        .ends_with(&format!(".drizzle_session({id}.as_ref())"));
    (is_same && optional(no)? == "None").then(|| yes.clone())
}

impl<'a> Translator<'_, 'a> {
    pub fn session(&mut self, sessions: &Term, id: &Expression<'a>) -> Result<Term> {
        let id = self.transaction(id)?;
        if !is_transaction(&id) {
            return stop("looks up a session by something else than a transaction");
        }

        Ok(Term::new(
            format!("{}.drizzle_session({})", sessions.code, lent(&id)),
            Kind::MaybeDrizzle,
        ))
    }

    fn is_sql(&self, expression: &Expression<'a>) -> bool {
        self.is_sql_in(self.file, expression)
    }

    fn is_sql_in(&self, file: FileId, expression: &Expression<'a>) -> bool {
        self.imported_in(file, expression)
            .is_some_and(|(package, name)| {
                let package = package.strip_prefix("@payloadcms/db-").unwrap_or(&package);
                name == "sql"
                    && [
                        "drizzle-orm",
                        "postgres",
                        "sqlite",
                        "vercel-postgres",
                        "d1-sqlite",
                    ]
                    .iter()
                    .any(|own| {
                        let rest = package.strip_prefix(own);
                        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                    })
            })
    }

    pub fn sql_template(&mut self, own: &TaggedTemplateExpression<'a>) -> Result<Option<Term>> {
        if !self.is_sql(&own.tag) {
            return Ok(None);
        }
        let mut code = String::new();
        let mut text = String::new();
        let mut values: Vec<String> = Vec::new();
        let written = |text: &str, values: &[String]| {
            format!("sql({}, [{}])", quote(text), values.join(", "))
        };
        for (at, quasi) in own.quasi.quasis.iter().enumerate() {
            let Some(own_text) = quasi.value.cooked.as_ref().and_then(|text| text.as_str()) else {
                return stop("has an unclear text");
            };
            let mut parts = own_text.split('$').skip(1);
            if parts.any(|rest| rest.starts_with(|letter: char| letter.is_ascii_digit())) {
                return stop("writes the number of a parameter in SQL");
            }
            text.push_str(own_text);
            let Some(expression) = own.quasi.expressions.get(at) else {
                continue;
            };
            let term = self.value(expression)?;
            if whole(term.kind) == Some(Kind::Sql) {
                let before = written(&std::mem::take(&mut text), &std::mem::take(&mut values));
                let part = owned(&term);
                code = match (code.is_empty(), before == written("", &[])) {
                    (true, _) => format!("{before}.then({part})"),
                    (false, true) => format!("{code}.then({part})"),
                    (false, false) => format!("{code}.then({before}).then({part})"),
                };
                continue;
            }
            values.push(match term.kind {
                Kind::BigInt => format!("Some(Value::from({}))", big_ints::text(&term)),
                Kind::Number => format!("sql_number({})", bare(&term.code)),
                _ => self.json_option(&term, true)?,
            });
            text.push_str(&format!("${}", values.len()));
        }
        let last = written(&text, &values);
        Ok(Some(Term::new(
            match (code.is_empty(), last == written("", &[])) {
                (true, _) => last,
                (false, true) => code,
                (false, false) => format!("{code}.then({last})"),
            },
            Kind::Sql,
        )))
    }

    fn query(&mut self, expression: &Expression<'a>) -> Result<String> {
        let term = self.value(expression)?;
        match term.kind {
            Kind::Sql => Ok(owned(&term)),
            Kind::Text | Kind::Constant if term.constant.is_string() || term.constant.is_null() => {
                Ok(format!("sql({}, [])", self.by_reference(&term)?))
            }
            Kind::Json | Kind::Optional | Kind::Owned | Kind::Scalar => {
                Ok(format!("sql({}, [])", self.by_reference(&term)?))
            }
            _ => stop("runs a query that is not written as SQL"),
        }
    }

    fn pool_query(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let (text, values) = match arguments.as_slice() {
            [options]
                if let Expression::ObjectExpression(options) = options.get_inner_expression() =>
            {
                let mut given = (None, None);
                for option in self.properties(options)? {
                    match option {
                        Property::Value(name, value) if name == "text" => given.0 = Some(value),
                        Property::Value(name, value) if name == "values" => given.1 = Some(value),
                        _ => return stop("runs SQL with computed options"),
                    }
                }
                (given.0, given.1)
            }
            [text] => (Some(*text), None),
            [text, values] => (Some(*text), Some(*values)),
            _ => return Ok(None),
        };
        let (Some(text), Ok(object)) = (text, self.try_out(|own| own.value(&callee.object))) else {
            return Ok(None);
        };
        if object.kind != Kind::Drizzle {
            return Ok(None);
        }
        let text = self.value(text)?;
        let text = self.by_reference(&text)?;
        let values = match values {
            Some(values) => {
                let values = self.value(values)?;
                self.by_reference(&values)?
            }
            None => "Value::Null".into(),
        };
        let code = format!("{}.query({text}, {values})", object.code);
        self.wait(&code, Kind::Owned).map(Some)
    }

    fn connection(&mut self, term: &Term) -> Result<String> {
        match term.kind {
            Kind::Drizzle => Ok(term.code.clone()),
            Kind::MaybeDrizzle => {
                self.must_throw()?;
                Ok(format!("{}.connected()?", owned(term)))
            }
            _ => stop("runs SQL on something else than the database"),
        }
    }

    pub fn sql_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if self.is_sql(&callee.object) {
            return self.sql_function(method, call).map(Some);
        }
        if method == "query" {
            return self.pool_query(call);
        }
        if !matches!(method, "all" | "execute" | "get" | "run") {
            return Ok(None);
        }
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let [given] = arguments.as_slice() else {
            return Ok(None);
        };
        let Ok(object) = self.try_out(|own| own.value(&callee.object)) else {
            return Ok(None);
        };
        let (connection, query) = match object.kind {
            Kind::Drizzle | Kind::MaybeDrizzle => (self.connection(&object)?, self.query(given)?),
            Kind::Database if method == "execute" => {
                let Expression::ObjectExpression(options) = given.get_inner_expression() else {
                    return stop("runs SQL with computed options");
                };
                let mut on = None;
                let mut query = None;
                for option in self.properties(options)? {
                    match option {
                        Property::Value(name, value) => match name.as_str() {
                            "db" | "drizzle" => on = Some(self.value(value)?),
                            "raw" | "sql" => query = Some(self.query(value)?),
                            _ => return stop(format!("runs SQL with `{name}`")),
                        },
                        _ => return stop("runs SQL with computed options"),
                    }
                }
                let (Some(on), Some(query)) = (on, query) else {
                    return stop("runs SQL without a query or a connection");
                };
                (self.connection(&on)?, query)
            }
            _ => return Ok(None),
        };
        let result = self.wait(&format!("{connection}.execute({query})"), Kind::Owned)?;
        Ok(Some(match method {
            "all" => Term::new(format!("{}.prop(\"rows\")", result.code), Kind::Json),
            "get" => Term::new(
                format!("{}.prop(\"rows\").prop(0)", result.code),
                Kind::Json,
            ),
            "run" => Term::new(result.code, Kind::Undefined),
            _ => result,
        }))
    }

    fn sql_function(&mut self, name: &str, call: &CallExpression<'a>) -> Result<Term> {
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let code = match (name, arguments.as_slice()) {
            ("empty", []) => "sql(\"\", [])".into(),
            ("identifier", [name]) => {
                let name = self.value(name)?;
                format!("sql_name({})", self.by_reference(&name)?)
            }
            ("raw", [text]) => {
                let text = self.value(text)?;
                format!("sql({}, [])", self.by_reference(&text)?)
            }
            ("join", [list, between @ ..]) if between.len() < 2 => {
                let list = self.sql_parts(list)?;
                let between = match between.first() {
                    Some(between) => self.query(between)?,
                    None => "sql(\"\", [])".into(),
                };
                format!("sql_list({list}, &{between})")
            }
            _ => return stop(format!("calls {}", self.snippet(&call.callee))),
        };
        Ok(Term::new(code, Kind::Sql))
    }

    fn is_sql_part(&self, expression: &Expression<'a>) -> bool {
        self.is_sql_part_in(self.file, expression)
    }

    fn is_sql_part_in(&self, file: FileId, expression: &Expression<'a>) -> bool {
        match expression.get_inner_expression() {
            Expression::TaggedTemplateExpression(own) => self.is_sql_in(file, &own.tag),
            _ => match part(expression) {
                Some(Part::Call(call)) => match part(&call.callee) {
                    Some(Part::Static(callee)) => self.is_sql_in(file, &callee.object),
                    _ => false,
                },
                _ => false,
            },
        }
    }

    fn is_sql_made_in(&self, file: FileId, expression: &Expression<'a>) -> bool {
        let Some(Part::Call(call)) = part(expression) else {
            return false;
        };
        let Expression::Identifier(callee) = call.callee.get_inner_expression() else {
            return false;
        };
        let scoping = self.project.files[file].semantic.scoping();
        let symbol = scoping.get_reference(callee.reference_id()).symbol_id();
        let Some(Resolved::Local(file, symbol)) = symbol.map(|own| self.project.resolve(file, own))
        else {
            return false;
        };
        let source = function_of(self.project, file, symbol);
        source.is_some_and(|source| {
            let text = source.span.source_text(self.project.files[file].source);
            !source.is_async && (text.contains("sql`") || text.contains("sql."))
        })
    }

    pub fn sql_constant(
        &mut self,
        file: FileId,
        name: &str,
        init: &'a Expression<'a>,
        value: Option<&Value>,
    ) -> Result<Option<Term>> {
        if !self.is_sql_part_in(file, init) && !self.is_sql_made_in(file, init) {
            return Ok(None);
        }
        let key = (file, init.span().start);
        let own = format!("{HELPER}{}_{}", key.0, key.1);
        if !self.functions.contains_key(&key) {
            let can_throw = |term: &Term| term.code.contains(")?");
            let term = match (self.outside_value(file, init), self.finished_sql(value)) {
                (Ok(term), _) if term.kind == Kind::Sql && !can_throw(&term) => term,
                (Err(Stop::Reason(_)) | Ok(_), Some(text)) => {
                    Term::new(format!("sql({}, [])", quote(&text)), Kind::Sql)
                }
                (Ok(term), None) if term.kind == Kind::Sql => {
                    return stop("makes SQL at the start with a function that can throw");
                }
                (made, _) => return made.map(|_| None),
            };
            let helpers = self.helpers(&term.code);
            if states::has_state(&term.code) || !self.states_of(&term.code, &helpers).is_empty() {
                return stop("uses a value which changes");
            }
            self.functions.insert(
                key,
                Function::constant(&own, name, bare(&term.code), "Sql").into(),
            );
        }
        Ok(Some(Term::new(format!("{own}()"), Kind::Sql)))
    }

    fn finished_sql(&self, value: Option<&Value>) -> Option<String> {
        match self.graph.item(value?) {
            Item::Node(
                _,
                Node {
                    kind: NodeKind::Other { name, text, .. },
                    ..
                },
            ) if name == "SQL" && !text.is_empty() => {
                let is_open = !self.graph.holds_environment(&Value::from(text.as_str()));
                is_open.then(|| text.clone())
            }
            _ => None,
        }
    }

    pub fn declare_sql_parts(
        &mut self,
        identifier: &BindingIdentifier<'a>,
        init: &Expression<'a>,
        lines: &mut Vec<String>,
    ) -> Result<bool> {
        let Expression::ArrayExpression(list) = init.get_inner_expression() else {
            return Ok(false);
        };
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut uses = semantic.symbol_references(identifier.symbol_id());
        let is_pushed = |node| {
            nodes.ancestor_kinds(node).nth(1).is_some_and(|kind| {
                matches!(kind, AstKind::CallExpression(call)
                    if call.arguments.first().and_then(Argument::as_expression)
                        .is_some_and(|part| self.is_sql_part(part)))
            })
        };
        let mut elements = list.elements.iter().filter_map(|own| own.as_expression());
        if !elements.any(|own| self.is_sql_part(own))
            && !uses.any(|reference| is_pushed(reference.node_id()))
        {
            return Ok(false);
        }
        let parts = self.sql_parts(init)?;
        let name = self.name(identifier.name.as_str());
        lines.push(format!("let {name}: Vec<Sql> = vec!{parts};"));
        let place = Local::Term(Term::place(name, Kind::SqlParts));
        self.locals.insert(identifier.symbol_id(), place);
        Ok(true)
    }

    pub fn sql_push(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let Expression::Identifier(name) = callee.object.get_inner_expression() else {
            return Ok(None);
        };
        let list = match self.symbol(name).and_then(|own| self.locals.get(&own)) {
            Some(Local::Term(term)) if term.kind == Kind::SqlParts => term.code.clone(),
            _ => return Ok(None),
        };
        let Some(parts) = only_expressions(&call.arguments) else {
            return stop("joins a computed list of SQL");
        };
        if callee.property.name != "push" {
            return stop("changes a list of SQL");
        }
        let mut lines = Vec::new();
        for part in parts {
            lines.push(format!("{list}.push({});", self.query(part)?));
        }
        self.change(&list)?;
        Ok(Some(lines.join("\n")))
    }

    fn sql_parts(&mut self, list: &Expression<'a>) -> Result<String> {
        if let Expression::ArrayExpression(list) = list.get_inner_expression() {
            let mut parts = Vec::new();
            for part in &list.elements {
                let Some(part) = part.as_expression() else {
                    return stop("joins a computed list of SQL");
                };
                parts.push(self.query(part)?);
            }
            return Ok(format!("[{}]", parts.join(", ")));
        }
        if let Expression::Identifier(_) = list.get_inner_expression() {
            let list = self.value(list)?;
            if list.kind == Kind::SqlParts {
                return Ok(owned(&list));
            }
        }
        let Some(Part::Call(call)) = part(list) else {
            return stop("joins a computed list of SQL");
        };
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let (Some(Part::Static(callee)), [callback]) = (part(&call.callee), arguments.as_slice())
        else {
            return stop("joins a computed list of SQL");
        };
        let (Some(source), "map") = (self.function_at(callback), callee.property.name.as_str())
        else {
            return stop("joins a computed list of SQL");
        };
        let Some(body) = single(source.body) else {
            return stop("joins a computed list of SQL");
        };
        let list = self.value(&callee.object)?;
        let list = self.by_reference(&list)?;
        let item = self.name("item");
        if let Some(parameter) = source.parameters.items.first() {
            self.bind(&parameter.pattern, Ok(Term::place(&*item, Kind::Item)));
        }
        let was_inside = std::mem::replace(&mut self.is_in_callback, true);
        let part = self.query(body);
        self.is_in_callback = was_inside;
        Ok(format!(
            "list_of({list}).into_iter().map(|{item}: Value| {})",
            part?
        ))
    }
}
