use std::collections::BTreeMap;

use oxc::{
    ast::{
        AstKind,
        ast::{
            Class, ClassElement, Expression, FormalParameterKind, MethodDefinitionKind,
            ObjectPropertyKind,
        },
    },
    semantic::NodeId,
    span::{GetSpan, Span},
};

use crate::{
    json,
    methods::is_method,
    project::{FileId, Project, SiteId, SiteKind, Source},
};

pub struct Captures(pub Vec<String>);

struct Edits(Vec<Edit>);

struct Edit {
    at: u32,
    until: u32,
    order: (u8, i64),
    text: String,
}

impl Edits {
    fn wrap(&mut self, start: u32, end: u32, before: String, after: String) {
        self.0.push(Edit {
            at: start,
            until: start,
            order: (1, -i64::from(end)),
            text: before,
        });
        self.0.push(Edit {
            at: end,
            until: end,
            order: (0, -i64::from(start)),
            text: after,
        });
    }

    fn surround(&mut self, start: u32, end: u32, before: String) {
        self.insert(start, before);
        self.0.push(Edit {
            at: end,
            until: end,
            order: (0, i64::MAX),
            text: ")".into(),
        });
    }

    fn replace(&mut self, start: u32, end: u32, text: &str) {
        self.0.push(Edit {
            at: start,
            until: end,
            order: (2, 0),
            text: text.into(),
        });
    }

    fn insert(&mut self, at: u32, text: String) {
        self.0.push(Edit {
            at,
            until: at,
            order: (1, i64::MIN),
            text,
        });
    }

    fn apply(mut self, source: &str, part: Span) -> String {
        self.0.sort_by_key(|edit| (edit.at, edit.order));
        let mut output = String::with_capacity(part.size() as usize * 2);
        let mut position = part.start as usize;
        for edit in self.0 {
            output.push_str(&source[position..edit.at as usize]);
            output.push_str(&edit.text);
            position = edit.until as usize;
        }
        output.push_str(&source[position..part.end as usize]);
        output
    }
}

pub fn instrument(project: &Project<'_>, captures: &Captures) -> BTreeMap<String, String> {
    (0..project.files.len())
        .filter(|id| !project.files[*id].is_client())
        .map(|id| {
            let file = &project.files[id];
            let path = file.path.to_string_lossy().into_owned();
            (path, instrument_file(project, id, captures))
        })
        .collect()
}

fn instrument_file(project: &Project<'_>, id: FileId, captures: &Captures) -> String {
    let file = &project.files[id];
    let mut source = instrument_part(project, id, captures, file.program.span);
    let schemas = (0..project.sites.len()).filter(|site| {
        project.sites[*site].file == id && project.sites[*site].kind == SiteKind::Schema
    });
    for site in schemas {
        let build = instrument_part(project, id, captures, project.sites[site].span);
        source.push_str(&format!("\n;__cargohold.schema({site}, () => ({build}));"));
    }
    if !project.reads_environment(id, file.program.span) {
        return source;
    }
    let names = project.known_names(id);
    let getters = names
        .iter()
        .map(|name| format!("get {name}() {{ return {name} }}"));
    let getters: Vec<String> = getters.collect();
    format!(
        "{source}\n;__cargohold.file({id}, () => ({{{}}}));\n",
        getters.join(", ")
    )
}

fn instrument_part(project: &Project<'_>, id: FileId, captures: &Captures, part: Span) -> String {
    let file = &project.files[id];
    let mut edits = Edits(Vec::new());
    let mut sites: Vec<SiteId> = file.sites.values().flatten().copied().collect();
    sites.sort_unstable();
    for site in sites {
        let span = project.sites[site].span;
        if !part.contains_inclusive(span) {
            continue;
        }
        match project.sites[site].kind {
            SiteKind::Array => edits.wrap(
                span.start,
                span.end,
                format!("__cargohold.value({site}, "),
                ")".into(),
            ),
            SiteKind::Object => {
                let own = own_methods(project, id, site);
                let after = if own.is_empty() {
                    ")".into()
                } else {
                    format!(", {{{own}}})")
                };
                edits.wrap(
                    span.start,
                    span.end,
                    format!("__cargohold.value({site}, "),
                    after,
                );
            }
            SiteKind::Function => instrument_function(project, id, site, &mut edits),
            SiteKind::Call => instrument_call(project, id, site, captures, &mut edits),
            SiteKind::Choice => instrument_choice(project, site, &mut edits),
            SiteKind::Schema => {}
            SiteKind::Decision => {
                edits.surround(
                    span.start,
                    span.end,
                    format!("__cargohold.decided({site}, "),
                );
            }
        }
    }
    for node in file.semantic.nodes().iter() {
        if let AstKind::Class(class) = node.kind()
            && part.contains_inclusive(class.span)
        {
            instrument_class(project, id, class, &mut edits);
        }
    }
    edits.apply(file.source, part)
}

fn instrument_choice(project: &Project<'_>, site: SiteId, edits: &mut Edits) {
    let span = project.sites[site].span;
    let start = format!("__cargohold.choice({site}, ");
    edits.wrap(span.start, span.end, start, "))".into());
    let (test, yes, no) = match project.kind(site) {
        AstKind::ConditionalExpression(choice) => {
            (&choice.test, &choice.consequent, Some(&choice.alternate))
        }
        AstKind::LogicalExpression(choice) => (&choice.left, &choice.right, None),
        _ => return,
    };
    edits.replace(test.span().end, yes.span().start, ", () => (");
    if let Some(no) = no {
        edits.replace(yes.span().end, no.span().start, "), () => (");
    }
}

fn environment(project: &Project<'_>, id: FileId, site: SiteId) -> String {
    let file = &project.files[id];
    let scoping = file.semantic.scoping();
    let getters: Vec<String> = project
        .free_variables(site)
        .into_iter()
        .filter(|symbol| {
            !matches!(
                file.imports.get(symbol),
                Some(import) if matches!(import.from, Source::Package(_))
            )
        })
        .map(|symbol| {
            let name = scoping.symbol_name(symbol);
            let is_module = matches!(file.imports.get(&symbol), Some(import) if import.name == "*");
            match is_module {
                true => format!("get {name}() {{ return __cargohold.module({name}) }}"),
                false => format!("get {name}() {{ return {name} }}"),
            }
        })
        .collect();
    format!("() => ({{{}}})", getters.join(", "))
}

fn own_methods(project: &Project<'_>, id: FileId, site: SiteId) -> String {
    let AstKind::ObjectExpression(object) = project.kind(site) else {
        return String::new();
    };
    let methods: Vec<String> = object
        .properties
        .iter()
        .filter_map(|property| {
            let (key, function) = match property {
                ObjectPropertyKind::MethodProperty(method) => (&method.key, &method.value),
                ObjectPropertyKind::ObjectProperty(own) => match &own.value {
                    Expression::FunctionExpression(function)
                        if is_method(function, project.files[id].source) =>
                    {
                        (&own.key, function)
                    }
                    _ => return None,
                },
                ObjectPropertyKind::SpreadProperty(_) => return None,
            };
            let name = json::key(key)?;
            let site = project.site_of(id, function.span)?;
            Some(format!(
                "{}: [{site}, {}]",
                serde_json::Value::from(name),
                environment(project, id, site)
            ))
        })
        .collect();
    methods.join(", ")
}

fn instrument_class(project: &Project<'_>, id: FileId, class: &Class<'_>, edits: &mut Edits) {
    if class.declare {
        return;
    }
    let methods = |is_static: bool| {
        let methods: Vec<String> = class
            .body
            .body
            .iter()
            .filter_map(|element| {
                let ClassElement::MethodDefinition(method) = element else {
                    return None;
                };
                if method.r#static != is_static || method.kind != MethodDefinitionKind::Method {
                    return None;
                }
                let name = json::key(&method.key)?;
                let site = project.site_of(id, method.value.span)?;
                Some(format!(
                    "{}: [{site}, {}]",
                    serde_json::Value::from(name),
                    environment(project, id, site)
                ))
            })
            .collect();
        methods.join(", ")
    };
    let own = format!("{{{}}}, {{{}}}", methods(true), methods(false));
    let end = class.span.end;
    match &class.id {
        _ if class.is_expression() => edits.wrap(
            class.span.start,
            end,
            "__cargohold.class(".into(),
            format!(", {own})"),
        ),
        Some(name) => edits.insert(end, format!(";__cargohold.class({}, {own});", name.name)),
        None => {}
    }
}

fn instrument_function(project: &Project<'_>, id: FileId, site: SiteId, edits: &mut Edits) {
    let file = &project.files[id];
    let nodes = file.semantic.nodes();
    let node = project.sites[site].node;
    let span = project.sites[site].span;
    if let AstKind::Function(function) = nodes.kind(node) {
        if function.is_declaration() {
            if let (Some(name), Some(at)) = (&function.id, body_start(project, id, node)) {
                let environment = environment(project, id, site);
                edits.insert(
                    at,
                    format!(
                        "__cargohold.function({site}, {}, {environment});",
                        name.name
                    ),
                );
            }
            return;
        }
        let is_method = matches!(
            nodes.parent_kind(node),
            AstKind::ObjectMethodProperty(_) | AstKind::MethodDefinition(_)
        ) || is_method(function, file.source);
        if is_method || function.params.kind == FormalParameterKind::Signature {
            return;
        }
    }
    let name = match nodes.parent_kind(node) {
        AstKind::VariableDeclarator(declarator) => declarator
            .id
            .get_binding_identifier()
            .map(|name| name.name.to_string()),
        AstKind::ObjectProperty(property) => json::key(&property.key),
        _ => None,
    };
    let after = format!(
        ", {}{})",
        environment(project, id, site),
        name.map(|name| format!(", {}", serde_json::Value::from(name)))
            .unwrap_or_default()
    );
    edits.wrap(
        span.start,
        span.end,
        format!("__cargohold.function({site}, "),
        after,
    );
}

fn body_start(project: &Project<'_>, id: FileId, node: NodeId) -> Option<u32> {
    let nodes = project.files[id].semantic.nodes();
    nodes.ancestors(node).find_map(|ancestor| {
        let statements = match ancestor.kind() {
            AstKind::Program(program) => &program.body,
            AstKind::FunctionBody(body) => &body.statements,
            AstKind::BlockStatement(block) => &block.body,
            _ => return None,
        };
        statements.first().map(|first| first.span().start)
    })
}

fn instrument_call(
    project: &Project<'_>,
    id: FileId,
    site: SiteId,
    captures: &Captures,
    edits: &mut Edits,
) {
    let file = &project.files[id];
    let AstKind::CallExpression(call) = project.kind(site) else {
        return;
    };
    let Expression::Identifier(callee) = &call.callee else {
        return;
    };
    let scoping = file.semantic.scoping();
    let symbol = callee
        .reference_id
        .get()
        .and_then(|reference| scoping.get_reference(reference).symbol_id());
    let import = symbol.and_then(|symbol| file.imports.get(&symbol));
    let is_captured =
        import.is_some() && captures.0.iter().any(|name| name == callee.name.as_str());
    let is_package = matches!(import, Some(import) if matches!(import.from, Source::Package(_)));
    if call.optional || !(is_captured || is_package) {
        return;
    }
    let after_types = call
        .type_arguments
        .as_ref()
        .map_or(callee.span.end, |types| types.span.end);
    let Some(parenthesis) = file.source[after_types as usize..].find('(') else {
        return;
    };
    let parenthesis = after_types + parenthesis as u32;
    let start = if is_captured {
        format!("__cargohold.build({site}")
    } else {
        format!("__cargohold.call({site}, {}", callee.name)
    };
    edits.wrap(call.span.start, call.span.end, start, "])".into());
    edits.replace(callee.span.start, parenthesis + 1, ", [");
    edits.replace(call.span.end - 1, call.span.end, "");
}
