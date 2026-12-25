use cargohold::{
    Access, AccessArgs, Config, Error, Global, Localization, Result, TypescriptConfig, array,
    checkbox, group, json, text,
};

fn global() -> Global {
    Global::new("global")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(json("json"))
        .field(text("title"))
        .versions(false)
}

fn array_global() -> Global {
    Global::new("array")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(array("array").field(text("text")).localized())
        .versions(false)
}

fn default_value() -> Global {
    Global::new("default-value")
        .field(text("text").default_value("test"))
        .field(group("group").field(text("text").default_value("test")))
        .versions(false)
}

fn access_control() -> Global {
    Global::new("access-control")
        .read_access(access_control_read_access)
        .field(text("title").required())
        .field(checkbox("enabled"))
        .versions(false)
}

// Not ported yet: globals/config.ts:92
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     enabled: {
//       equals: true,
//     },
//   }
// }
fn access_control_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("globals/config.ts:92"))
}

fn without_graphql() -> Global {
    Global::new("without-graphql")
        .read_access(|_| true)
        .update_access(|_| true)
        .graphql(false)
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .global(global())
        .global(array_global())
        .global(default_value())
        .global(access_control())
        .global(without_graphql())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
