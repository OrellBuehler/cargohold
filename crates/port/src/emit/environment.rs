use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
};

use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, ArrayExpression, ArrayExpressionElement, Declaration, Expression,
            ObjectExpression, ObjectPropertyKind, Statement,
        },
    },
    span::{GetSpan, Span},
};
use serde_json::Value;

use super::{Emitter, FileId, Kind, Left, Scope, SiteId, module_path, reference, wrap};
use crate::{
    closure,
    effects::effects,
    graph::{Graph, Item, Node, NodeIndex},
    json::{key, literal},
    module::Definition,
    project::{Project, Site},
    rust::quote,
    translate::{
        Check, Constant, Output, checked, checked_environment, configured, environment_guards,
    },
};

const DEPENDS: &str = "depends on environment variables";
const KEPT: &str = "depends on environment variables and has the value from the port";
const SAME: &str = "may depend on environment variables and has the value from the port";
const DECIDED: &str = "was decided by an environment variable while porting";
const STARTS: &str = "runs when the app starts, which is not ported";
const MAX_DEPTH: usize = 10;
const MAX_WIDTH: usize = 60;
pub(super) static NOTHING: Value = Value::Null;

pub(super) enum Step<'e> {
    Property(String, &'e Value),
    Choice(SiteId),
}

pub(super) enum Given {
    Unused,
    Code(String),
    Optional(String),
    Choice(SiteId),
    Kept(&'static str),
    Unclear,
}

pub(super) fn spread(project: &Project<'_>, graph: &Graph) -> HashSet<NodeIndex> {
    let taken = graph.choices.iter().filter_map(|(site, choice)| {
        let Site { file, node, .. } = project.sites[*site];
        let nodes = project.files[file].semantic.nodes();
        let parent = nodes
            .ancestor_kinds(node)
            .find(|parent| !matches!(parent, AstKind::ParenthesizedExpression(_)));
        let taken = if choice.is { &choice.yes } else { &choice.no };
        match (parent, graph.item(taken)) {
            (Some(AstKind::SpreadElement(_)), Item::Node(index, _)) => Some(index),
            _ => None,
        }
    });
    taken.collect()
}

impl<'e, 'a> Emitter<'e, 'a> {
    fn object_of(&self, value: &Value) -> Option<(FileId, &'a ObjectExpression<'a>)> {
        let Item::Node(
            _,
            Node {
                site: Some(site), ..
            },
        ) = self.graph.item(value)
        else {
            return None;
        };
        match self.project.kind(*site) {
            AstKind::ObjectExpression(object) => Some((self.project.sites[*site].file, object)),
            _ => None,
        }
    }

    pub(super) fn followed(
        &self,
        mut file: FileId,
        mut expression: &'a Expression<'a>,
    ) -> (FileId, &'a Expression<'a>) {
        for _ in 0..MAX_DEPTH {
            expression = expression.get_inner_expression();
            let found = match expression {
                Expression::StaticMemberExpression(member) => {
                    let (file, object) = self.followed(file, &member.object);
                    let value = match object {
                        Expression::ObjectExpression(object) => {
                            own_property(object, member.property.name.as_str())
                        }
                        _ => None,
                    };
                    value.map(|value| (file, value))
                }
                _ => closure::initializer(self.project, file, expression),
            };
            match found {
                Some((own, value)) => (file, expression) = (own, value),
                None => break,
            }
        }
        (file, expression)
    }

    pub(super) fn choice_at(&self, file: FileId, expression: &'a Expression<'a>) -> Option<SiteId> {
        let (file, expression) = self.followed(file, expression);
        let site = self.project.site_of(file, expression.span())?;
        self.graph.choices.contains_key(&site).then_some(site)
    }

    fn taken(&self, site: SiteId) -> &'e Value {
        let choice = &self.graph.choices[&site];
        match choice.is {
            true => &choice.yes,
            false => &choice.no,
        }
    }

    pub(super) fn steps(&self, value: &'e Value) -> Vec<Step<'e>> {
        let properties = self.graph.object(value).unwrap_or_default();
        let mut added = Vec::new();
        let mut explicit: Vec<(String, usize)> = Vec::new();
        if let Some((file, object)) = self.object_of(value) {
            for (at, property) in object.properties.iter().enumerate() {
                match property {
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        let choice = self.choice_at(file, &spread.argument);
                        added.extend(choice.map(|site| (at, Step::Choice(site))));
                    }
                    ObjectPropertyKind::ObjectProperty(property) => {
                        let Some(name) = key(&property.key) else {
                            continue;
                        };
                        let is_missing = self.graph.get(value, &name).is_none();
                        let span = property.value.span();
                        if is_missing && self.project.reads_environment(file, span) {
                            added.push((at, Step::Property(name.clone(), &NOTHING)));
                        }
                        explicit.push((name, at));
                    }
                    ObjectPropertyKind::MethodProperty(_) => {}
                }
            }
        }
        let is_chosen = |name: &str| {
            added.iter().any(|(_, step)| match step {
                Step::Choice(site) => self.graph.get(self.taken(*site), name).is_some(),
                Step::Property(..) => false,
            })
        };
        let mut steps: Vec<(Option<usize>, Step<'e>)> = Vec::new();
        for (name, item) in properties {
            let at = explicit.iter().rfind(|(own, _)| own == name);
            if at.is_some() || !is_chosen(name) {
                let at = at.map(|(_, at)| *at);
                steps.push((at, Step::Property(name.clone(), item)));
            }
        }
        for (at, step) in added {
            let before = steps
                .iter()
                .rposition(|(own, _)| own.is_some_and(|own| own < at));
            steps.insert(before.map_or(0, |before| before + 1), (Some(at), step));
        }
        steps.into_iter().map(|(_, step)| step).collect()
    }

    pub(super) fn environment(
        &mut self,
        kind: &'static Kind,
        parent: &Value,
        name: &str,
        value: &Value,
    ) -> Given {
        if matches!(kind, Kind::Skip) {
            return Given::Unused;
        }
        let Some((file, _, expression)) = self.property(parent, name) else {
            return self.traced(kind, value, None);
        };
        let (own_file, own) = self.followed(file, expression);
        if !self.project.reads_environment(own_file, own.span()) {
            return self.traced(kind, value, Some((own_file, own)));
        }
        if matches!(kind, Kind::Path)
            && let Some(text) = value.as_str()
            && Path::new(text).starts_with(&self.project.root)
        {
            return Given::Unused;
        }
        if matches!(kind, Kind::Text | Kind::DefaultValue)
            && !matches!(name, "secret" | "serverURL")
            && let Some(name) = closure::variable(own)
        {
            return Given::Optional(closure::read_variable(name));
        }
        let is_number = matches!(
            kind,
            Kind::Bool | Kind::Count | Kind::Float | Kind::Int | Kind::Milliseconds | Kind::Port
        );
        let may_be_missing = matches!(kind, Kind::Maybe(_) | Kind::DefaultValue | Kind::Json);
        if (value.is_string() || value.is_null() && matches!(kind, Kind::Text))
            && !may_be_missing
            && !is_number
            && let Some(text) = closure::variable_text(self.project, file, expression)
        {
            return Given::Code(wrap(kind, text));
        }
        let is_nested = matches!(
            own,
            Expression::ArrowFunctionExpression(_)
                | Expression::FunctionExpression(_)
                | Expression::ObjectExpression(_)
        );
        if is_nested {
            return Given::Unused;
        }
        if let Some(code) = self.setting(kind, own_file, own, value) {
            return match (kind, code.strip_suffix(".unwrap_or_default()")) {
                (Kind::DefaultValue, Some(own)) => Given::Optional(own.into()),
                _ => Given::Code(code),
            };
        }
        if matches!(kind, Kind::Text)
            && let Some(code) = self.configured(own_file, own, Output::OptionalString)
        {
            return Given::Optional(code);
        }
        if let Some(site) = self.choice_at(file, expression) {
            return Given::Choice(site);
        }
        let has_texts = matches!(kind, Kind::List(Kind::Text) | Kind::Texts | Kind::Cors);
        if !is_plain(value) && !has_texts {
            return Given::Unused;
        }
        self.settle(own_file, own.span());
        match value.is_null() || self.is_held(value) {
            true => Given::Unclear,
            false => Given::Kept(KEPT),
        }
    }

    pub(super) fn settle(&mut self, file: FileId, span: Span) {
        let decisions = self.project.decisions(file, span);
        self.settled.extend(decisions);
    }

    pub(super) fn leave_decisions(&mut self) {
        let entries = self.graph.configs.iter();
        let mut open: BTreeSet<SiteId> = entries
            .filter_map(|loaded| self.project.file(&loaded.entry))
            .flat_map(|file| {
                let span = self.project.files[file].program.span;
                self.project.decisions(file, span)
            })
            .collect();
        let at_start = self.graph.decisions.iter().copied();
        open.extend(at_start.filter(|site| !self.project.is_run_later(*site)));
        open.retain(|site| {
            let was_decided =
                self.graph.decisions.contains(site) || self.graph.choices.contains_key(site);
            was_decided && !self.settled.contains(site)
        });
        for site in open {
            let Site { file, span, .. } = self.project.sites[site];
            let (span, reason) = match self.project.kind(site) {
                AstKind::ConditionalExpression(choice) => (choice.test.span(), DECIDED),
                AstKind::LogicalExpression(choice) => (choice.left.span(), DECIDED),
                AstKind::CallExpression(_) => (span, KEPT),
                _ => (span, DECIDED),
            };
            self.leave_code(file, span, reason);
        }
    }

    pub(super) fn add_checks(&mut self) {
        let loaded = self.graph.configs.iter();
        let mut entries = loaded.filter(|loaded| loaded.error.is_none());
        let (Some(entry), None) = (entries.next(), entries.next()) else {
            return;
        };
        let Some(entry) = self.project.file(&entry.entry) else {
            return;
        };
        let entry = self.module_of(entry);
        let is_config = |own: &Definition| own.name == "config" && own.at == u32::MAX;
        let Some(at) = self.modules[entry].definitions.iter().position(is_config) else {
            return;
        };
        let mut calls = String::new();
        for (file, _) in &self.graph.files {
            let mut lines: Vec<String> = Vec::new();
            for statement in &self.project.files[*file].program.body {
                for check in self.checks_in(*file, statement) {
                    let call = check.trim_end_matches("?;");
                    let config = &self.modules[entry].definitions[at].body;
                    if !config.contains(&format!("{call}.or_exit()")) && !lines.contains(&check) {
                        lines.push(check);
                    }
                }
            }
            if lines.is_empty() {
                continue;
            }
            let module = self.module_of(*file);
            let name = self.modules[module].name(&["check_settings".into()]);
            calls.push_str(&format!("{}().or_exit();\n", reference(module, &name)));
            self.modules[module].add(Definition {
                name,
                at: u32::MAX,
                notes: Vec::new(),
                original: None,
                signature: "() -> Result<()>".into(),
                body: format!("{}\nOk(())", lines.join("\n")),
                is_async: false,
                is_public: false,
            });
        }
        let config = &mut self.modules[entry].definitions[at];
        config.body.insert_str(0, &calls);
    }

    fn checks_in(&mut self, file: FileId, statement: &'a Statement<'a>) -> Vec<String> {
        let mut found = Vec::new();
        let declaration = match statement {
            Statement::VariableDeclaration(own) => Some(own),
            Statement::ExportDeclaration(own) => match &own.declaration {
                Declaration::VariableDeclaration(own) => Some(own),
                _ => None,
            },
            Statement::ExpressionStatement(_)
            | Statement::ForOfStatement(_)
            | Statement::IfStatement(_) => {
                if effects(self.project, file, &[]).contains(&statement.span()) {
                    found.extend(self.check(file, Check::Steps(statement)));
                }
                if !found.is_empty() {
                    self.checked_settings.push((file, statement.span()));
                    self.settle(file, statement.span());
                }
                None
            }
            _ => None,
        };
        let declared = declaration.into_iter().flat_map(|own| &own.declarations);
        let mut values: Vec<&'a Expression<'a>> =
            declared.rev().filter_map(|own| own.init.as_ref()).collect();
        while let Some(value) = values.pop() {
            match value.get_inner_expression() {
                Expression::ObjectExpression(object) => values.extend(
                    object
                        .properties
                        .iter()
                        .rev()
                        .filter_map(|own| Some(&own.as_property()?.value)),
                ),
                Expression::ArrayExpression(array) => {
                    values.extend(expressions(array).unwrap_or_default().into_iter().rev());
                }
                Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => {}
                value if self.project.reads_environment(file, value.span()) => {
                    found.extend(self.check(file, Check::Value(value)));
                }
                _ => {}
            }
        }
        found
    }

    fn check(&mut self, file: FileId, check: Check<'a>) -> Option<String> {
        let own = checked(self.project, self.graph, file, check)?;
        if !own.states.is_empty() {
            return None;
        }
        let mut used = Vec::new();
        let code = self.with_constants(&own.body, &mut used);
        let code = self.with_helpers(&code, &own.helpers);
        self.keep_constants(&used, None);
        Some(code)
    }

    pub(super) fn leave_effects(&mut self) {
        let timers = self.graph.configs.iter().flat_map(|loaded| &loaded.timers);
        let timers: Vec<Site> = timers
            .filter_map(|timer| match self.graph.item(&timer.work) {
                Item::Node(_, node) => Some(self.project.sites[node.site?]),
                _ => None,
            })
            .collect();
        for (file, _) in &self.graph.files {
            let own = timers.iter().filter(|site| site.file == *file);
            let mut known: Vec<Span> = own.map(|site| site.span).collect();
            let is_checked = |constant: &Constant| {
                constant.file == *file
                    && constant.symbol.is_some_and(|symbol| {
                        checked_environment(self.project, self.graph, *file, symbol).is_some()
                    })
            };
            if self.constants.keys().any(is_checked) {
                known.extend(environment_guards(self.project, *file));
            }
            let checked = self.checked_settings.iter().filter(|(own, _)| own == file);
            known.extend(checked.map(|(_, span)| *span));
            for span in effects(self.project, *file, &known) {
                self.leave_code(*file, span, STARTS);
            }
        }
    }

    fn leave_code(&mut self, file: FileId, span: Span, reason: &'static str) {
        let code = span.source_text(self.project.files[file].source);
        let mut code = code.split_whitespace().collect::<Vec<_>>().join(" ");
        if code.chars().count() > MAX_WIDTH {
            code = code.chars().take(MAX_WIDTH).chain("…".chars()).collect();
        }
        self.left.push(Left {
            what: code,
            location: self.project.line(file, span.start),
            reason,
            detail: None,
            blockers: Vec::new(),
            file: module_path(self.project.name_of(file)).join("/"),
        });
    }

    pub(super) fn check_parts(
        &mut self,
        scope: &Scope,
        parent: &'e Value,
        what: &str,
        names: &[&str],
    ) -> bool {
        for name in names {
            let Some(value) = self.graph.get(parent, name) else {
                continue;
            };
            let own = self.property(parent, name);
            let own = own.map(|(file, _, own)| self.followed(file, own));
            let given = match own {
                Some((file, own)) if self.project.reads_environment(file, own.span()) => {
                    self.reason = None;
                    match self.is_held(value) {
                        true => Given::Unclear,
                        false => Given::Kept(KEPT),
                    }
                }
                _ => self.traced(&Kind::Json, value, own),
            };
            match given {
                Given::Unclear => {
                    self.leave_unclear(scope, parent, what, name);
                    return false;
                }
                Given::Kept(reason) => self.leave_kept(scope, parent, name, name, reason),
                _ => {}
            }
        }
        true
    }

    fn traced(
        &mut self,
        kind: &Kind,
        value: &Value,
        own: Option<(FileId, &'a Expression<'a>)>,
    ) -> Given {
        if own.is_some_and(|(_, own)| literal(own).is_some()) {
            return Given::Unused;
        }
        let mut data = match self.graph.array(value) {
            Some(items) if has_checked_parts(kind) => {
                let texts = items.iter().filter(|item| item.is_string());
                texts.cloned().collect()
            }
            None if !value.is_string() && !is_data(kind) => return Given::Unused,
            _ => self.graph.json(value),
        };
        self.relative_paths(&mut data);
        let is_known = |name: &str| {
            let variables = &self.graph.variables;
            name != closure::NODE_ENV
                && (self.variables.contains_key(name) || variables.contains(name))
        };
        let is_constant =
            |(file, own): (FileId, &Expression<'a>)| self.project.is_constant(file, own.span());
        let Some(trace) = self.graph.trace(&data, &is_known) else {
            return Given::Unused;
        };
        if trace.is_written && own.is_some_and(is_constant) {
            return Given::Unused;
        }
        self.reason = Some(format!("contains the value of `{}`", trace.variable));
        match trace.is_written {
            true => Given::Kept(SAME),
            false => Given::Unclear,
        }
    }

    fn is_held(&self, value: &Value) -> bool {
        let mut data = self.graph.json(value);
        self.relative_paths(&mut data);
        self.graph.holds_environment(&data)
    }

    fn setting(
        &mut self,
        kind: &'static Kind,
        file: FileId,
        expression: &'a Expression<'a>,
        value: &Value,
    ) -> Option<String> {
        Some(match kind {
            Kind::Bool | Kind::Flag => self.condition(file, expression, false)?,
            Kind::Not => self.condition(file, expression, true)?,
            Kind::Toggle(_) if value.is_boolean() && self.choice_at(file, expression).is_none() => {
                self.condition(file, expression, false)?
            }
            Kind::Text => self.configured(file, expression, Output::String)?,
            Kind::Maybe(Kind::Text) => self.configured(file, expression, Output::OptionalString)?,
            Kind::Int | Kind::Count | Kind::Port => {
                let number = self.configured(file, expression, Output::Number)?;
                let kind = match kind {
                    Kind::Count => "usize",
                    Kind::Port => "u16",
                    _ => "i64",
                };
                cast(&number, kind)
            }
            Kind::DefaultValue | Kind::Json if is_plain(value) => {
                self.configured(file, expression, Output::Value)?
            }
            Kind::Float => self.configured(file, expression, Output::Number)?,
            Kind::Milliseconds => {
                let number = self.configured(file, expression, Output::Number)?;
                format!("Duration::from_millis({})", cast(&number, "u64"))
            }
            Kind::List(Kind::Text) | Kind::Texts if self.graph.array(value).is_some() => {
                self.texts(file, expression)?
            }
            Kind::Cors if self.graph.array(value).is_some() => format!(
                "Cors {{ origins: Origins::List({}), headers: Vec::new() }}",
                self.texts(file, expression)?
            ),
            _ => return None,
        })
    }

    pub(super) fn text_at(
        &mut self,
        file: FileId,
        expression: &'a Expression<'a>,
    ) -> Option<String> {
        closure::variable_text(self.project, file, expression)
            .or_else(|| self.configured(file, expression, Output::String))
            .or_else(|| {
                let text = self.configured(file, expression, Output::OptionalString)?;
                Some(format!("{text}.unwrap_or_default()"))
            })
    }

    fn texts(&mut self, file: FileId, expression: &'a Expression<'a>) -> Option<String> {
        if let Expression::ArrayExpression(array) = expression
            && let Some(items) = expressions(array)
        {
            let items: Option<Vec<String>> = items
                .into_iter()
                .map(|item| match literal(item) {
                    Some(Value::String(text)) => Some(format!("{}.to_string()", quote(&text))),
                    _ => self.text_at(file, item),
                })
                .collect();
            return items.map(|items| format!("vec![{}]", items.join(", ")));
        }
        if let Expression::CallExpression(call) = expression
            && let Expression::StaticMemberExpression(member) = &call.callee
            && let ("filter", Expression::ArrayExpression(array)) = (
                member.property.name.as_str(),
                member.object.get_inner_expression(),
            )
            && let [Argument::Identifier(filter)] = call.arguments.as_slice()
            && filter.name == "Boolean"
            && let Some(items) = expressions(array)
        {
            let items: Option<Vec<String>> = items
                .into_iter()
                .map(|item| self.configured(file, item, Output::OptionalString))
                .collect();
            if let Some(items) = items {
                return Some(format!(
                    "[{}]\n.into_iter()\n.flatten()\n.filter(|text| !text.is_empty())\n.collect::<Vec<String>>()",
                    items.join(", ")
                ));
            }
        }
        let list = self.configured(file, expression, Output::Slugs)?;
        let inner = list
            .strip_prefix("Some(")
            .and_then(|list| list.strip_suffix(')'));
        Some(match inner {
            Some(list) => list.replacen("list_of(", "list_of::<String>(", 1),
            None => format!("{list}.unwrap_or_default()"),
        })
    }

    fn condition(
        &mut self,
        file: FileId,
        expression: &'a Expression<'a>,
        is_opposite: bool,
    ) -> Option<String> {
        self.translated(file, expression, Output::Condition, is_opposite)
    }

    pub(super) fn configured(
        &mut self,
        file: FileId,
        expression: &'a Expression<'a>,
        output: Output,
    ) -> Option<String> {
        self.translated(file, expression, output, false)
    }

    fn translated(
        &mut self,
        file: FileId,
        expression: &'a Expression<'a>,
        output: Output,
        is_opposite: bool,
    ) -> Option<String> {
        let own = configured(
            self.project,
            self.graph,
            file,
            expression,
            output,
            is_opposite,
        );
        self.reason = None;
        let own = own
            .map_err(|reason| self.reason = Some(reason.to_string()))
            .ok()?;
        self.settle(file, expression.span());
        let mut used = Vec::new();
        self.add_states(&own.states);
        let code = self.with_constants(&own.body, &mut used);
        let code = self.with_helpers(&code, &own.helpers);
        self.keep_constants(&used, None);
        Some(code)
    }

    pub(super) fn fill_environment(
        &mut self,
        scope: &Scope,
        value: &'e Value,
        data: &mut Value,
        codes: &mut Vec<String>,
    ) {
        let Item::Node(
            _,
            Node {
                site: Some(site), ..
            },
        ) = self.graph.item(value)
        else {
            return;
        };
        let file = self.project.sites[*site].file;
        match (self.project.kind(*site), data) {
            (AstKind::ObjectExpression(_), Value::Object(data)) => {
                let mut own = std::mem::take(data);
                for step in self.steps(value) {
                    let Step::Property(name, item) = step else {
                        self.leave_unclear(scope, value, "data", "");
                        continue;
                    };
                    let mut slot = own.shift_remove(&name).unwrap_or_default();
                    match self.property(value, &name) {
                        Some((file, _, expression)) => {
                            self.fill_at(scope, (file, expression), item, &mut slot, codes);
                        }
                        None => self.fill_environment(scope, item, &mut slot, codes),
                    }
                    data.insert(name, slot);
                }
                data.extend(own);
            }
            (AstKind::ArrayExpression(array), Value::Array(data)) => {
                let items = self.graph.array(value).unwrap_or_default();
                let own = expressions(array).filter(|own| own.len() == items.len());
                let own = own.unwrap_or_default().into_iter().zip(items);
                for ((expression, item), slot) in own.zip(data) {
                    self.fill_at(scope, (file, expression), item, slot, codes);
                }
            }
            _ => {}
        }
    }

    fn fill_at(
        &mut self,
        scope: &Scope,
        (file, expression): (FileId, &'a Expression<'a>),
        item: &'e Value,
        slot: &mut Value,
        codes: &mut Vec<String>,
    ) {
        if !is_plain(item) {
            return self.fill_environment(scope, item, slot, codes);
        }
        let (file, expression) = self.followed(file, expression);
        let span = expression.span();
        if !self.project.reads_environment(file, span) {
            return;
        }
        *slot = match self.configured(file, expression, Output::Value) {
            Some(code) => {
                codes.push(code);
                token(codes.len() - 1).into()
            }
            None => {
                let location = self.project.line(file, span.start);
                let is_held = self.is_held(item);
                let reason = if is_held { DEPENDS } else { KEPT };
                self.note(scope, "data".into(), location, reason);
                match is_held {
                    true => Value::Null,
                    false => return,
                }
            }
        };
    }

    pub(super) fn leave_unclear(
        &mut self,
        scope: &Scope,
        parent: &'e Value,
        path: &str,
        name: &str,
    ) {
        self.leave(scope, parent, path, name, DEPENDS);
        if let Some(left) = self.left.last_mut() {
            left.detail = self.reason.take();
        }
    }

    pub(super) fn leave_kept(
        &mut self,
        scope: &Scope,
        parent: &'e Value,
        path: &str,
        name: &str,
        reason: &'static str,
    ) {
        self.leave(scope, parent, path, name, reason);
        if let Some(left) = self.left.last_mut() {
            left.detail = self.reason.take();
        }
    }

    fn has_secrets(&self, site: SiteId) -> bool {
        let file = self.project.sites[site].file;
        let choice = &self.graph.choices[&site];
        let is_read = |value: &Value, expression: &Expression<'a>| {
            (value.is_string() || value.is_number())
                && self.project.reads_environment(file, expression.span())
        };
        match self.project.kind(site) {
            AstKind::ConditionalExpression(own) => {
                is_read(&choice.yes, &own.consequent) || is_read(&choice.no, &own.alternate)
            }
            AstKind::LogicalExpression(own) => is_read(&choice.yes, &own.right),
            _ => false,
        }
    }

    fn test(&mut self, site: SiteId, is_opposite: bool) -> Option<String> {
        let file = self.project.sites[site].file;
        let test = match self.project.kind(site) {
            AstKind::ConditionalExpression(choice) => &choice.test,
            AstKind::LogicalExpression(choice) => &choice.left,
            _ => return None,
        };
        self.condition(file, test, is_opposite)
    }

    pub(super) fn choose(
        &mut self,
        scope: &Scope,
        site: SiteId,
        parent: &'e Value,
        path: &str,
        out: &mut String,
        mut add: impl FnMut(&mut Self, &'e Value, &mut String),
    ) {
        self.choose_from(scope, site, parent, path, out, &mut add);
    }

    fn choose_from(
        &mut self,
        scope: &Scope,
        site: SiteId,
        parent: &'e Value,
        path: &str,
        out: &mut String,
        add: &mut dyn FnMut(&mut Self, &'e Value, &mut String),
    ) {
        let choice = &self.graph.choices[&site];
        self.settled.insert(site);
        if self.has_secrets(site) {
            return self.leave_unclear(scope, parent, path, "");
        }
        let name = name_of(out);
        for (value, is_opposite) in [(&choice.yes, false), (&choice.no, true)] {
            let test = self.test(site, is_opposite);
            if test.is_none() && choice.is == is_opposite {
                continue;
            }
            let mut own = String::new();
            self.chosen.push((site, is_opposite));
            match self.choice_within(site, is_opposite) {
                Some(inner) => self.choose_from(scope, inner, parent, path, &mut own, add),
                None => add(self, value, &mut own),
            }
            self.chosen.pop();
            if own.is_empty() {
                continue;
            }
            let Some(test) = test else {
                self.leave_kept(scope, parent, path, "", KEPT);
                out.push_str(&own);
                continue;
            };
            out.push_str(&format!("\n.when({test}, |{name}| {name}{own})"));
        }
    }

    fn choice_within(&self, site: SiteId, is_opposite: bool) -> Option<SiteId> {
        let branch = match (self.project.kind(site), is_opposite) {
            (AstKind::ConditionalExpression(choice), false) => &choice.consequent,
            (AstKind::ConditionalExpression(choice), true) => &choice.alternate,
            (AstKind::LogicalExpression(choice), false) => &choice.right,
            _ => return None,
        };
        self.choice_at(self.project.sites[site].file, branch)
    }

    pub(super) fn either(
        &mut self,
        site: SiteId,
        mut give: impl FnMut(&mut Self, &'e Value) -> Option<String>,
    ) -> Option<String> {
        let choice = &self.graph.choices[&site];
        self.settled.insert(site);
        let test = self.test(site, false).filter(|_| !self.has_secrets(site))?;
        let mut own = |value: &'e Value| match value.is_null() {
            true => Some("Default::default()".into()),
            false => give(self, value),
        };
        let (yes, no) = (own(&choice.yes)?, own(&choice.no)?);
        Some(format!("if {test} {{ {yes} }} else {{ {no} }}"))
    }

    pub(super) fn each_chosen(
        &mut self,
        scope: &Scope,
        setter: &str,
        kind: &'static Kind,
        list: &'e Value,
        (parent, key, path): (&'e Value, &str, &str),
        out: &mut String,
    ) {
        let choices = self.choices_in(parent, key);
        if choices.is_empty() {
            return self.each(scope, setter, kind, list, path, out);
        }
        let mut left = choices;
        let add = |this: &mut Self, site: SiteId, out: &mut String| {
            this.choose(scope, site, parent, path, out, |this, value, out| {
                if value.is_object() {
                    this.each(scope, setter, kind, value, path, out);
                }
            });
        };
        for item in self.graph.array(list).unwrap_or_default() {
            let site = left.iter().copied().find(|site| self.is_taken(*site, item));
            match site {
                Some(site) => {
                    add(self, site, out);
                    left.retain(|own| *own != site);
                }
                None if self.is_known_choice(parent, key, item) => {}
                None => self.each(scope, setter, kind, item, path, out),
            }
        }
        for site in left {
            add(self, site, out);
        }
    }

    pub(super) fn is_taken(&self, site: SiteId, item: &Value) -> bool {
        let taken = self.taken(site);
        let items = self.graph.array(taken);
        item == taken || items.is_some_and(|items| items.contains(item))
    }

    fn is_known_choice(&self, parent: &Value, key: &str, item: &Value) -> bool {
        let choices = self.choices_in(parent, key);
        !item.is_object() || choices.into_iter().any(|site| self.is_taken(site, item))
    }

    pub(super) fn choices_in(&self, parent: &Value, name: &str) -> Vec<SiteId> {
        let mut found = Vec::new();
        if let Some((file, _, expression)) = self.property(parent, name) {
            self.add_choices(file, expression, &mut found);
        }
        found
    }

    fn add_choices(&self, file: FileId, expression: &'a Expression<'a>, found: &mut Vec<SiteId>) {
        let (file, expression) = self.followed(file, expression);
        match expression {
            Expression::ArrayExpression(array) => {
                for element in &array.elements {
                    match element {
                        ArrayExpressionElement::SpreadElement(spread) => {
                            self.add_choices(file, &spread.argument, found);
                        }
                        element => {
                            let own = element.as_expression();
                            found.extend(own.and_then(|own| self.choice_at(file, own)));
                        }
                    }
                }
            }
            Expression::CallExpression(call) => {
                if let Expression::StaticMemberExpression(member) = &call.callee {
                    self.add_choices(file, &member.object, found);
                    if member.property.name == "concat" {
                        for argument in &call.arguments {
                            if let Some(argument) = argument.as_expression() {
                                self.add_choices(file, argument, found);
                            }
                        }
                    }
                }
            }
            _ => {
                let Some(site) = self.choice_at(file, expression) else {
                    return;
                };
                let chosen = self.chosen.iter().find(|(own, _)| *own == site);
                match (chosen, expression) {
                    (None, _) => found.push(site),
                    (Some((_, true)), Expression::ConditionalExpression(choice)) => {
                        self.add_choices(file, &choice.alternate, found);
                    }
                    (Some((_, false)), Expression::ConditionalExpression(choice)) => {
                        self.add_choices(file, &choice.consequent, found);
                    }
                    (Some((_, false)), Expression::LogicalExpression(choice)) => {
                        self.add_choices(file, &choice.right, found);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn cast(number: &str, kind: &str) -> String {
    let mut depth = 0;
    let is_whole = number.chars().all(|letter| {
        match letter {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        depth > 0 || letter != ' '
    });
    match is_whole {
        true => format!("{number} as {kind}"),
        false => format!("({number}) as {kind}"),
    }
}

fn own_property<'a>(object: &'a ObjectExpression<'a>, name: &str) -> Option<&'a Expression<'a>> {
    let mut properties = object.properties.iter().rev();
    properties.find_map(|property| {
        let property = property.as_property()?;
        (key(&property.key)? == name).then_some(&property.value)
    })
}

pub(super) fn name_of(code: &str) -> &'static str {
    match code.starts_with("config") {
        true => "config",
        false => "options",
    }
}

fn expressions<'a>(array: &'a ArrayExpression<'a>) -> Option<Vec<&'a Expression<'a>>> {
    let elements = array.elements.iter();
    elements
        .map(ArrayExpressionElement::as_expression)
        .collect()
}

pub(super) fn token(at: usize) -> String {
    format!("environment variable {at}")
}

fn is_data(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Custom
            | Kind::DefaultValue
            | Kind::Document
            | Kind::Json
            | Kind::Label
            | Kind::Labels
            | Kind::Select
            | Kind::Where
    )
}

fn has_checked_parts(kind: &Kind) -> bool {
    match kind {
        Kind::Each(kind) | Kind::List(kind) | Kind::Maybe(kind) | Kind::Toggle(kind) => {
            has_checked_parts(kind)
        }
        Kind::Block
        | Kind::Collection
        | Kind::Field
        | Kind::Global
        | Kind::Shape(_)
        | Kind::Struct(_) => true,
        _ => false,
    }
}

fn is_plain(value: &Value) -> bool {
    !value.is_object()
}
