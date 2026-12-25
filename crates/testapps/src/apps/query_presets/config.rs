use cargohold::{
    Access, AccessArgs, Config, Error, FilterConstraintsArgs, Function, QueryPresetAccess,
    QueryPresetConstraint, QueryPresetConstraints, QueryPresets, Result, SelectOption,
    TypescriptConfig, field,
    js::{Js, Prop},
    json,
};

use crate::apps::query_presets::{
    collections::{default_columns, pages, posts, users},
    fields::roles,
};

// Not ported yet: query-presets/config.ts:75
//
// async ({ options, req }) => {
//   await Promise.resolve()
//
//   return !req.user?.roles?.includes('admin')
//     ? options.filter(
//         (option) => (typeof option === 'string' ? option : option.value) !== 'onlyAdmins',
//       )
//     : options
// }
fn filter_constraints(_: FilterConstraintsArgs) -> Result<Vec<SelectOption>> {
    Err(Error::not_implemented("query-presets/config.ts:75"))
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
