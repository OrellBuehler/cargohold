use super::{names::*, policies::Scope, *};
use crate::resolve::GlobalOperation as Op;
use cargohold_contracts::{date, number, text};

impl Builder<'_> {
    pub fn globals(&mut self) -> Result<()> {
        let config = self.config;
        for global in &config.globals {
            let graphql = match &global.graphql {
                Toggle::Disabled => continue,
                Toggle::Unset => Default::default(),
                Toggle::Enabled(graphql) => graphql.clone(),
            };
            let name = graphql
                .name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| cargohold_app::singular(&joined_words(&global.slug)));
            let has_drafts = global
                .versions
                .get()
                .is_some_and(|versions| versions.drafts.is_enabled());
            let resolver = |operation| Resolver::Global(global.clone(), operation);
            let fields = &global.fields;
            let boolean = scalar(Scalar::Boolean);

            let update_input = self.mutation_input(&name, fields, false, false);
            let validation_input =
                self.mutation_input(&format!("{name}Validation"), fields, true, false);
            let object = self.lazy_object(
                &name,
                Object {
                    fields: fields.clone(),
                    force_nullable: has_drafts,
                    parent_name: name.clone(),
                    ..Object::default()
                },
            );

            if !graphql.disable_queries {
                let mut args = vec![("draft", boolean.clone())];
                args.extend(self.locale_args());
                args.push(("select", boolean.clone()));
                self.query.insert(
                    name.clone(),
                    FieldDef::new(object, resolver(Op::Find)).args(args),
                );
                let policy = self.global_policy(global, Scope::Document);
                self.query.insert(
                    format!("docAccess{name}"),
                    FieldDef::new(policy, resolver(Op::DocAccess)),
                );
            }

            if !graphql.disable_mutations {
                let mut args = Vec::new();
                args.extend(update_input.map(|id| ("data", required(id))));
                args.push(("draft", boolean.clone()));
                args.extend(self.locale_arg());
                self.mutation.insert(
                    format!("update{name}"),
                    FieldDef::new(object, resolver(Op::Update)).args(args),
                );
                let mut args = Vec::new();
                args.extend(validation_input.map(|id| ("data", named(id))));
                args.push(("draft", boolean.clone()));
                args.extend(self.locale_arg());
                self.mutation.insert(
                    format!("validate{name}"),
                    FieldDef::new(self.validation_result, resolver(Op::Validate)).args(args),
                );
            }

            if !global.versions.is_enabled() {
                continue;
            }
            let id = scalar(id_scalar(self.id_type));
            let mut fields: Vec<Field> = cargohold_query::global_version_fields(config, global)
                .into_iter()
                .map(|field| field.field)
                .collect();
            fields.extend(self.version_fields());
            let version_name = format!("{name}Version");
            let version = self.lazy_object(
                &version_name,
                Object {
                    fields: fields.clone(),
                    force_nullable: has_drafts,
                    parent_name: version_name.clone(),
                    ..Object::default()
                },
            );
            if !graphql.disable_queries {
                let mut args = vec![("id", id.clone()), ("draft", boolean.clone())];
                args.extend(self.locale_args());
                args.push(("select", boolean.clone()));
                self.query.insert(
                    format!("version{}", format_name(&name)),
                    FieldDef::new(version, resolver(Op::FindVersionById)).args(args),
                );
                let page = self.paginated_list(format!("versions{}", format_name(&name)), version);
                let filter = self.where_input(&format!("versions{name}"), &fields);
                let mut args = vec![("where", named(filter))];
                args.extend(self.locale_args());
                args.extend([
                    ("limit", scalar(Scalar::Int)),
                    ("page", scalar(Scalar::Int)),
                    ("pagination", boolean.clone()),
                    ("select", boolean.clone()),
                    ("sort", scalar(Scalar::String)),
                ]);
                self.query.insert(
                    format!("versions{name}"),
                    FieldDef::new(page, resolver(Op::FindVersions)).args(args),
                );
            }
            if !graphql.disable_mutations {
                self.mutation.insert(
                    format!("restoreVersion{}", format_name(&name)),
                    FieldDef::new(object, resolver(Op::RestoreVersion))
                        .args([("id", id), ("draft", boolean)]),
                );
            }
        }
        Ok(())
    }

    pub fn version_fields(&self) -> [Field; 3] {
        [
            self.id_field(),
            date("createdAt").into(),
            date("updatedAt").into(),
        ]
    }

    pub fn id_field(&self) -> Field {
        match self.id_type {
            IdType::Number => number("id").into(),
            IdType::Text => text("id").into(),
        }
    }
}
