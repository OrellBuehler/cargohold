use oxc::{
    ast::{
        AstKind,
        ast::{BindingIdentifier, CallExpression, Expression, StaticMemberExpression},
    },
    span::{GetSpan, Span},
};
use serde_json::{Map, Value};

use super::{
    Kind, Local, Part, Resolved, Result, Source, Term, Translator, calls::MAX_DEPTH,
    conditions::Condition, functions::function_of, part, source, stop, texts, values::bare,
};
use crate::{
    graph::{Item, NodeIndex, NodeKind},
    json,
    project::FileId,
    rust::{quote, value_code},
};

const OTHERWISE: &str = "_";

const OBJECT_KEYS: &[&str] = &[
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

pub struct Called<'t, 'a> {
    pub file: FileId,
    pub source: Source<'a>,
    pub environment: Option<&'t [(String, Value)]>,
}

impl<'t, 'a> Translator<'t, 'a> {
    pub fn graph_value(&self, expression: &Expression<'a>) -> Option<Value> {
        if let Some((span, value)) = &self.chosen
            && *span == expression.span()
        {
            return Some(value.clone());
        }
        let (object, key) = match part(expression) {
            Some(Part::Static(member)) => (
                self.graph_value(&member.object)?,
                member.property.name.to_string(),
            ),
            Some(Part::Computed(member)) => (
                self.graph_value(&member.object)?,
                json::literal(&member.expression)?.as_str()?.to_string(),
            ),
            _ => match expression.get_inner_expression() {
                Expression::ThisExpression(_) => return self.owner.clone(),
                Expression::ArrayExpression(array) => return self.literal(array.span),
                Expression::ObjectExpression(object) => return self.literal(object.span),
                Expression::Identifier(name) => {
                    return match self.locals.get(&self.symbol(name)?) {
                        Some(Local::Term(term)) if term.kind == Kind::Data => {
                            Some(term.constant.clone())
                        }
                        Some(_) => None,
                        None => self.known(name.name.as_str()).cloned(),
                    };
                }
                _ => return None,
            },
        };
        self.graph.member(&object, &key).cloned()
    }

    pub fn literal(&self, span: Span) -> Option<Value> {
        let site = self.project.site_of(self.file, span)?;
        self.graph.literals.get(&site).cloned()
    }

    pub fn is_table(&self, expression: &Expression<'a>) -> bool {
        self.graph_value(expression).is_some_and(|value| {
            self.graph.plain(&value, 0).is_none()
                && (self.graph.array(&value).is_some() || self.graph.object(&value).is_some())
        })
    }

    pub fn known_items(&self, list: &Term) -> Option<Vec<Result<Term>>> {
        let items = self.graph.array(&list.constant)?;
        (list.kind == Kind::Data).then(|| {
            let items = items.iter().enumerate();
            items
                .map(|(at, item)| {
                    self.known_part(item.clone(), format!("{}[{at}]", list.code), &list.constant)
                })
                .collect()
        })
    }

    pub fn module_part(&mut self, member: &StaticMemberExpression<'a>) -> Result<Option<Term>> {
        let Expression::Identifier(module) = member.object.get_inner_expression() else {
            return Ok(None);
        };
        let name = member.property.name.as_str();
        let place = self
            .symbol(module)
            .and_then(|symbol| self.project.module_part(self.file, symbol, name));
        let (Some(place), Some(own)) = (place, self.known(module.name.as_str())) else {
            return Ok(None);
        };
        let value = self.graph.member(own, name);
        self.outer_value(name, place, value).map(Some)
    }

    fn node_called(&self, callee: &Expression<'a>) -> Option<NodeIndex> {
        let value = self.graph_value(callee)?;
        match self.graph.item(&value) {
            Item::Node(index, node)
                if node.site.is_some() && matches!(node.kind, NodeKind::Function { .. }) =>
            {
                Some(index)
            }
            _ => None,
        }
    }

    pub fn site_called(&self, callee: &Expression<'a>) -> Option<Called<'t, 'a>> {
        let Some(index) = self.node_called(callee) else {
            return self.function_at_top(callee);
        };
        let node = &self.graph.nodes[index];
        let (Some(site), NodeKind::Function { environment, .. }) = (node.site, &node.kind) else {
            return None;
        };
        let source = source(self.project, site)?;
        let file = self.project.sites[site].file;
        let captured = self.graph.captured.get(&index);
        let can_reach = captured.is_none_or(|captured| {
            let is_known = |symbol| self.locals.contains_key(symbol);
            file == self.file && captured.iter().all(is_known)
        });
        can_reach.then(|| Called {
            file,
            source,
            environment: captured.is_none().then_some(environment.as_slice()),
        })
    }

    fn function_at_top(&self, callee: &Expression<'a>) -> Option<Called<'t, 'a>> {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        if self.known(&name.name).is_some() {
            return None;
        }
        let symbol = self.symbol(name)?;
        let Resolved::Local(file, symbol) = self.project.resolve(self.file, symbol) else {
            return None;
        };
        let scoping = self.project.files[file].semantic.scoping();
        let is_at_top = scoping.symbol_scope_id(symbol) == scoping.root_scope_id();
        if !is_at_top || scoping.symbol_is_mutated(symbol) {
            return None;
        }
        Some(Called {
            file,
            source: function_of(self.project, file, symbol)?,
            environment: Some(&[]),
        })
    }

    pub fn helper_at(&mut self, callee: &Expression<'a>) -> Result<(Self, Source<'a>)> {
        let calls = format!("calls {}", self.snippet(callee));
        let Some(called) = self.site_called(callee) else {
            return stop(calls);
        };
        let source = called.source;
        if self.depth >= MAX_DEPTH {
            let key = (called.file, source.span.start);
            return stop(match self.mode.inlined.get(&key) {
                Some(reason) => reason.clone().through(calls),
                None => calls.into(),
            });
        }
        let mut inner = match called.environment {
            Some(environment) => self.outside(called.file, environment),
            None => self.nested(),
        };
        inner.owner = match part(callee) {
            Some(Part::Static(member)) => self.graph_value(&member.object),
            Some(Part::Computed(member)) => self.graph_value(&member.object),
            _ => None,
        };
        Ok((inner, source))
    }

    pub fn name_of(&mut self, callee: &Expression<'a>) -> Option<String> {
        let (file, source) = self.function_called(callee)?;
        match (
            self.place_names(file, &source),
            callee.get_inner_expression(),
        ) {
            (Some(path), _) => Some(path.join("_")),
            (None, Expression::Identifier(name)) => Some(name.name.to_string()),
            _ => None,
        }
    }

    pub fn place_names(&self, file: FileId, source: &Source<'a>) -> Option<Vec<String>> {
        let semantic = &self.project.files[file].semantic;
        let (nodes, scoping) = (semantic.nodes(), semantic.scoping());
        let named = |id: &BindingIdentifier<'a>| {
            let is_at_top = scoping.symbol_scope_id(id.symbol_id()) == scoping.root_scope_id();
            is_at_top.then(|| id.name.to_string())
        };
        let site = self.project.site_of(file, source.span)?;
        let mut node = self.project.sites[site].node;
        if let AstKind::Function(function) = nodes.kind(node)
            && function.is_declaration()
        {
            return Some(vec![named(function.id.as_ref()?)?]);
        }
        let mut path = Vec::new();
        loop {
            node = nodes.parent_id(node);
            match nodes.kind(node) {
                AstKind::ObjectProperty(property) => path.insert(0, json::key(&property.key)?),
                AstKind::ObjectMethodProperty(method) => path.insert(0, json::key(&method.key)?),
                AstKind::MethodDefinition(method) => path.insert(0, json::key(&method.key)?),
                AstKind::PropertyDefinition(property) => {
                    path.insert(0, json::key(&property.key)?);
                }
                AstKind::VariableDeclarator(declarator) => {
                    path.insert(0, named(declarator.id.get_binding_identifier()?)?);
                    return Some(path);
                }
                AstKind::Class(class) => {
                    path.insert(0, named(class.id.as_ref()?)?);
                    return Some(path);
                }
                AstKind::ExportDefaultDeclaration(_) => return (!path.is_empty()).then_some(path),
                AstKind::ClassBody(_)
                | AstKind::ObjectExpression(_)
                | AstKind::ParenthesizedExpression(_)
                | AstKind::TSAsExpression(_)
                | AstKind::TSNonNullExpression(_)
                | AstKind::TSSatisfiesExpression(_) => {}
                _ => return None,
            }
        }
    }

    pub fn has_one_owner(&self, file: FileId, source: &Source<'a>) -> bool {
        let site = self.project.site_of(file, source.span);
        let is_own = |value: &Value| matches!(self.graph.item(value), Item::Node(_, node) if node.site == site);
        let owners = self.graph.nodes.iter().filter(|node| match &node.kind {
            NodeKind::Function { properties, .. } | NodeKind::Object { properties } => {
                properties.iter().any(|(_, value)| is_own(value))
            }
            _ => false,
        });
        owners.count() < 2
    }

    pub fn repeats_parameter(&self, file: FileId, source: &Source<'a>) -> bool {
        let semantic = &self.project.files[file].semantic;
        source.patterns().iter().any(|pattern| {
            let names = pattern.get_binding_identifiers();
            names
                .iter()
                .any(|name| semantic.symbol_references(name.symbol_id()).count() > 1)
        })
    }

    pub fn is_own_member(&self, callee: &Expression<'a>) -> bool {
        let object = match part(callee) {
            Some(Part::Static(member)) => &member.object,
            Some(Part::Computed(member)) => &member.object,
            _ => return false,
        };
        if self.is_own_part(callee) {
            return true;
        }
        self.node_called(callee).is_some() && !self.is_changed_later(object)
    }

    fn is_changed_later(&self, object: &Expression<'a>) -> bool {
        match (part(object), object.get_inner_expression()) {
            (Some(Part::Static(member)), _) => self.is_changed_later(&member.object),
            (Some(Part::Computed(member)), _) => self.is_changed_later(&member.object),
            (_, Expression::Identifier(name)) => self.symbol(name).is_some_and(|symbol| {
                let place = self.project.resolve(self.file, symbol);
                matches!(place, Resolved::Local(..)) && self.project.is_changed(&place)
            }),
            _ => false,
        }
    }

    pub fn choice(&mut self, object: &Term, key: &Term) -> Result<Option<Term>> {
        let Some(options) = self.graph.object(&object.constant) else {
            return Ok(None);
        };
        let options: Map<String, Value> = options.iter().cloned().collect();
        if object.kind != Kind::Data || options.is_empty() {
            return Ok(None);
        }
        Ok(Some(Term {
            constant: options.into(),
            is_place: key.is_place,
            ..Term::new(self.reference(key)?, Kind::Choice)
        }))
    }

    pub fn either(&self, test: &str, yes: &Term, no: &Term) -> Option<Term> {
        let is_choice = |term: &Term| matches!(term.kind, Kind::Choice | Kind::Data);
        if !is_choice(yes) || !is_choice(no) {
            return None;
        }
        let mut options = Map::new();
        let mut codes = Vec::new();
        for (term, name) in [(yes, yes.code.as_str()), (no, OTHERWISE)] {
            codes.push(match (term.kind, term.constant.as_object()) {
                (Kind::Choice, Some(own)) if !options.contains_key(OTHERWISE) => {
                    options.extend(own.clone());
                    bare(&term.code).to_string()
                }
                (Kind::Data, _) if !options.contains_key(OTHERWISE) => {
                    options.insert(name.into(), term.constant.clone());
                    quote(&term.code)
                }
                _ => return None,
            });
        }
        let code = format!("(if {test} {{ {} }} else {{ {} }})", codes[0], codes[1]);
        Some(Term {
            constant: options.into(),
            ..Term::new(code, Kind::Choice)
        })
    }

    pub fn with_other(&self, choice: &Term, other: &Term) -> Option<Term> {
        let mut choice = choice.clone();
        let options = choice.constant.as_object_mut()?;
        if options.contains_key(OTHERWISE) || other.kind != Kind::Data {
            return None;
        }
        options.insert(OTHERWISE.into(), other.constant.clone());
        Some(choice)
    }

    fn chosen(&self, choice: &Term, arms: &[(String, String)]) -> String {
        let (others, own): (Vec<_>, Vec<_>) =
            arms.iter().partition(|(option, _)| option == OTHERWISE);
        let arms: Vec<String> = own
            .into_iter()
            .chain(others)
            .map(|(option, code)| match option.as_str() {
                OTHERWISE => format!("_ => {code},"),
                option => format!("{} => {code},", quote(option)),
            })
            .collect();
        match self.copies.contains(&choice.code) {
            true => format!("(match {} {{\n{}\n}})", choice.code, arms.join("\n")),
            false => format!(
                "(match &*{}.key() {{\n{}\n}})",
                choice.code,
                arms.join("\n")
            ),
        }
    }

    pub fn is_known(&self, choice: &Term) -> Condition {
        let options = choice.constant.as_object().into_iter().flatten();
        let names: Vec<&String> = options.map(|(name, _)| name).collect();
        if names.iter().any(|name| *name == OTHERWISE) {
            return Condition::constant(true);
        }
        let key = match self.copies.contains(&choice.code) {
            true => choice.code.clone(),
            false => format!("&*{}.key()", choice.code),
        };
        let names: Vec<String> = names.into_iter().map(|name| quote(name)).collect();
        Condition::new(format!("matches!({key}, {})", names.join(" | ")))
    }

    pub fn chooses_functions(&self, choice: &Term) -> bool {
        let mut options = choice.constant.as_object().into_iter().flatten();
        options.all(|(_, value)| {
            matches!(self.graph.item(value), Item::Node(_, node)
                if matches!(node.kind, NodeKind::Function { .. }))
        })
    }

    pub fn choice_member(&mut self, choice: &Term, key: &str) -> Result<Term> {
        let mut parts = Map::new();
        for (option, value) in choice.constant.as_object().into_iter().flatten() {
            if let Some(value) = self.graph.member(value, key) {
                parts.insert(option.clone(), value.clone());
            }
        }
        let plain = parts.iter().map(|(option, value)| {
            let value = self.graph.plain(value, 0)?;
            (!self.graph.holds_environment(&value)).then(|| (option.clone(), value))
        });
        match plain.collect::<Option<Map<_, _>>>() {
            Some(plain) if plain.contains_key(OTHERWISE) => {
                let is_text = plain.values().all(Value::is_string);
                let arms = plain.iter().map(|(option, value)| {
                    let term = Term::constant(value.clone());
                    let code = match is_text {
                        true => self.reference(&term)?,
                        false => self.json_option(&term, true)?,
                    };
                    Ok((option.clone(), code))
                });
                let arms: Vec<_> = arms.collect::<Result<_>>()?;
                let kind = if is_text { Kind::Text } else { Kind::Owned };
                Ok(Term::new(self.chosen(choice, &arms), kind))
            }
            Some(plain) => {
                let parts = self.reference(&Term::constant(plain.into()))?;
                let key = match self.copies.contains(&choice.code) {
                    true => choice.code.clone(),
                    false => format!("&{}.key()", choice.code),
                };
                let code = format!("{parts}.prop({key}).cloned()");
                Ok(Term::new(code, Kind::Owned))
            }
            None => Ok(Term {
                constant: parts.into(),
                ..choice.clone()
            }),
        }
    }

    pub fn call_choice(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        if self.chosen.is_some() || self.graph_value(&call.callee).is_some() {
            return Ok(None);
        }
        let choice = match (part(&call.callee), call.callee.get_inner_expression()) {
            (Some(Part::Static(_) | Part::Computed(_)), _) | (_, Expression::Identifier(_)) => {
                match self.try_out(|own| own.value(&call.callee)) {
                    Ok(term) if term.kind == Kind::Choice => term,
                    _ => return Ok(None),
                }
            }
            _ => return Ok(None),
        };
        let mut arms = Vec::new();
        let names = self.names.clone();
        for (option, value) in choice.constant.as_object().into_iter().flatten() {
            self.names = names.clone();
            self.chosen = Some((call.callee.span(), value.clone()));
            let term = self.call(call);
            self.chosen = None;
            let term = term?;
            let code = match term.kind {
                Kind::Undefined if !term.is_nothing() => {
                    format!("{{\n{};\nNone\n}}", term.code)
                }
                _ => bare(&self.json_option(&term, true)?).to_string(),
            };
            arms.push((option.clone(), code));
        }
        self.names = names;
        if arms.iter().all(|(option, _)| option != OTHERWISE) {
            let code = match call.optional {
                true => "None".to_string(),
                false => {
                    self.must_throw()?;
                    let callee = self.snippet(&call.callee);
                    let message = format!("{} is not a function", callee.trim_matches('`'));
                    format!("return Err(Error::internal({}))", quote(&message))
                }
            };
            arms.push((OTHERWISE.into(), code));
        }
        let code = self.chosen(&choice, &arms);
        Ok(Some(Term::new(code, Kind::Owned)))
    }

    pub fn lacks(&self, value: &Value, key: &str) -> bool {
        matches!(self.graph.item(value), Item::Node(_, node)
            if node.site.is_some() && matches!(node.kind, NodeKind::Object { .. }))
            && !OBJECT_KEYS.contains(&key)
    }

    fn is_filled_later(&self, name: &str) -> bool {
        let key = name.rsplit('.').next().unwrap_or(name);
        let changes = ["add", "clear", "delete", "set"].map(|step| format!(".{key}.{step}("));
        let mut files = self.project.files.iter();
        files.any(|file| changes.iter().any(|change| file.source.contains(change)))
    }

    fn is_written_value(&self, value: &Value) -> bool {
        let Item::Node(_, node) = self.graph.item(value) else {
            return false;
        };
        node.site.is_some_and(|site| {
            let site = &self.project.sites[site];
            self.project.is_written(site.file, site.span)
        })
    }

    pub fn known_part(&self, value: Value, name: String, owner: &Value) -> Result<Term> {
        let is_setting = |plain: &Value| {
            self.graph.holds_environment(plain)
                && !self.is_written_value(owner)
                && !self.is_written_value(&value)
        };
        if let Some(term) = self.known_schema(&value)? {
            return Ok(term);
        }
        if let Some(plain) = self.graph.plain(&value, 0) {
            return match is_setting(&plain) {
                true => stop(format!("reads `{name}`")),
                false => Ok(Term::constant(plain)),
            };
        }
        match self.graph.item(&value) {
            Item::Undefined => Ok(Term::undefined()),
            Item::Plain(Value::Object(number)) => match self.special_number(number) {
                Some(term) => term,
                None => stop(format!("reads `{name}`")),
            },
            Item::Node(_, node)
                if let NodeKind::Other {
                    name: class, text, ..
                } = &node.kind
                    && class == "RegExp" =>
            {
                texts::pattern_of(text)
            }
            Item::Node(..)
                if let Some((class @ ("Map" | "Set"), items)) = self.graph.collection(&value)
                    && !is_setting(&items)
                    && !self.is_filled_later(&name) =>
            {
                let kind = if class == "Map" { Kind::Map } else { Kind::Set };
                let code = format!("{class}::new({})", value_code(&items));
                Ok(Term::new(code, kind))
            }
            Item::Node(_, node) if !matches!(node.kind, NodeKind::Other { .. }) => Ok(Term {
                constant: value,
                ..Term::new(name, Kind::Data)
            }),
            _ => stop(format!("reads `{name}`")),
        }
    }
}
