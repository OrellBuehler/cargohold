use cargohold::{
    Access, AccessArgs, Config, Error, FilterConstraintsArgs, Function, QueryPresetAccess,
    QueryPresetConstraint, QueryPresetConstraints, QueryPresets, Result, SelectOption,
    TypescriptConfig,
};

use crate::apps::query_presets::{
    collections::{default_columns, pages, posts, users},
    fields::roles,
};

// Not ported yet: query-presets/config.ts:30
//
// ({ req: { user } }) => Boolean(user?.roles?.length && !user?.roles?.includes('user'))
fn read(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("query-presets/config.ts:30"))
}

// Not ported yet: query-presets/config.ts:31
//
// ({ req: { user } }) =>
// Boolean(user?.roles?.length && !user?.roles?.includes('user'))
fn update(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("query-presets/config.ts:31"))
}

// Not ported yet: query-presets/config.ts:37
//
// ({ req: { user } }) => ({
//   'access.read.roles': {
//     in: user?.roles || [],
//   },
// })
fn access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("query-presets/config.ts:37"))
}

// Not ported yet: query-presets/config.ts:52
//
// ({ req: { user } }) => Boolean(user?.roles?.includes('admin'))
fn access_2(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("query-presets/config.ts:52"))
}

// Not ported yet: query-presets/config.ts:59
//
// ({ req: { user } }) => ({
//   'access.update.roles': {
//     in: user?.roles || [],
//   },
// })
fn access_3(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("query-presets/config.ts:59"))
}

// Not ported yet: query-presets/config.ts:69
//
// ({ req: { user } }) => Boolean(user?.roles?.includes('admin'))
fn access_4(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("query-presets/config.ts:69"))
}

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
                read: Some(Function::new(read)),
                update: Some(Function::new(update)),
                ..QueryPresetAccess::default()
            },
            constraints: QueryPresetConstraints {
                read: vec![
                    QueryPresetConstraint {
                        access: Function::new(access),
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
                        access: Function::new(access_2),
                        label: "Only Admins".into(),
                        value: "onlyAdmins".into(),
                        fields: Vec::new(),
                    },
                ],
                update: vec![
                    QueryPresetConstraint {
                        access: Function::new(access_3),
                        fields: vec![roles::roles()],
                        label: "Specific Roles".into(),
                        value: "specificRoles".into(),
                    },
                    QueryPresetConstraint {
                        access: Function::new(access_4),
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
