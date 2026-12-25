use super::{names::*, *};
use crate::resolve::Resolver;
use cargohold_contracts::{FieldKind, SanitizedGlobal};

const FIELD_OPERATIONS: [(&str, &str); 5] = [
    ("create", "Create"),
    ("read", "Read"),
    ("update", "Update"),
    ("delete", "Delete"),
    ("validate", "Validate"),
];

fn permissions<const N: usize>(fields: [(&str, TypeRef); N]) -> Fields {
    fields
        .into_iter()
        .map(|(name, type_ref)| {
            let resolver = Resolver::Permission(name.into());
            (name.into(), FieldDef::new(type_ref, resolver))
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Access,
    Document,
}

impl Builder<'_> {
    pub fn access(&mut self) {
        let config = self.config;
        let mut fields = permissions([("canAccessAdmin", required(Scalar::Boolean))]);
        for collection in &config.collections {
            if collection.graphql.is_disabled() {
                continue;
            }
            let id = self.collection_policy(collection, Scope::Access);
            let name = format_name(&collection.slug);
            fields.insert(name.clone(), FieldDef::new(id, Resolver::Permission(name)));
        }
        for global in &config.globals {
            if global.graphql.is_disabled() {
                continue;
            }
            let id = self.global_policy(global, Scope::Access);
            let name = format_name(&global.slug);
            fields.insert(name.clone(), FieldDef::new(id, Resolver::Permission(name)));
        }
        let access = self.object("Access", fields);
        self.query
            .insert("Access".into(), FieldDef::new(access, Resolver::Access));
    }

    pub fn collection_policy(&mut self, collection: &SanitizedCollection, scope: Scope) -> TypeId {
        let mut operations = vec!["create", "read", "update", "delete", "validate"];
        if collection
            .auth
            .get()
            .is_some_and(|auth| auth.max_login_attempts != 0)
        {
            operations.push("unlock");
        }
        if collection.versions.is_enabled() {
            operations.push("readVersions");
        }
        let slug = &collection.slug;
        self.policy(slug, slug, &collection.fields, &operations, scope)
    }

    pub fn global_policy(&mut self, global: &SanitizedGlobal, scope: Scope) -> TypeId {
        let mut operations = vec!["read", "update", "validate"];
        if global.versions.is_enabled() {
            operations.push("readVersions");
        }
        let own_name = global
            .graphql
            .get()
            .and_then(|graphql| graphql.name.as_deref())
            .filter(|name| !name.is_empty());
        self.policy(
            &global.slug,
            own_name.unwrap_or(&global.slug),
            &global.fields,
            &operations,
            scope,
        )
    }

    fn policy(
        &mut self,
        slug: &str,
        name: &str,
        fields: &[Field],
        operations: &[&str],
        scope: Scope,
    ) -> TypeId {
        let (scope_name, operation_scope, suffix) = match scope {
            Scope::Access => ("", "Access", "Access"),
            Scope::Document => ("docAccess", "docAccess", "DocAccess"),
        };
        let fields_name = joined_words(&format!("{name}-{scope_name}-Fields"));
        let mut policies = Fields::new();
        let field_policies = self.field_policies(&fields_name, fields);
        if !field_policies.is_empty() {
            let id = self.object(fields_name, field_policies);
            policies.extend(permissions([("fields", named(id))]));
        }
        for operation in operations {
            let id = self.object(
                joined_words(&format!("{name}-{operation}-{operation_scope}")),
                permissions([
                    ("permission", required(Scalar::Boolean)),
                    ("where", scalar(Scalar::JsonObject)),
                ]),
            );
            policies.extend(permissions([(operation, named(id))]));
        }
        self.object(format_name(&format!("{slug}{suffix}")), policies)
    }

    fn field_policies(&mut self, label: &str, fields: &[Field]) -> Fields {
        let mut policies = Fields::new();
        for field in fields {
            if field.hidden || matches!(field.kind, FieldKind::Ui(_)) {
                continue;
            }
            let is_tabs = matches!(field.kind, FieldKind::Tabs(_));
            let Some(name) = field.name() else {
                let nested = if is_tabs {
                    self.tab_policies(label, field.fields())
                } else {
                    self.field_policies(label, field.fields())
                };
                policies.extend(nested);
                continue;
            };
            let name = format_name(name);
            let label = format!("{label}_{name}");
            let mut operations = Fields::new();
            for (operation, suffix) in FIELD_OPERATIONS {
                let id = self.object(
                    format!("{label}_{suffix}"),
                    permissions([("permission", required(Scalar::Boolean))]),
                );
                operations.extend(permissions([(operation, named(id))]));
            }
            let nested = if is_tabs { &[] } else { field.fields() };
            let nested = self.field_policies(&label, nested);
            if !nested.is_empty() {
                let id = self.object(format!("{label}_Fields"), nested);
                operations.extend(permissions([("fields", named(id))]));
            }
            let id = self.object(label, operations);
            policies.extend(permissions([(name.as_str(), named(id))]));
        }
        policies
    }

    fn tab_policies(&mut self, label: &str, tabs: &[Field]) -> Fields {
        let mut policies = Fields::new();
        for tab in tabs {
            let Some(name) = tab.name() else {
                policies.extend(self.field_policies(label, tab.fields()));
                continue;
            };
            let name = format_name(name);
            let label = format!("{label}_{name}");
            let nested = self.field_policies(&label, tab.fields());
            if !nested.is_empty() {
                let id = self.object(label, nested);
                policies.extend(permissions([(name.as_str(), named(id))]));
            }
        }
        policies
    }
}
