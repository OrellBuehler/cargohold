use cargohold::{
    Access, AccessArgs, Config, FilterConstraintsArgs, Function, QueryPresetAccess,
    QueryPresetConstraint, QueryPresetConstraints, QueryPresets, SelectOption, TypescriptConfig,
    Value, field,
    js::{Js, Listed, Prop, list_of},
    json,
};

use crate::apps::query_presets::{
    collections::{default_columns, pages, posts, users},
    fields::roles,
};

fn filter_constraints(args: FilterConstraintsArgs) -> Vec<SelectOption> {
    if !args.req.user.prop("roles").includes("admin") {
        list_of(args.options.listed().list().map(|items| {
            items
                .iter()
                .filter(|option| {
                    !(if option.type_of() == "string" {
                        option.to_json()
                    } else {
                        option.prop("value").cloned()
                    })
                    .is("onlyAdmins")
                })
                .cloned()
                .collect::<Value>()
        }))
    } else {
        list_of(args.options.listed())
    }
}

pub fn config(config: Config) -> Config {
    config
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(users::users())
        .collection(default_columns::default_columns())
        .query_presets(QueryPresets {
            access: QueryPresetAccess {
                read: Some(Function::new(|args: AccessArgs| {
                    args.req.user.prop("roles").length().is_truthy()
                        && !args.req.user.prop("roles").includes("user")
                })),
                update: Some(Function::new(|args: AccessArgs| {
                    args.req.user.prop("roles").length().is_truthy()
                        && !args.req.user.prop("roles").includes("user")
                })),
                ..QueryPresetAccess::default()
            },
            constraints: QueryPresetConstraints {
                read: vec![
                    QueryPresetConstraint {
                        access: Function::new(|args: AccessArgs| {
                            Access::Where(
                                field("access.read.roles")
                                    .is_in(args.req.user.prop("roles").truthy_or(json!([]))),
                            )
                        }),
                        fields: vec![roles::roles()],
                        label: "Specific Roles".into(),
                        value: "specificRoles".into(),
                    },
                    QueryPresetConstraint {
                        access: Function::new(|_| false),
                        label: "Noone".into(),
                        value: "noone".into(),
                        fields: Vec::new(),
                    },
                    QueryPresetConstraint {
                        access: Function::new(|args: AccessArgs| {
                            args.req.user.prop("roles").includes("admin")
                        }),
                        label: "Only Admins".into(),
                        value: "onlyAdmins".into(),
                        fields: Vec::new(),
                    },
                ],
                update: vec![
                    QueryPresetConstraint {
                        access: Function::new(|args: AccessArgs| {
                            Access::Where(
                                field("access.update.roles")
                                    .is_in(args.req.user.prop("roles").truthy_or(json!([]))),
                            )
                        }),
                        fields: vec![roles::roles()],
                        label: "Specific Roles".into(),
                        value: "specificRoles".into(),
                    },
                    QueryPresetConstraint {
                        access: Function::new(|args: AccessArgs| {
                            args.req.user.prop("roles").includes("admin")
                        }),
                        label: "Only Admins".into(),
                        value: "onlyAdmins".into(),
                        fields: Vec::new(),
                    },
                ],
                ..QueryPresetConstraints::default()
            },
            filter_constraints: Some(Function::new(filter_constraints)),
            ..QueryPresets::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
