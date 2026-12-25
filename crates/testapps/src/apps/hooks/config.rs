use cargohold::{
    AfterErrorArgs, AfterErrorResult, Cms, Config, Endpoint, Error, Req, Response, Result,
    TypescriptConfig,
};

use crate::apps::hooks::{
    collections::{
        after_operation, after_read, before_change, before_delete, before_operation,
        before_validate, chaining_hooks, context_hooks, data, hook, nested_after_change_hook,
        nested_after_read_hooks, override_access, relations, transform, users, value,
    },
    globals::data as globals_data,
};

// Not ported yet: hooks/config.ts:62
//
// () => {
//   throw new APIError("I'm a teapot", 418)
// }
fn get_throw_to_after_error_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("hooks/config.ts:62"))
}

// Not ported yet: hooks/config.ts:71
//
// () => console.log('Running afterError hook')
fn after_error(_: AfterErrorArgs) -> Result<Option<AfterErrorResult>> {
    Err(Error::not_implemented("hooks/config.ts:71"))
}

// Not ported yet: hooks/config.ts:73
//
// ({ payload }) => {
//   afterInitPayloads.push(payload)
// }
fn after_init(_: Cms) -> Result<()> {
    Ok(())
}

pub fn config(config: Config) -> Config {
    config
        .collection(before_operation::before_operation_collection())
        .collection(before_change::before_change_hooks())
        .collection(before_validate::before_validate_collection())
        .collection(after_operation::after_operation_collection())
        .collection(context_hooks::context_hooks())
        .collection(transform::transform_hooks())
        .collection(hook::hooks())
        .collection(nested_after_read_hooks::nested_after_read_hooks())
        .collection(nested_after_change_hook::nested_after_change_hooks())
        .collection(chaining_hooks::chaining_hooks())
        .collection(relations::relations())
        .collection(users::users())
        .collection(data::data_hooks())
        .collection(before_delete::before_delete_collection())
        .collection(before_delete::before_delete2_collection())
        .collection(value::value_collection())
        .collection(after_read::after_read_collection())
        .collection(override_access::override_access_collection())
        .endpoint(Endpoint::get(
            "/throw-to-after-error",
            get_throw_to_after_error_handler,
        ))
        .global(globals_data::data_hooks_global())
        .after_error(after_error)
        .after_init(after_init)
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
