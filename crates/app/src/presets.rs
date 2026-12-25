use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, BeforeValidateArgs, Collection, CollectionAdmin, Component, ConditionArgs,
    Document, Error, Field, FieldAdmin, FieldHookArgs, FieldHookOutput, Function, I18n, Label,
    Labels, QueryPresetConstraint, QueryPresets, Relation, SelectArgs, SelectFilterOptionsArgs,
    SelectOption, Settings, ValidateArgs, Validity, Value, Where, checkbox, collapsible, document,
    field, group, json, relationship, row, select, text, ui,
};

use crate::{
    labels::to_words,
    system::{QUERY_PRESETS, internal},
};

const OPERATIONS: [&str; 3] = ["read", "update", "delete"];

fn access(
    operation: &'static str,
    own: Option<Function<AccessArgs, Access>>,
    constraints: &[QueryPresetConstraint],
) -> Option<Function<AccessArgs, Access>> {
    let constraints: Arc<[QueryPresetConstraint]> = constraints.into();
    Some(Function::new(move |args: AccessArgs| {
        let own = own.clone();
        let constraints = constraints.clone();
        async move {
            let admin = args.req.cms.config.admin.user.clone();
            let allowed = match own {
                Some(own) => own.call(args.clone()).await?,
                None => args
                    .user()
                    .is_some_and(|user| admin.as_deref() == Some(user.collection()))
                    .into(),
            };
            if allowed.is_denied() || operation == "create" {
                return Ok::<_, Error>(allowed);
            }
            let users = format!("access.{operation}.users");
            let constraint = || field(format!("access.{operation}.constraint"));
            let mut options = Vec::new();
            if let Some(id) = args.user().and_then(|user| user.get("id")) {
                let is_listed = field(users).is_in(json!([id]));
                let is_personal = constraint().is_in(json!(["onlyMe", "specificUsers"]));
                options.push(is_listed.and(is_personal));
            }
            options.push(constraint().equals("everyone"));
            for own in &*constraints {
                let has_constraint = constraint().equals(own.value.as_str());
                options.push(match own.access.call(args.clone()).await? {
                    Access::Allow => has_constraint,
                    Access::Deny => field("id").equals(Value::Null).and(has_constraint),
                    Access::Where(filter) => filter.and(has_constraint),
                });
            }
            let options = Where::any_of(options);
            Ok(match allowed {
                Access::Where(allowed) => options.and(allowed).into(),
                _ => options.into(),
            })
        }
    }))
}

fn shown(admin: FieldAdmin, cell: Option<&str>, field: Option<&str>) -> FieldAdmin {
    let mut admin = admin;
    admin.components.cell = cell.map(|name| format!("@payloadcms/ui#{name}").into());
    admin.components.field = field.map(|name| format!("@payloadcms/ui#{name}").into());
    admin
}

fn heading(name: &str, key: &str) -> Field {
    let mut field: Field = ui(name).into();
    field.admin.components.field = Some(Component::with_props(
        "@payloadcms/ui#QueryPresetsHeading",
        document! { "i18nKey": key },
    ));
    field
}

pub(crate) fn collection(settings: &Settings, collections: &[Collection]) -> Collection {
    let options = settings.query_presets.clone().unwrap_or_default();
    let labels = options
        .labels
        .clone()
        .unwrap_or_else(|| Labels::new("Preset", "Presets"));
    let related = collections
        .iter()
        .filter(|collection| collection.enable_query_presets)
        .map(|collection| SelectOption::Labeled {
            label: collection
                .labels
                .as_ref()
                .map_or_else(|| collection.slug.as_str().into(), |own| own.plural.clone()),
            value: collection.slug.clone(),
        });
    let mut collection = internal(QUERY_PRESETS)
        .admin(
            CollectionAdmin::new()
                .default_columns([
                    "title", "isShared", "access", "where", "columns", "groupBy",
                ])
                .hidden(true)
                .use_as_title("title"),
        )
        .labels(labels.clone())
        .field(
            text("title")
                .admin(FieldAdmin::new().class_name("query-preset-title"))
                .required(),
        )
        .field(
            row()
                .admin(FieldAdmin::new().class_name("query-preset-controls-row"))
                .field(heading("presetsHeading", "general:presets"))
                .field(text("groupBy").label("Group By").admin(shown(
                    FieldAdmin::new(),
                    Some("QueryPresetsGroupByCell"),
                    Some("QueryPresetsGroupByField"),
                )))
                .field(
                    json("columns")
                        .admin(shown(
                            FieldAdmin::new(),
                            Some("QueryPresetsColumnsCell"),
                            Some("QueryPresetsColumnField"),
                        ))
                        .validate(|_: ValidateArgs| Validity::Valid),
                ),
        )
        .field(
            json("where")
                .label("Filters")
                .admin(shown(
                    FieldAdmin::new(),
                    Some("QueryPresetsWhereCell"),
                    Some("QueryPresetsWhereField"),
                ))
                .before_validate(|args: FieldHookArgs| FieldHookOutput {
                    value: args.value,
                    ..FieldHookOutput::default()
                }),
        )
        .field(heading("accessHeading", "general:access"))
        .field(
            checkbox("isShared")
                .default_value(false)
                .validate(|args: ValidateArgs| {
                    if args.value != Some(true.into()) && is_shared(&args.data) {
                        return Validity::Invalid(
                            "If any constraint is not \"onlyMe\", the preset must be shared".into(),
                        );
                    }
                    Validity::Valid
                }),
        )
        .field(constraints(settings, &labels))
        .field(
            select("relatedCollection", related)
                .admin(FieldAdmin::new().hidden(true))
                .required(),
        )
        .field(checkbox("isTemp").admin(
            FieldAdmin::new()
                .description("This is a temporary field used to determine if updating the preset would remove the user's access to it. When `true`, this record will be deleted after running the preset's `validate` function.")
                .disabled(true)
                .hidden(true),
        ))
        .select(|args: SelectArgs| {
            args.select.map(|mut select| {
                select.0.insert("relatedCollection".into(), true.into());
                select
            })
        })
        .before_validate(|mut args: BeforeValidateArgs| {
            let access = args
                .data
                .entry("access")
                .or_insert_with(|| Document::new().into());
            if let Value::Object(access) = access {
                for operation in OPERATIONS {
                    let own = access
                        .entry(operation)
                        .or_insert_with(|| Document::new().into());
                    if own.get("constraint").and_then(Value::as_str).is_none()
                        && let Value::Object(own) = own
                    {
                        own.insert("constraint".into(), "onlyMe".into());
                    }
                }
            }
            let is_shared = is_shared(&args.data);
            args.data.insert("isShared".into(), is_shared.into());
            args.data
        });
    let QueryPresets {
        access: own,
        constraints,
        ..
    } = settings.query_presets.clone().unwrap_or_default();
    collection.access.create = access("create", own.create, &constraints.create);
    collection.access.delete = access("delete", own.delete, &constraints.delete);
    collection.access.read = access("read", own.read, &constraints.read);
    collection.access.update = access("update", own.update, &constraints.update);
    collection
}

fn is_shared(preset: &Document) -> bool {
    let access = preset.get("access").and_then(Value::as_object);
    access.is_some_and(|access| {
        access
            .values()
            .any(|own| own.get("constraint") != Some(&"onlyMe".into()))
    })
}

fn has_constraint(data: &Document, operation: &str, constraint: &str) -> bool {
    data.get("access")
        .and_then(|access| access.get(operation)?.get("constraint")?.as_str())
        == Some(constraint)
}

fn constraints(settings: &Settings, labels: &Labels) -> Field {
    let options = settings.query_presets.clone().unwrap_or_default();
    let user = settings.admin.user.as_deref().unwrap_or("users");
    let mut access = group("access")
        .without_label()
        .admin(
            shown(
                FieldAdmin::new().class_name("query-preset-access-group"),
                Some("QueryPresetsAccessCell"),
                None,
            )
            .condition(|args: ConditionArgs| args.data.get("isShared") == Some(&true.into())),
        )
        .validate(|_: ValidateArgs| {
            Err::<Validity, _>(Error::not_implemented(
                "checking who can use a query preset",
            ))
        });
    for operation in OPERATIONS {
        let own = match operation {
            "read" => &options.constraints.read,
            "update" => &options.constraints.update,
            _ => &options.constraints.delete,
        };
        let mut choices: Vec<SelectOption> = vec![
            ("everyone", "Everyone").into(),
            ("onlyMe", "Only Me").into(),
            ("specificUsers", "Specific Users").into(),
        ];
        choices.extend(
            own.iter()
                .map(|own| (own.value.as_str(), own.label.as_str()).into()),
        );
        let singular = labels.singular.clone();
        let filter = options.filter_constraints.clone();
        let constraint = select("constraint", choices)
            .default_value("onlyMe")
            .label(Label::new(move |i18n: I18n| {
                let name = singular.resolve(&i18n).unwrap_or_default();
                format!("Specify who can {operation} this {name}")
            }))
            .filter_options(move |args: SelectFilterOptionsArgs| {
                let filter = filter.clone();
                async move {
                    match filter {
                        Some(filter) => {
                            filter
                                .call(cargohold_contracts::FilterConstraintsArgs {
                                    data: args.data,
                                    options: args.options,
                                    req: args.req,
                                })
                                .await
                        }
                        None => Ok(args.options),
                    }
                }
            });
        let users = relationship("users", Relation::from(user))
            .has_many(true)
            .admin(FieldAdmin::new().condition(move |args: ConditionArgs| {
                has_constraint(&args.data, operation, "specificUsers")
            }))
            .before_change(move |args: FieldHookArgs| {
                let data = args.data.unwrap_or_default();
                let user = args
                    .req
                    .user
                    .as_ref()
                    .and_then(|user| user.get("id")?.clone().into());
                let value: Option<Value> = user.and_then(|user: Value| {
                    if has_constraint(&data, operation, "onlyMe") {
                        return Some(vec![user].into());
                    }
                    if !has_constraint(&data, operation, "specificUsers") {
                        return None;
                    }
                    let own = data.get("access")?.get(operation)?.get("users");
                    let mut users = own.and_then(Value::as_array).cloned().unwrap_or_default();
                    users.push(user);
                    Some(users.into())
                });
                FieldHookOutput {
                    value,
                    ..FieldHookOutput::default()
                }
            });
        let mut fields = group(operation)
            .without_label()
            .admin(FieldAdmin::new().hide_gutter(true))
            .field(constraint)
            .field(users);
        for own in own {
            for field in &own.fields {
                let mut field = field.clone();
                if field.affects_data() {
                    let value = own.value.clone();
                    field.admin =
                        std::mem::take(&mut field.admin).condition(move |args: ConditionArgs| {
                            has_constraint(&args.data, operation, &value)
                        });
                }
                fields = fields.field(field);
            }
        }
        access =
            access.field(collapsible(Label::new(move |_: I18n| to_words(operation))).field(fields));
    }
    access.into()
}
