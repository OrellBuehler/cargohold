use cargohold::{
    Access, AccessArgs, AdminConfig, AllowedUrl, BeforeValidateArgs, Collection,
    CollectionVersions, ConditionArgs, Config, Document, Error, FieldAdmin, Global,
    GlobalBeforeValidateArgs, Jobs, Result, Schedule, Task, TaskArgs, TaskOutput, TypescriptConfig,
    Upload, checkbox, field, group, point, text,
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
                .admin(FieldAdmin::new().condition(metadata_condition))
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

// Not ported yet: cli/config.ts:59
//
// (_data, siblingData) => siblingData.requireMetadata === true
fn metadata_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: cli/config.ts:77
//
// ({ data }) => {
//   if (data?.title === null) {
//     throw new Error('Invalid data reached the collection operation.')
//   }
//
//   return data
// }
fn pages_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("cli/config.ts:77"))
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

// Not ported yet: cli/config.ts:150
//
// ({ data }) => {
//   if (data?.title === null) {
//     throw new Error('Invalid data reached the global operation.')
//   }
//
//   return data
// }
fn settings_before_validate(_: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("cli/config.ts:150"))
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
