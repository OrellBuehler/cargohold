use oxc::ast::{AstKind, ast::Expression};
use serde_json::Value;

use super::{
    Definition, Emitter, Entity, Item, Kind, Node, NodeKind, Resolved, Scope, call,
    environment::Given, join, reference, snake,
};
use crate::{
    rust::{json, quote},
    shapes::{
        BEFORE_EXPORT, BEFORE_IMPORT, BLOCK_SHAPE, BUILTIN_OAUTH, COLLECTION_ADMIN,
        COLLECTION_SHAPE, CURRENCY, Change, EXTERNAL_OAUTH, FIELD, FIELD_ACCESS, FIELD_ADMIN,
        MCP_TOOL, PAYMENT_ADAPTER, PLUGIN, PLUGINS, PRIORITY, Prop, STRIPE_ADAPTER, Signature,
        UPLOAD,
    },
};

const MAX_CLOSURE: usize = 80;
const BY_HAND: &str = "needs to be written by hand";
const REMOVED: &str = "was removed, which has no counterpart yet";
const PARTLY_MOVED: &str = "are placed elsewhere in parts, which needs to be written by hand";
const IMPORT_EXPORT: &str = "plugin-import-export";

#[derive(Default)]
struct Patch {
    statements: Vec<String>,
    chain: String,
}

impl Patch {
    fn is_empty(&self) -> bool {
        self.statements.is_empty() && self.chain.is_empty()
    }

    fn body(&self, owner: &str) -> String {
        let mut lines = self.statements.clone();
        lines.push(format!("{owner}{}", self.chain));
        lines.join("\n")
    }

    fn parameter(&self, owner: &str) -> String {
        match self.statements.is_empty() {
            true => owner.into(),
            false => format!("mut {owner}"),
        }
    }

    fn change_field(&self, fields: &str, path: &str, kind: &str) -> String {
        let body = match self.statements.is_empty() {
            true => self.body("field"),
            false => format!("{{\n{}\n}}", self.body("field")),
        };
        format!(
            "change_field(&mut {fields}, {}, |{}: FieldBuilder<{}>| {body});",
            quote(path),
            self.parameter("field"),
            kind_name(kind),
        )
    }
}

fn kind_name(kind: &str) -> String {
    let mut name = kind.to_string();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    format!("{name}Field")
}

fn setter_of(props: &'static [Prop], key: &str) -> Option<&'static Prop> {
    props.iter().find(|prop| prop.key == key)
}

impl<'e> Emitter<'e, '_> {
    pub(super) fn plugin(
        &mut self,
        scope: &Scope,
        item: &'e Value,
        list: &'e Value,
        path: &str,
    ) -> Option<String> {
        let Item::Node(_, node) = self.graph.item(item) else {
            self.leave_value(scope, item, list, path, "is not ported");
            return None;
        };
        let NodeKind::Function { properties, .. } = &node.kind else {
            self.leave_value(scope, item, list, path, "is not ported");
            return None;
        };
        let property = |name: &str| {
            let found = properties.iter().find(|(own, _)| own == name);
            found.map(|(_, value)| value)
        };
        if let Some(changed) = property("changedCollections") {
            let own = property("plugin").unwrap_or(item);
            let function = self.changed_collections(scope, changed, own)?;
            let order = property("order").and_then(Value::as_i64).unwrap_or(0);
            return Some(match order {
                0 => format!("Plugin::new({function})"),
                order => format!("Plugin::new({function}).order({order})"),
            });
        }
        let official = property("slug")
            .and_then(Value::as_str)
            .and_then(|slug| PLUGINS.iter().find(|plugin| plugin.slug == slug));
        if let Some(plugin) = official {
            let options = property("options")
                .and_then(|options| self.shape(scope, &plugin.options, options, path));
            let options = options.map_or_else(
                || format!("{}::new()", plugin.options.name),
                |(options, _)| options,
            );
            return Some(format!("{}({options})", plugin.function));
        }
        if node.site.is_some() && node.call.is_none() {
            let plugin = self.function(scope, "plugin", &PLUGIN, item)?;
            return Some(format!("Plugin::new({plugin})"));
        }
        self.leave_value(scope, item, list, path, "is not ported");
        None
    }

    pub(super) fn change(
        &mut self,
        scope: &Scope,
        change: Change,
        item: &'e Value,
        (parent, prop, path): (&'e Value, &'static Prop, &str),
        out: &mut String,
    ) {
        let argument = match change {
            Change::Blocks => return self.form_fields(scope, item, prop.setter, path, out),
            Change::Priorities => return self.priorities(scope, item, prop.setter, path, out),
            Change::Collection(slug) => self.changed_collection(scope, slug, item, path),
            Change::Field(name) => self.changed_options(scope, name, item, path),
            Change::Fields(name) => self.changed_fields(scope, name, item, parent, path),
            Change::Override(slug) => self.overridden(scope, slug, item, (parent, prop, path)),
            Change::Select => self.changed_select(scope, item, path),
        };
        if let Some(argument) = argument {
            out.push_str(&format!("\n.{}({argument})", prop.setter));
        }
    }

    fn scope_at(&mut self, scope: &Scope, value: &Value) -> Scope {
        let mut inner = scope.clone();
        inner.field = None;
        if let Item::Node(_, node) = self.graph.item(value)
            && let Some(site) = node.site
        {
            let site = self.project.sites[site];
            inner.module = self.module_of(site.file);
            inner.at = site.span.start;
        }
        inner
    }

    fn changing_function(
        &mut self,
        scope: &Scope,
        name: &str,
        notes: Vec<String>,
        (owner, kind): (&str, &str),
        patch: &Patch,
    ) -> Option<String> {
        if patch.is_empty() {
            return None;
        }
        let body = patch.body(owner);
        let signature = format!("({}: {kind}) -> {kind}", patch.parameter(owner));
        let dedupe = (scope.module, format!("{signature} {body}"));
        if let Some(name) = self.bodies.get(&dedupe) {
            return Some(reference(scope.module, name));
        }
        let name = self.modules[scope.module].name(&[name.into()]);
        let is_short = notes.is_empty() && patch.statements.is_empty() && body.len() < MAX_CLOSURE;
        if is_short && !self.is_edited(scope.module, &name) {
            return Some(format!("|{owner}| {body}"));
        }
        self.bodies.insert(dedupe, name.clone());
        self.modules[scope.module].add(Definition {
            name: name.clone(),
            at: scope.at,
            notes,
            original: None,
            signature,
            body,
            is_async: false,
            is_public: false,
        });
        Some(reference(scope.module, &name))
    }

    fn changed_collection(
        &mut self,
        scope: &Scope,
        slug: &str,
        item: &'e Value,
        path: &str,
    ) -> Option<String> {
        let own_slug = self.graph.text(item, "slug");
        let entity = snake(own_slug.unwrap_or(slug));
        let mut scope = self.scope_at(scope, item);
        scope.entity = Some(entity.clone());
        let mut patch = Patch::default();
        self.notes.push(Vec::new());
        if let Some(slug) = own_slug {
            let slug = quote(slug);
            patch
                .statements
                .push(format!("collection.slug = {slug}.into();"));
        }
        if let Some(admin) = self.graph.get(item, "admin") {
            let mut chain = String::new();
            let path = join(path, "admin");
            self.setters(
                &scope,
                COLLECTION_ADMIN.props,
                admin,
                &path,
                &[],
                &mut chain,
            );
            if !chain.is_empty() {
                patch
                    .statements
                    .push(format!("collection.admin = collection.admin{chain};"));
            }
        }
        let skip = ["admin", "fields", "slug"];
        self.setters(
            &scope,
            COLLECTION_SHAPE.props,
            item,
            path,
            &skip,
            &mut patch.chain,
        );
        if let Some(fields) = self.graph.get(item, "fields") {
            self.fields_of(&scope, fields, item, "collection.fields", path, &mut patch);
        }
        let notes = self.notes.pop().unwrap_or_default();
        let name = format!("{entity}_overrides");
        let kind = ("collection", "Collection");
        self.changing_function(&scope, &name, notes, kind, &patch)
    }

    fn overridden(
        &mut self,
        scope: &Scope,
        slug: &str,
        item: &'e Value,
        (parent, prop, path): (&'e Value, &'static Prop, &str),
    ) -> Option<String> {
        let Item::Node(index, node) = self.graph.item(item) else {
            return None;
        };
        let NodeKind::Function { name, .. } = &node.kind else {
            return None;
        };
        if let Some(function) = self.overrides.get(&index) {
            return Some(function.clone());
        }
        self.count(node, node.changes.is_some());
        let Some(change) = &node.changes else {
            self.leave(scope, parent, path, prop.key, BY_HAND);
            return None;
        };
        let set = self.graph.get(change, "set")?;
        let own_slug = self.graph.text(set, "slug");
        let entity = snake(own_slug.unwrap_or(slug));
        let mut scope = self.scope_at(scope, item);
        let name = match name.is_empty() || name == prop.key {
            true => format!("{entity}_overrides"),
            false => snake(name),
        };
        scope.entity = Some(entity);
        let function = self.collection_change(&scope, change, &name)?;
        self.overrides.insert(index, function.clone());
        Some(function)
    }

    fn collection_change(
        &mut self,
        scope: &Scope,
        change: &'e Value,
        name: &str,
    ) -> Option<String> {
        self.notes.push(Vec::new());
        let mut patch = self.patch(scope, change, COLLECTION_SHAPE.props, "collection");
        self.walk(
            scope,
            change,
            "collection.fields",
            "",
            &mut patch.statements,
        );
        self.listed(scope, change, "collection.fields", "field", &mut patch);
        let notes = self.notes.pop().unwrap_or_default();
        let kind = ("collection", "Collection");
        self.changing_function(scope, name, notes, kind, &patch)
    }

    fn changed_collections(
        &mut self,
        scope: &Scope,
        changed: &'e Value,
        plugin: &'e Value,
    ) -> Option<String> {
        let mut scope = self.scope_at(scope, plugin);
        let mut patch = Patch::default();
        for item in self.graph.array(changed).unwrap_or_default() {
            let slug = self.graph.text(item, "slug")?;
            let entity = snake(slug);
            let slug = quote(slug);
            let Some(change) = self.graph.get(item, "change") else {
                patch.statements.push(format!(
                    "config.collections.retain(|own| own.slug != {slug});"
                ));
                continue;
            };
            let name = format!("{entity}_changes");
            scope.entity = Some(entity);
            if let Some(function) = self.collection_change(&scope, change, &name) {
                patch.statements.push(format!(
                    "change_collection(&mut config, {slug}, {function});"
                ));
            }
        }
        scope.entity = None;
        let name = match self.graph.item(plugin) {
            Item::Node(_, node) => match &node.kind {
                NodeKind::Function { name, .. } if !name.is_empty() => snake(name),
                _ => "plugin".into(),
            },
            _ => "plugin".into(),
        };
        self.changing_function(&scope, &name, Vec::new(), ("config", "Config"), &patch)
    }

    fn changed_fields(
        &mut self,
        scope: &Scope,
        name: &str,
        item: &'e Value,
        parent: &'e Value,
        path: &str,
    ) -> Option<String> {
        let mut scope = self.scope_at(scope, item);
        scope.entity = Some(name.into());
        let mut patch = Patch::default();
        self.notes.push(Vec::new());
        self.fields_of(&scope, item, parent, "fields", path, &mut patch);
        let notes = self.notes.pop().unwrap_or_default();
        let name = format!("{name}_fields");
        self.changing_function(&scope, &name, notes, ("fields", "Vec<Field>"), &patch)
    }

    fn fields_of(
        &mut self,
        scope: &Scope,
        function: &'e Value,
        parent: &'e Value,
        fields: &str,
        path: &str,
        patch: &mut Patch,
    ) {
        let Item::Node(_, node) = self.graph.item(function) else {
            return;
        };
        if !matches!(node.kind, NodeKind::Function { .. }) {
            return;
        }
        self.count(node, node.changes.is_some());
        match &node.changes {
            Some(changes) => {
                self.walk(scope, changes, fields, "", &mut patch.statements);
                self.listed(scope, changes, fields, "field", patch);
            }
            None => self.leave(scope, parent, &join(path, "fields"), "fields", BY_HAND),
        }
    }

    fn walk(
        &mut self,
        scope: &Scope,
        change: &'e Value,
        fields: &str,
        prefix: &str,
        statements: &mut Vec<String>,
    ) {
        for field in self.items(change, "changed") {
            let kind = self.graph.text(field, "type").unwrap_or_default();
            let name = self.graph.text(field, "name");
            let path = name.map_or(prefix.to_string(), |name| join(prefix, name));
            let mut inner = scope.clone();
            inner.field = Some(snake(name.unwrap_or(kind)));
            let list = self.graph.text(field, "fields").unwrap_or("fields");
            let mut patch = self.patch(&inner, field, FIELD, "field.base");
            let own = format!("field.kind.{list}");
            self.listed(&inner, field, &own, list.trim_end_matches('s'), &mut patch);
            if !patch.is_empty() {
                match name {
                    Some(_) => statements.push(patch.change_field(fields, &path, kind)),
                    None => {
                        self.leave(&inner, field, kind, "", "changes a field that has no name");
                    }
                }
            }
            self.walk(scope, field, fields, &path, statements);
        }
    }

    fn items(&self, change: &'e Value, name: &str) -> &'e [Value] {
        let list = self.graph.get(change, name);
        list.and_then(|list| self.graph.array(list))
            .unwrap_or_default()
    }

    fn listed(
        &mut self,
        scope: &Scope,
        change: &'e Value,
        fields: &str,
        setter: &str,
        patch: &mut Patch,
    ) {
        let is = |name: &str| self.graph.get(change, name) == Some(&Value::Bool(true));
        let is_inside = is("isInside");
        if is("isMoved") {
            self.leave(scope, change, "the order of the fields", "", BY_HAND);
        }
        let removed: Option<Vec<String>> = self
            .items(change, "removed")
            .iter()
            .filter(|_| !is_inside)
            .map(|name| name.as_str().map(quote))
            .collect();
        if is_inside {
            patch.statements.push(format!(
                "let default_fields = std::mem::take(&mut {fields});"
            ));
        }
        match removed.as_deref() {
            Some([]) => {}
            Some([name]) => patch.statements.push(format!(
                "{fields}.retain(|field| field.name() != Some({name}));"
            )),
            Some(names) => patch.statements.push(format!(
                "{fields}.retain(|field| !matches!(field.name(), Some({})));",
                names.join(" | ")
            )),
            None => self.leave(scope, change, "a field without a name", "", REMOVED),
        }
        for added in self.items(change, "added") {
            let Some(field) = self.graph.get(added, "field") else {
                continue;
            };
            let Some(expr) = self.entity(scope, &Kind::Field, field) else {
                continue;
            };
            let at = self.graph.get(added, "at").and_then(Value::as_u64);
            match at {
                Some(at) => patch
                    .statements
                    .push(format!("{fields}.insert({at}, {});", expr.into_exact())),
                None if fields == "fields" => patch
                    .statements
                    .push(format!("fields.push({});", expr.into_exact())),
                None => patch.chain.push_str(&format!("\n.{setter}({})", expr.text)),
            }
        }
    }

    fn patch(
        &mut self,
        scope: &Scope,
        change: &'e Value,
        props: &'static [Prop],
        owner: &str,
    ) -> Patch {
        let mut patch = Patch::default();
        let Some(set) = self.graph.get(change, "set") else {
            return patch;
        };
        let mut skip = Vec::new();
        for (key, item) in self.graph.object(set).unwrap_or_default() {
            let is_extended = self
                .items(change, "extended")
                .iter()
                .any(|own| own.as_str() == Some(key));
            match key.as_str() {
                "slug" if owner == "collection" => {
                    let slug = quote(item.as_str().unwrap_or_default());
                    patch
                        .statements
                        .push(format!("{owner}.slug = {slug}.into();"));
                }
                "upload" if is_extended => {
                    let mut chain = String::new();
                    self.setters(scope, UPLOAD.props, item, "upload", &[], &mut chain);
                    if !chain.is_empty() {
                        patch.statements.push(format!(
                            "if let Some(upload) = {owner}.upload.get_mut() {{\n*upload = std::mem::take(upload){chain};\n}}"
                        ));
                    }
                }
                "admin" if is_extended => {
                    let mut chain = String::new();
                    let props = match owner {
                        "collection" => COLLECTION_ADMIN.props,
                        _ => FIELD_ADMIN.props,
                    };
                    self.setters(scope, props, item, "admin", &[], &mut chain);
                    if !chain.is_empty() {
                        patch
                            .statements
                            .push(format!("{owner}.admin = {owner}.admin{chain};"));
                    }
                }
                "options" => {
                    let options = self.options(scope, item);
                    patch.chain.push_str(&format!("\n.options({options})"));
                }
                "relationTo" => {
                    let to = json(&self.graph.json(item));
                    patch.chain.push_str(&format!("\n.relation_to({to})"));
                }
                _ => match setter_of(props, key) {
                    Some(prop)
                        if matches!(prop.kind, Kind::Flag) && item == &Value::Bool(false) =>
                    {
                        patch
                            .statements
                            .push(format!("{owner}.{} = false;", prop.setter));
                    }
                    _ => continue,
                },
            }
            skip.push(key.as_str());
        }
        self.setters(scope, props, set, "", &skip, &mut patch.chain);
        for key in self.items(change, "dropped") {
            let key = key.as_str().unwrap_or_default();
            let place = match key.split_once('.') {
                Some((part @ ("access" | "hooks"), name)) => {
                    format!("{owner}.{part}.{}", snake(name))
                }
                _ => format!("{owner}.{}", snake(key)),
            };
            let is_flag = setter_of(props, key).is_some_and(|prop| matches!(prop.kind, Kind::Flag));
            patch.statements.push(match key {
                _ if is_flag => format!("{place} = false;"),
                "admin" => format!("{place} = FieldAdmin::new();"),
                "defaultValue" | "label" | "validate" => format!("{place} = None;"),
                _ if key.starts_with("access.") => format!("{place} = None;"),
                _ if key.starts_with("hooks.") => format!("{place}.clear();"),
                _ => {
                    self.leave(scope, set, key, "", REMOVED);
                    continue;
                }
            });
        }
        patch
    }

    fn changed_options(
        &mut self,
        scope: &Scope,
        name: &str,
        item: &'e Value,
        path: &str,
    ) -> Option<String> {
        let mut inner = scope.clone();
        inner.field = Some(name.into());
        let mut chain = String::new();
        self.setters(&inner, FIELD, item, path, &["access"], &mut chain);
        if let Some(access) = self.graph.get(item, "access") {
            let access = self.graph.object(access).unwrap_or_default();
            for (name, function) in access {
                if let Some(function) = self.function(&inner, name, &FIELD_ACCESS, function) {
                    chain.push_str(&format!("\n.{}_access({function})", snake(name)));
                }
            }
        }
        (!chain.is_empty()).then(|| format!("|field| field{chain}"))
    }

    pub(super) fn place_of(&self, value: &Value) -> Option<(usize, usize)> {
        match self.graph.item(value) {
            Item::Node(_, node) => node.place,
            _ => None,
        }
    }

    pub(super) fn holds_default_fields(&self, field: &'e Value) -> bool {
        ["fields", "tabs"]
            .iter()
            .filter_map(|key| self.graph.array(self.graph.get(field, key)?))
            .flatten()
            .any(|item| self.place_of(item).is_some() || self.holds_default_fields(item))
    }

    pub(super) fn with_default_fields(
        &mut self,
        scope: &Scope,
        setter: &str,
        items: &[&'e Value],
        out: &mut String,
    ) {
        let mut at = 0;
        while let Some(item) = items.get(at) {
            if let Some((_, count)) = self.place_of(item) {
                let run = items.get(at..at + count).unwrap_or_default();
                let mut places = run.iter().enumerate();
                let is_whole = !run.is_empty()
                    && places.all(|(place, item)| self.place_of(item) == Some((place, count)));
                if is_whole {
                    out.push_str(&format!("\n.{setter}s(default_fields)"));
                    at += count;
                    continue;
                }
                self.leave(scope, item, "the default fields", "", PARTLY_MOVED);
            } else if let Some(expr) = self.entity(scope, &Kind::Field, item) {
                out.push_str(&format!("\n.{setter}({})", expr.text));
            }
            at += 1;
        }
    }

    pub(super) fn custom(&mut self, scope: &Scope, item: &'e Value, path: &str, out: &mut String) {
        let own = self.graph.get(item, IMPORT_EXPORT);
        let hooks = own.and_then(|own| self.graph.get(own, "hooks"));
        for (key, setter, signature) in [
            ("beforeExport", "before_export", &BEFORE_EXPORT),
            ("beforeImport", "before_import", &BEFORE_IMPORT),
        ] {
            let hook = hooks.and_then(|hooks| self.graph.get(hooks, key));
            if let Some(hook) = hook.filter(|hook| !hook.is_null())
                && let Some(hook) = self.function(scope, setter, signature, hook)
            {
                out.push_str(&format!("\n.{setter}({hook})"));
            }
        }
        if own.and_then(|own| self.graph.get(own, "disabled")) == Some(&Value::Bool(true)) {
            out.push_str("\n.disable_import_export()");
        }
        if own.is_none() {
            let custom = self.json(scope, item);
            return out.push_str(&format!("\n.custom(document! {custom})"));
        }
        for (key, value) in self.graph.object(item).unwrap_or_default() {
            if key != IMPORT_EXPORT {
                self.leave_value(scope, value, item, &join(path, key), BY_HAND);
            }
        }
    }

    pub(super) fn currency(
        &mut self,
        scope: &Scope,
        currency: &'e Value,
        path: &str,
    ) -> Option<String> {
        let known = [
            ("EUR", "Euro", "€"),
            ("GBP", "British Pound", "£"),
            ("USD", "US Dollar", "$"),
        ];
        let text = |key: &str| self.graph.text(currency, key);
        let is_own = known.iter().find(|(code, label, symbol)| {
            text("code") == Some(code)
                && text("label") == Some(label)
                && text("symbol") == Some(symbol)
                && self.graph.get(currency, "decimals") == Some(&2.into())
        });
        match is_own {
            Some((code, ..)) if self.graph.get(currency, "symbolDisplay").is_none() => {
                Some(format!("Currency::{}()", code.to_lowercase()))
            }
            _ => Some(self.shape(scope, &CURRENCY, currency, path)?.0),
        }
    }

    pub(super) fn entries(
        &mut self,
        scope: &Scope,
        setter: &str,
        kind: &'static Kind,
        (item, parent, path): (&'e Value, &'e Value, &str),
        out: &mut String,
    ) {
        for (key, value) in self.graph.object(item).unwrap_or_default() {
            let path = join(path, key);
            if !self.fits(kind, value) {
                self.leave(scope, parent, &path, key, "has an unknown form");
                continue;
            }
            let mut inner = scope.clone();
            inner.field = Some(snake(key));
            let entry = match kind {
                Kind::Document | Kind::Shape(_) => self.exact(&inner, kind, value, setter, &path),
                _ => self.argument(&inner, kind, value, setter, &path),
            };
            if let Some(entry) = entry {
                out.push_str(&format!("\n.{setter}({}, {entry})", quote(key)));
            }
        }
    }

    pub(super) fn handlers(
        &mut self,
        scope: &Scope,
        setter: &str,
        signature: &'static Signature,
        item: &'e Value,
        out: &mut String,
    ) {
        if self.graph.is_function(item) {
            if let Some(handler) = self.function(scope, setter, signature, item) {
                out.push_str(&format!("\n.{setter}s({handler})"));
            }
            return;
        }
        for (event, handler) in self.graph.object(item).unwrap_or_default() {
            let name = snake(event);
            if let Some(handler) = self.function(scope, &name, signature, handler) {
                out.push_str(&format!("\n.{setter}({}, {handler})", quote(event)));
            }
        }
    }

    pub(super) fn tools(
        &mut self,
        scope: &Scope,
        setter: &str,
        (item, parent, path): (&'e Value, &'e Value, &str),
        out: &mut String,
    ) {
        for (name, tool) in self.graph.object(item).unwrap_or_default() {
            match tool {
                Value::Bool(true) => {
                    out.push_str(&format!("\n.{setter}({}, McpTool::new())", quote(name)));
                }
                Value::Bool(false) => {
                    out.push_str(&format!("\n.without_{setter}({})", quote(name)));
                }
                Value::Null => {}
                _ if !self.fits(&MCP_TOOL, tool) => {
                    let path = join(path, name);
                    self.leave(scope, parent, &path, name, "has an unknown form");
                }
                _ => {
                    let path = join(path, name);
                    let mut inner = scope.clone();
                    inner.field = Some(snake(name));
                    if let Some(tool) = self.argument(&inner, &MCP_TOOL, tool, setter, &path) {
                        out.push_str(&format!("\n.{setter}({}, {tool})", quote(name)));
                    }
                }
            }
        }
    }

    pub(super) fn oauth(&mut self, scope: &Scope, item: &'e Value, path: &str, out: &mut String) {
        let shape = match self.graph.text(item, "type") {
            Some("external") => &EXTERNAL_OAUTH,
            _ => &BUILTIN_OAUTH,
        };
        let oauth = match item {
            Value::Bool(is_on) => Some(is_on.to_string()),
            _ => self.shape(scope, shape, item, path).map(|(text, _)| text),
        };
        if let Some(oauth) = oauth {
            out.push_str(&format!("\n.oauth({oauth})"));
        }
    }

    pub(super) fn payment_methods(
        &mut self,
        scope: &Scope,
        list: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let mut methods = Vec::new();
        for item in self.graph.array(list).unwrap_or_default() {
            let (function, options) = self.adapter(item);
            let method = match function.as_str() {
                "stripeAdapter" => self
                    .shape(scope, &STRIPE_ADAPTER, options, path)
                    .map(|(options, _)| format!("stripe_adapter({options})")),
                _ => self
                    .shape(scope, &PAYMENT_ADAPTER, item, path)
                    .map(|(adapter, _)| adapter),
            };
            match method {
                Some(method) => methods.push(method),
                None => self.leave_value(scope, item, list, path, "has no counterpart yet"),
            }
        }
        if !methods.is_empty() {
            out.push_str(&format!("\n.payment_methods([{}])", methods.join(", ")));
        }
    }

    fn changed_select(&mut self, scope: &Scope, item: &'e Value, path: &str) -> Option<String> {
        let mut chain = String::new();
        if let Some(options) = self.graph.get(item, "options") {
            let options = self.options(scope, options);
            chain.push_str(&format!("\n.options({options})"));
        }
        let mut inner = scope.clone();
        inner.field = Some("type".into());
        self.setters(&inner, FIELD, item, path, &["options", "type"], &mut chain);
        (!chain.is_empty()).then(|| format!("|field| field{chain}"))
    }

    fn priorities(
        &mut self,
        scope: &Scope,
        item: &'e Value,
        setter: &str,
        path: &str,
        out: &mut String,
    ) {
        for (slug, priority) in self.graph.object(item).unwrap_or_default() {
            let code = match self.graph.is_function(priority) {
                true => {
                    let name = format!("{}_priority", snake(slug));
                    let function = self.function(scope, &name, &PRIORITY, priority);
                    function.map(|function| format!("Priority::function({function})"))
                }
                false => priority.is_number().then(|| priority.to_string()),
            };
            match code {
                Some(code) => out.push_str(&format!("\n.{setter}({}, {code})", quote(slug))),
                None => self.leave(scope, item, &join(path, slug), slug, "has an unknown form"),
            }
        }
    }

    fn form_fields(
        &mut self,
        scope: &Scope,
        item: &'e Value,
        setter: &str,
        path: &str,
        out: &mut String,
    ) {
        for (name, field) in self.graph.object(item).unwrap_or_default() {
            let path = join(path, name);
            let code = match self.environment(&Kind::Bool, item, name, field) {
                Given::Code(code) => Some(code),
                Given::Unused if field.is_boolean() => Some(field.to_string()),
                Given::Unused => self.form_field(scope, name, field, &path),
                _ => {
                    self.leave_unclear(scope, item, &path, name);
                    None
                }
            };
            if let Some(code) = code {
                out.push_str(&format!("\n.{setter}({}, {code})", quote(name)));
            }
        }
    }

    fn form_field(
        &mut self,
        scope: &Scope,
        name: &str,
        field: &'e Value,
        path: &str,
    ) -> Option<String> {
        if name == "payment" {
            return Some(match self.graph.get(field, "paymentProcessor") {
                Some(processor) => self.payment_block(scope, processor, path),
                None => "true".into(),
            });
        }
        let Item::Node(
            _,
            Node {
                changes: Some(changes),
                ..
            },
        ) = self.graph.item(field)
        else {
            return self
                .entity(scope, &Kind::Block, field)
                .map(|block| block.text);
        };
        let mut scope = self.scope_at(scope, field);
        scope.entity = Some(snake(name));
        self.notes.push(Vec::new());
        let mut patch = self.patch(&scope, changes, BLOCK_SHAPE.props, "block");
        self.walk(&scope, changes, "block.fields", "", &mut patch.statements);
        self.listed(&scope, changes, "block.fields", "field", &mut patch);
        let notes = self.notes.pop().unwrap_or_default();
        let start = format!("{}_block()", snake(name));
        if patch.is_empty() {
            return Some("true".into());
        }
        if patch.statements.is_empty() && notes.is_empty() {
            return Some(patch.body(&start));
        }
        patch
            .statements
            .insert(0, format!("let mut block = {start};"));
        let function = self.modules[scope.module].name(&[format!("{}_form_field", snake(name))]);
        self.modules[scope.module].add(Definition {
            name: function.clone(),
            at: scope.at,
            notes,
            original: None,
            signature: format!("() -> {}", Entity::Block.output()),
            body: patch.body("block"),
            is_async: false,
            is_public: false,
        });
        Some(call(scope.module, &function))
    }

    fn payment_block(&mut self, scope: &Scope, processor: &'e Value, path: &str) -> String {
        let options = self.graph.get(processor, "options");
        let options = options.map_or_else(|| "[]".into(), |options| self.options(scope, options));
        let mut select = format!("select(\"paymentProcessor\", {options})");
        let skip = ["name", "options", "type"];
        self.setters(scope, FIELD, processor, path, &skip, &mut select);
        format!("payment_block(Some({select}))")
    }

    pub(super) fn package_field(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        let Item::Node(_, Node { call, .. }) = self.graph.item(value) else {
            return None;
        };
        let call = call.as_ref()?;
        let AstKind::CallExpression(own) = self.project.kind(call.site) else {
            return None;
        };
        let Expression::Identifier(callee) = &own.callee else {
            return None;
        };
        let file = self.project.sites[call.site].file;
        let scoping = self.project.files[file].semantic.scoping();
        let symbol = scoping.get_reference(callee.reference_id()).symbol_id()?;
        let Resolved::Package(package, name) = self.project.resolve(file, symbol) else {
            return None;
        };
        let options = call.args.first();
        let get = |key: &str| options.and_then(|options| self.graph.get(options, key));
        if package == "@payloadcms/richtext-lexical" && name == "lexicalHTMLField" {
            let (field, rich_text) = (get("htmlFieldName"), get("lexicalFieldName"));
            let mut code = format!(
                "html_field({}, {})",
                quote(field?.as_str()?),
                quote(rich_text?.as_str()?)
            );
            for (key, setter) in [("hidden", "hidden"), ("storeInDB", "store_in_db")] {
                if let Some(Value::Bool(value)) = get(key) {
                    code.push_str(&format!("\n.{setter}({value})"));
                }
            }
            if get("converters").is_some_and(|own| !own.is_null()) {
                self.leave(scope, options?, "converters", "converters", BY_HAND);
            }
            return Some(code);
        }
        if !package.starts_with("@payloadcms/plugin-seo") {
            return None;
        }
        let has_function = get("hasGenerateFn") == Some(&Value::Bool(true));
        let mut code = match name.as_str() {
            "MetaDescriptionField" => format!("meta_description_field({has_function})"),
            "MetaImageField" => {
                let to = get("relationTo").and_then(Value::as_str)?;
                format!("meta_image_field({}, {has_function})", quote(to))
            }
            "MetaTitleField" => format!("meta_title_field({has_function})"),
            "OverviewField" | "PreviewField" => {
                let mut props = options.map(|options| self.graph.json(options));
                if let Some(Value::Object(props)) = &mut props {
                    props.remove("overrides");
                }
                let props = json(&props.unwrap_or_else(|| serde_json::json!({})));
                format!("{}(document! {props})", snake(&name))
            }
            _ => return None,
        };
        if let Some(overrides) = get("overrides") {
            let mut scope = scope.clone();
            scope.field = Some(snake(self.graph.text(value, "name").unwrap_or("field")));
            self.setters(&scope, FIELD, overrides, "", &["type"], &mut code);
        }
        Some(code)
    }
}
