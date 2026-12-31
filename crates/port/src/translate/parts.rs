use oxc::{
    ast::{
        AstKind,
        ast::{BindingPattern, Expression, FormalParameter, ObjectPattern, TSType, TSTypeName},
    },
    semantic::{NodeId, SymbolId},
    span::{GetSpan, Span},
};

use super::{
    Kind, Local, Part, Result, Source, Stop, Term, Translator,
    calls::single,
    functions::function_of,
    local_api,
    lost::happens_once,
    options::{Given, Options},
    part, source_of, stop,
    values::Property,
};
use crate::{
    json,
    project::{FileId, Project, Resolved},
};

pub const PARTS: &str = "\u{3}parts_";
const FIRST_PART: usize = 1 << 30;
const MAX_STEPS: usize = 8;
const NEEDED: &[&str] = &["err", "error", "payload", "req"];
const FETCH: &[&str] = &["body", "cache", "headers", "method", "next", "signal"];
const REQUESTS: &[&str] = &["payload", "req", "request"];
const GIVEN: &[&str] = &["Args", "Context", "Input", "Options", "Params", "Props"];
const METHODS: &[&str] = &[
    "add",
    "all",
    "at",
    "catch",
    "charAt",
    "charCodeAt",
    "clear",
    "codePointAt",
    "concat",
    "delete",
    "endsWith",
    "entries",
    "every",
    "exec",
    "fill",
    "filter",
    "finally",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "flatMap",
    "forEach",
    "get",
    "has",
    "hasOwnProperty",
    "includes",
    "indexOf",
    "join",
    "keys",
    "lastIndexOf",
    "localeCompare",
    "map",
    "match",
    "matchAll",
    "normalize",
    "padEnd",
    "padStart",
    "pop",
    "push",
    "reduce",
    "reduceRight",
    "repeat",
    "replace",
    "replaceAll",
    "reverse",
    "search",
    "set",
    "shift",
    "slice",
    "some",
    "sort",
    "splice",
    "split",
    "startsWith",
    "substr",
    "substring",
    "test",
    "then",
    "trim",
    "trimEnd",
    "trimStart",
    "unshift",
    "valueOf",
    "values",
];

struct Found {
    keys: Vec<String>,
    is_needed: bool,
    seen: Vec<(FileId, SymbolId)>,
}

impl<'a> Project<'a> {
    pub fn parts_of(&self, file: FileId, parameter: &FormalParameter<'a>) -> Option<Vec<String>> {
        let mut found = Found {
            keys: Vec::new(),
            is_needed: false,
            seen: Vec::new(),
        };
        self.find_parts(file, parameter, &mut found)?;
        (found.is_needed && !found.keys.is_empty()).then_some(found.keys)
    }

    pub fn part_uses(&self, file: FileId, symbol: SymbolId, key: &str) -> Vec<NodeId> {
        let semantic = &self.files[file].semantic;
        let nodes = semantic.nodes();
        let references = semantic.symbol_references(symbol);
        references
            .filter_map(|reference| {
                let (_, outer) = self.around(file, reference.node_id());
                match nodes.kind(outer) {
                    AstKind::StaticMemberExpression(member) if member.property.name == key => {
                        Some(outer)
                    }
                    _ => None,
                }
            })
            .collect()
    }

    pub fn around(&self, file: FileId, node: NodeId) -> (NodeId, NodeId) {
        let nodes = self.files[file].semantic.nodes();
        let (mut node, mut outer) = (node, nodes.parent_id(node));
        while matches!(
            nodes.kind(outer),
            AstKind::ParenthesizedExpression(_)
                | AstKind::TSAsExpression(_)
                | AstKind::TSNonNullExpression(_)
        ) {
            (node, outer) = (outer, nodes.parent_id(outer));
        }
        (node, outer)
    }

    pub fn takes_options(
        &self,
        file: FileId,
        parameter: &FormalParameter<'a>,
        result: Option<&Expression<'a>>,
    ) -> bool {
        let result = result.map(|own| own.get_inner_expression().span());
        self.passes_options(file, parameter, result, 0)
    }

    fn passes_options(
        &self,
        file: FileId,
        parameter: &FormalParameter<'a>,
        result: Option<Span>,
        steps: usize,
    ) -> bool {
        let is_empty = |own: &Expression<'a>| matches!(own.get_inner_expression(), Expression::ObjectExpression(own) if own.properties.is_empty());
        let is_plain = parameter.initializer.as_deref().is_none_or(is_empty)
            && parameter.type_annotation.as_ref().is_none_or(|own| {
                !own.type_annotation.is_keyword()
                    || matches!(
                        own.type_annotation,
                        TSType::TSAnyKeyword(_) | TSType::TSObjectKeyword(_)
                    )
            });
        match &parameter.pattern {
            BindingPattern::BindingIdentifier(name) => {
                is_plain && self.are_options(file, name.symbol_id(), result, steps)
            }
            BindingPattern::ObjectPattern(pattern) => pattern.rest.as_ref().is_some_and(|rest| {
                let name = rest.argument.get_binding_identifier();
                let mut names = pattern.properties.iter();
                is_plain
                    && names.all(|own| own.value.get_binding_identifier().is_some())
                    && name
                        .is_some_and(|own| self.are_options(file, own.symbol_id(), result, steps))
            }),
            _ => false,
        }
    }

    pub fn are_options(
        &self,
        file: FileId,
        symbol: SymbolId,
        result: Option<Span>,
        steps: usize,
    ) -> bool {
        let semantic = &self.files[file].semantic;
        let nodes = semantic.nodes();
        let mut is_given = false;
        steps < MAX_STEPS
            && semantic.symbol_references(symbol).all(|reference| {
                let (_, outer) = self.around(file, reference.node_id());
                if !reference.is_write()
                    && let AstKind::StaticMemberExpression(_) = nodes.kind(outer)
                {
                    let (_, user) = self.around(file, outer);
                    return !matches!(
                        nodes.kind(user),
                        AstKind::AssignmentExpression(_)
                            | AstKind::UnaryExpression(_)
                            | AstKind::UpdateExpression(_)
                    );
                }
                let is_option = self.gives_options(file, reference.node_id(), result, steps);
                is_given |= is_option;
                is_option
            })
            && is_given
    }

    fn gives_options(
        &self,
        file: FileId,
        node: NodeId,
        result: Option<Span>,
        steps: usize,
    ) -> bool {
        let semantic = &self.files[file].semantic;
        let nodes = semantic.nodes();
        if result == Some(nodes.kind(node).span()) {
            return true;
        }
        let (node, outer) = self.around(file, node);
        let at = nodes.kind(node).span();
        match nodes.kind(outer) {
            AstKind::SpreadElement(_) => {
                self.gives_options(file, nodes.parent_id(outer), result, steps)
            }
            AstKind::VariableDeclarator(own) => own
                .id
                .get_binding_identifier()
                .is_some_and(|own| self.are_options(file, own.symbol_id(), result, steps + 1)),
            AstKind::CallExpression(call) => {
                let mut given = call.arguments.iter();
                let Some(at) = given.position(|argument| argument.span() == at) else {
                    return false;
                };
                if matches!(part(&call.callee), Some(Part::Static(callee))
                    if local_api::is_method(callee.property.name.as_str()))
                {
                    return at == 0 && result.is_none();
                }
                let Expression::Identifier(callee) = call.callee.get_inner_expression() else {
                    return false;
                };
                let reference = semantic.scoping().get_reference(callee.reference_id());
                let Some(Resolved::Local(from, symbol)) =
                    reference.symbol_id().map(|own| self.resolve(file, own))
                else {
                    return false;
                };
                let Some(source) = function_of(self, from, symbol) else {
                    return false;
                };
                let Some(parameter) = source.parameters.items.get(at) else {
                    return false;
                };
                if self.passes_options(from, parameter, None, steps + 1) {
                    return result.is_none();
                }
                let value = single(source.body).map(|own| own.get_inner_expression().span());
                value.is_some()
                    && self.passes_options(from, parameter, value, steps + 1)
                    && self.gives_options(file, outer, result, steps + 1)
            }
            _ => false,
        }
    }

    fn is_own_object(&self, file: FileId, own: &TSType<'a>, steps: usize) -> bool {
        match own {
            TSType::TSTypeLiteral(_) => true,
            TSType::TSParenthesizedType(own) => {
                self.is_own_object(file, &own.type_annotation, steps)
            }
            TSType::TSIntersectionType(own) => {
                let mut types = own.types.iter();
                types.all(|own| self.is_own_object(file, own, steps))
            }
            TSType::TSTypeReference(own) => {
                let TSTypeName::IdentifierReference(name) = &own.type_name else {
                    return false;
                };
                let nodes = self.files[file].semantic.nodes();
                let scoping = self.files[file].semantic.scoping();
                let Some(symbol) = scoping.get_reference(name.reference_id()).symbol_id() else {
                    let given = own
                        .type_arguments
                        .as_ref()
                        .and_then(|own| own.params.first());
                    return name.name == "RequestInit"
                        || matches!(name.name.as_str(), "Omit" | "Partial" | "Pick" | "Readonly")
                            && given.is_some_and(|own| self.is_own_object(file, own, steps));
                };
                let node = scoping.symbol_declaration(symbol);
                match nodes.kind(node) {
                    AstKind::TSTypeAliasDeclaration(own) if steps < MAX_STEPS => {
                        self.is_own_object(file, &own.type_annotation, steps + 1)
                    }
                    AstKind::TSInterfaceDeclaration(own) => own.extends.is_empty(),
                    AstKind::ImportSpecifier(_) => match nodes.parent_kind(node) {
                        AstKind::ImportDeclaration(import) => {
                            let from = import.source.value.as_str().unwrap_or_default();
                            from.starts_with(['.', '~', '#'])
                                || from.starts_with("@/")
                                || GIVEN.iter().any(|end| name.name.ends_with(end))
                        }
                        _ => false,
                    },
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn function_named(
        &self,
        file: FileId,
        callee: &Expression<'a>,
    ) -> Option<(FileId, Source<'a>)> {
        match callee.get_inner_expression() {
            Expression::Identifier(name) => {
                let scoping = self.files[file].semantic.scoping();
                let symbol = scoping.get_reference(name.reference_id()).symbol_id()?;
                let Resolved::Local(file, symbol) = self.resolve(file, symbol) else {
                    return None;
                };
                Some((file, function_of(self, file, symbol)?))
            }
            Expression::CallExpression(maker) => {
                let (file, maker) = self.function_named(file, &maker.callee)?;
                let node = match single(maker.body)?.get_inner_expression() {
                    Expression::ArrowFunctionExpression(own) => own.node_id(),
                    Expression::FunctionExpression(own) => own.node_id(),
                    _ => return None,
                };
                let made = source_of(self.files[file].semantic.nodes().kind(node))?;
                Some((file, made))
            }
            _ => None,
        }
    }

    fn find_parts(
        &self,
        file: FileId,
        parameter: &FormalParameter<'a>,
        found: &mut Found,
    ) -> Option<()> {
        let BindingPattern::BindingIdentifier(name) = &parameter.pattern else {
            return None;
        };
        let place = (file, name.symbol_id());
        if found.seen.contains(&place) {
            return Some(());
        }
        let is_object = match &parameter.type_annotation {
            Some(own) => self.is_own_object(file, &own.type_annotation, 0),
            None => !REQUESTS.contains(&name.name.as_str()),
        };
        if parameter.initializer.is_some() || !is_object || found.seen.len() > MAX_STEPS {
            return None;
        }
        found.seen.push(place);
        let semantic = &self.files[file].semantic;
        let nodes = semantic.nodes();
        for reference in semantic.symbol_references(name.symbol_id()) {
            if reference.is_write() {
                return None;
            }
            let (node, outer) = self.around(file, reference.node_id());
            let at = nodes.kind(node).span();
            match nodes.kind(outer) {
                AstKind::StaticMemberExpression(member) if member.object.span() == at => {
                    let key = member.property.name.as_str();
                    let (own, user) = self.around(file, outer);
                    let own = nodes.kind(own).span();
                    let is_called = match nodes.kind(user) {
                        AstKind::AssignmentExpression(assignment)
                            if assignment.left.span() == own =>
                        {
                            return None;
                        }
                        AstKind::UnaryExpression(unary) if unary.operator.is_delete() => {
                            return None;
                        }
                        AstKind::UpdateExpression(_) => return None,
                        AstKind::CallExpression(call) => call.callee.span() == own,
                        _ => false,
                    };
                    found.is_needed |= NEEDED.contains(&key) || is_called && !is_method(key);
                    found.add(key.into());
                }
                AstKind::VariableDeclarator(own) => {
                    let BindingPattern::ObjectPattern(pattern) = &own.id else {
                        return None;
                    };
                    if pattern.rest.is_some() {
                        return None;
                    }
                    found.add_all(pattern)?;
                }
                AstKind::CallExpression(call) => {
                    let mut given = call.arguments.iter();
                    let at = given.position(|argument| argument.span() == at)?;
                    if at == 1
                        && self.global_name(file, &call.callee, 0).as_deref() == Some("fetch")
                    {
                        FETCH.iter().for_each(|key| found.add((*key).into()));
                        found.is_needed = true;
                        continue;
                    }
                    let (file, source) = self.function_named(file, &call.callee)?;
                    let given = source.parameters.items.get(at)?;
                    let BindingPattern::ObjectPattern(pattern) = &given.pattern else {
                        self.find_parts(file, given, found)?;
                        continue;
                    };
                    if pattern.rest.is_some() || given.initializer.is_some() {
                        return None;
                    }
                    found.add_all(pattern)?;
                }
                _ => return None,
            }
        }
        Some(())
    }
}

impl Found {
    fn add_all(&mut self, pattern: &ObjectPattern<'_>) -> Option<()> {
        for property in &pattern.properties {
            let key = json::key(&property.key)?;
            self.is_needed |= NEEDED.contains(&&*key);
            self.add(key);
        }
        Some(())
    }

    fn add(&mut self, key: String) {
        if !self.keys.contains(&key) {
            self.keys.push(key);
        }
    }
}

fn is_method(key: &str) -> bool {
    let after = ["get", "set", "to"]
        .iter()
        .find_map(|start| key.strip_prefix(start));
    METHODS.contains(&key) || after.is_some_and(|rest| rest.starts_with(char::is_uppercase))
}

pub fn is_part(symbol: SymbolId) -> bool {
    symbol.index() >= FIRST_PART
}

impl<'a> Translator<'_, 'a> {
    pub fn bind_parts(&mut self, owner: SymbolId, parts: Vec<(String, Local<'a>)>) {
        let name = format!("{PARTS}{}", owner.index());
        for (key, part) in parts {
            let symbol = SymbolId::from_usize(FIRST_PART + self.parts.len());
            let symbol = *self.parts.entry(format!("{name}.{key}")).or_insert(symbol);
            self.locals.insert(symbol, part);
        }
        let term = Term::place(name, Kind::Parts);
        self.locals.insert(owner, Local::Term(term));
    }

    pub fn given_parts(
        &mut self,
        inner: &mut Self,
        mut keys: Vec<String>,
        argument: &Expression<'a>,
    ) -> Result<Option<Vec<(String, Local<'a>)>>> {
        let own = argument.get_inner_expression();
        let mut parts = Vec::new();
        let Expression::ObjectExpression(object) = own else {
            let Some(Local::Term(object)) = self.local_of(own) else {
                return Ok(None);
            };
            if object.kind != Kind::Parts {
                return Ok(None);
            }
            let object = object.clone();
            for key in keys {
                let part = self.member(&object, &key)?;
                parts.push((key, Local::Term(part)));
            }
            return Ok(Some(parts));
        };
        let properties = self.properties(object)?;
        keys.sort_by_key(|key| {
            let is_own =
                |property: &Property| matches!(property, Property::Value(own, _) if own == key);
            properties.iter().rposition(is_own)
        });
        for key in keys {
            let mut value = None;
            for property in &properties {
                match property {
                    Property::Value(own, given) if *own == key => value = Some(*given),
                    Property::Spread(_) => return Ok(None),
                    _ => {}
                }
            }
            let part = match value {
                Some(value) => self.given_part(inner, &key, value)?,
                None => Local::Term(Term::undefined()),
            };
            parts.push((key, part));
        }
        Ok(Some(parts))
    }

    pub fn bind_known_parts(
        &mut self,
        inner: &mut Self,
        pattern: &ObjectPattern<'a>,
        argument: &Expression<'a>,
    ) -> Result<bool> {
        let object = match self.local_of(argument) {
            Some(Local::Term(own)) if own.kind == Kind::Parts && pattern.rest.is_none() => {
                own.clone()
            }
            _ => return Ok(false),
        };
        for property in &pattern.properties {
            let Some(key) = json::key(&property.key) else {
                return Ok(false);
            };
            let term = self.member(&object, &key).map_err(Stop::outside);
            inner.bind(&property.value, term);
        }
        Ok(true)
    }

    fn given_part(
        &mut self,
        inner: &mut Self,
        key: &str,
        value: &Expression<'a>,
    ) -> Result<Local<'a>> {
        if inner.is_nested
            && let Some(source) = self.function_at(value)
        {
            return Ok(Local::Function(source));
        }
        let term = self.value(value).map_err(Stop::outside)?;
        Ok(Local::Term(match self.acts(&term) || happens_once(&term) {
            true => {
                let mut first = std::mem::take(&mut inner.first);
                let term = inner.declare_as(key, term, &mut first);
                inner.first = first;
                term
            }
            false => term,
        }))
    }

    pub fn bind_options(
        &mut self,
        inner: &mut Self,
        parameter: &FormalParameter<'a>,
        argument: Option<&Expression<'a>>,
    ) -> Result<()> {
        let mut parts: Vec<(String, Local<'a>)> = Vec::new();
        let options = match argument {
            Some(options) => self.options_of("a function", options)?,
            None => Vec::new(),
        };
        for option in options {
            let (key, value) = match option {
                Options::One(key, value) => (key, value),
                Options::Sometimes(test, given) => {
                    let former: Vec<_> = parts
                        .iter()
                        .filter_map(|(key, own)| match own {
                            Local::Term(term) => Some((key.clone(), term.clone())),
                            _ => None,
                        })
                        .collect();
                    let new =
                        self.chosen_options("option", test, given, &former, &mut inner.first)?;
                    parts.retain(|(own, _)| new.iter().all(|(key, _)| key != own));
                    parts.extend(new.into_iter().map(|(key, own)| (key, Local::Term(own))));
                    continue;
                }
            };
            let part = match value {
                Given::Known(term) => Local::Term(*term),
                Given::Own(value) if inner.is_nested && self.function_at(value).is_some() => {
                    self.given_part(inner, &key, value)?
                }
                Given::Own(value) => {
                    let term = self.known_option(&key, value).map_err(Stop::outside)?;
                    Local::Term(match self.acts(&term) {
                        true => {
                            let mut first = std::mem::take(&mut inner.first);
                            let term = inner.declare_as(&key, term, &mut first);
                            inner.first = first;
                            term
                        }
                        false => term,
                    })
                }
            };
            parts.push((key, part));
        }
        let BindingPattern::ObjectPattern(pattern) = &parameter.pattern else {
            if let Some(name) = parameter.pattern.get_binding_identifier() {
                inner.bind_parts(name.symbol_id(), parts);
            }
            return Ok(());
        };
        for property in &pattern.properties {
            let (Some(key), Some(name)) = (
                json::key(&property.key),
                property.value.get_binding_identifier(),
            ) else {
                return stop("computes options that are passed on");
            };
            let own = parts.iter().position(|(own, _)| *own == key);
            let part = own.map(|at| parts.remove(at).1);
            let part = part.unwrap_or_else(|| Local::Term(Term::undefined()));
            inner.locals.insert(name.symbol_id(), part);
        }
        let rest = pattern.rest.as_ref();
        if let Some(rest) = rest.and_then(|own| own.argument.get_binding_identifier()) {
            inner.bind_parts(rest.symbol_id(), parts);
        }
        Ok(())
    }

    pub fn part_of(&mut self, object: &Term, key: &str) -> Result<Term> {
        let symbol = self.parts.get(&format!("{}.{key}", object.code)).copied();
        let term = symbol.and_then(|symbol| self.local_value(symbol, key));
        let is_own = |own: &Local| matches!(own, Local::Term(own) if own.code == object.code);
        match term {
            Some(term) => term,
            None if self.locals.values().any(is_own) => Ok(Term::undefined()),
            None => stop("uses an object of the function around it"),
        }
    }

    pub fn is_own_part(&self, callee: &Expression<'a>) -> bool {
        match self.local_of(callee) {
            Some(Local::Function(_) | Local::OwnFunction(_)) => true,
            Some(Local::Term(term)) => matches!(term.kind, Kind::Function(_)),
            _ => false,
        }
    }

    pub fn local_of(&self, expression: &Expression<'a>) -> Option<&Local<'a>> {
        let own = expression.get_inner_expression();
        if let Expression::Identifier(name) = own {
            return self.locals.get(&self.symbol(name)?);
        }
        let Some(Part::Static(member)) = part(own) else {
            return None;
        };
        let Some(Local::Term(object)) = self.local_of(&member.object) else {
            return None;
        };
        let place = format!("{}.{}", object.code, member.property.name);
        self.locals.get(self.parts.get(&place)?)
    }
}
