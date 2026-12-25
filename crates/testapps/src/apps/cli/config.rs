use std::env;

use cargohold::{
    AccessArgs, AdminConfig, AllowedUrl, BeforeValidateArgs, Collection, CollectionVersions,
    Command, CommandArgs, ConditionArgs, Config, Create, Document, DocumentExt, Error, FieldAdmin,
    Global, GlobalBeforeValidateArgs, Id, IdType, Jobs, LocalApi, Result, Schedule, Task, TaskArgs,
    TaskOutput, TypescriptConfig, Upload, checkbox, document, field, group,
    js::{Js, Prop},
    json, point, text,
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

fn has_own_id_type(args: &AccessArgs, collection: &str) -> bool {
    let cms = &args.req.cms;
    let config = cms.config.collection(collection);
    let id_type = config
        .and_then(|config| config.custom_id_type)
        .unwrap_or_else(|| cms.db.default_id_type());
    match &args.id {
        None => true,
        Some(Id::Number(_)) => id_type == IdType::Number,
        Some(Id::Text(_)) => id_type != IdType::Number,
    }
}

fn pages_update_access(args: AccessArgs) -> bool {
    has_own_id_type(&args, "pages")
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

fn custom_ids_update_access(args: AccessArgs) -> bool {
    has_own_id_type(&args, "custom-ids")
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

async fn noop_handler(args: TaskArgs) -> Result<TaskOutput> {
    args.req
        .cms
        .create(Create::new("pages", document! { "title": "CLI job ran" }).override_access(true))
        .await?;
    Ok(Document::new())
}

fn fail_command() -> Command {
    Command::new("Log a diagnostic and fail.").handler(|args: CommandArgs| async move {
        args.print("Preparing to fail.");
        let code = json!({ "code": "EXPECTED_FAILURE" });
        let error = Error::internal("Expected CLI failure.").with_data(code);
        Err::<(), _>(error.with_name("Error"))
    })
}

fn hello_command() -> Command {
    Command::new("Return a greeting.")
        .required("name", json!({ "type": "string" }))
        .handler(|args: CommandArgs| async move {
            let message = format!("Hello, {}!", args.args.text("name").unwrap_or_default());
            if !args.is_json {
                args.print(&message);
            }
            json!({ "message": message })
        })
}

// Not ported yet: db, cli/config.ts:129
pub fn config(config: Config) -> Config {
    if env::var("PAYLOAD_TEST_CLI_CONFIG_LOG").as_deref() == Ok("true") {
        eprintln!("Loading CLI config.");
    }
    config
        .command("fail", fail_command())
        .command("hello", hello_command())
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
