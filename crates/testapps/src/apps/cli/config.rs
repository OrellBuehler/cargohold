use cargohold::{
    Access, AccessArgs, AdminConfig, AllowedUrl, BeforeValidateArgs, Collection,
    CollectionVersions, ConditionArgs, Config, Document, Error, FieldAdmin, Global,
    GlobalBeforeValidateArgs, Jobs, Result, Schedule, Task, TaskArgs, TaskOutput, TypescriptConfig,
    Upload, checkbox, field, group,
    js::{Js, Prop},
    point, text,
};

fn pages() -> Collection {
    Collection::new("pages")
        .read_access(|_| field("title").equals("Readable through access control"))
        .update_access(pages_update_access)
        .field(text("title").required())
        .field(point("location"))
        .field(checkbox("requireMetadata"))
        .field(
            group("metadata")
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("requireMetadata").is(true)
                }))
                .field(text("description").required())
                .field(text("title").required()),
        )
        .before_validate(pages_before_validate)
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: cli/config.ts:34
//
// ({ id, req }) => {
//   const idType =
//     req.payload.collections.pages?.customIDType ?? req.payload.db.defaultIDType
//
//   return id === undefined || typeof id === (idType === 'number' ? 'number' : 'string')
// }
fn pages_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("cli/config.ts:34"))
}

fn pages_before_validate(args: BeforeValidateArgs) -> Result<Option<Document>> {
    if args.data.prop("title").is_null() {
        return Err(
            Error::internal("Invalid data reached the collection operation.").with_name("Error"),
        );
    }
    Ok(Some(args.data))
}

fn media() -> Collection {
    Collection::new("media")
        .field(text("title").required())
        .upload(
            Upload::new()
                .skip_safe_fetch(vec![AllowedUrl {
                    hostname: "127.0.0.1".into(),
                    protocol: Some("http".into()),
                    ..AllowedUrl::default()
                }])
                .static_dir("generated/media"),
        )
}

fn custom_ids() -> Collection {
    Collection::new("custom-ids")
        .update_access(custom_ids_update_access)
        .field(text("id"))
        .field(text("title").required())
        .lock_documents(false)
}

// Not ported yet: cli/config.ts:108
//
// ({ id, req }) => {
//   const idType =
//     req.payload.collections['custom-ids']?.customIDType ?? req.payload.db.defaultIDType
//
//   return id === undefined || typeof id === (idType === 'number' ? 'number' : 'string')
// }
fn custom_ids_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("cli/config.ts:108"))
}

fn settings() -> Global {
    Global::new("settings")
        .field(text("title").required())
        .before_validate(settings_before_validate)
}

fn settings_before_validate(args: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    if args.data.prop("title").is_null() {
        return Err(
            Error::internal("Invalid data reached the global operation.").with_name("Error"),
        );
    }
    Ok(Some(args.data))
}

// Not ported yet: cli/config.ts:166
//
// async ({ req }) => {
//   await req.payload.create({
//     collection: 'pages',
//     data: { title: 'CLI job ran' },
//     overrideAccess: true,
//   } as never)
//
//   return { output: {} }
// }
fn noop_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("cli/config.ts:166"))
}

// Not ported yet: cli, cli/config.ts:23
// Not ported yet: db, cli/config.ts:129
pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().disable(true))
        .collection(pages())
        .collection(media())
        .collection(custom_ids())
        .global(settings())
        .jobs(
            Jobs::new()
                .delete_job_on_complete(false)
                .tasks([Task::new("noop")
                    .handler(noop_handler)
                    .schedule([Schedule::new("* * * * * *", "default")])]),
        )
        .typescript(TypescriptConfig::new().output_file("generated/payload-types.ts"))
}
