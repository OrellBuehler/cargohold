use std::collections::BTreeSet;

use cargohold_contracts::{
    Access, AccessArgs, BeforeChangeArgs, Collection, CollectionAccess, CollectionAdmin,
    ConditionArgs, Document, Error, Field, FieldAdmin, FieldHookArgs, FieldHookOutput, Function,
    Global, GlobalAccess, GlobalAdmin, Jobs, Labels, Position, ReadHookArgs, Result, SelectOption,
    Task, TaskArgs, TaskOutput, ValidateArgs, Validity, Value, array, checkbox, date, document,
    field, group, json, number, radio, relationship, select, tabs, text, unnamed_tab,
};

use crate::{base_fields::translated, preferences::endpoints};

pub(crate) const JOBS: &str = "payload-jobs";
pub(crate) const LOCKED_DOCUMENTS: &str = "payload-locked-documents";
pub(crate) const PREFERENCES: &str = "payload-preferences";
pub(crate) const QUERY_PRESETS: &str = "payload-query-presets";
pub(crate) const INSTRUCTIONS: &str = "payload-llm-instructions";

pub(crate) fn deny() -> Function<AccessArgs, Access> {
    Function::new(|_: AccessArgs| false)
}

fn denied() -> CollectionAccess {
    CollectionAccess {
        create: Some(deny()),
        delete: Some(deny()),
        read: Some(deny()),
        update: Some(deny()),
        ..CollectionAccess::default()
    }
}

pub(crate) fn internal(slug: &str) -> Collection {
    Collection::new(slug)
        .admin(CollectionAdmin::new().hidden(true))
        .authorship(false)
        .lock_documents(false)
        .versions(false)
}

pub(crate) fn default_users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .labels(Labels::new(
            translated("general:user"),
            translated("general:users"),
        ))
        .versions(false)
}

pub fn kv_collection() -> Collection {
    internal("payload-kv")
        .access(denied())
        .field(text("key").index().required().unique())
        .field(json("data").required())
        .timestamps(false)
}

pub(crate) fn migrations() -> Collection {
    internal("payload-migrations")
        .endpoints(false)
        .field(text("name"))
        .field(number("batch"))
        .graphql(false)
}

pub(crate) fn preferences(users: &[String]) -> Collection {
    let own = || {
        Function::new(|args: AccessArgs| match args.user() {
            None => Access::Deny,
            Some(user) => {
                let id = user.get("id").cloned().unwrap_or_default();
                field("user.value")
                    .equals(id)
                    .and(field("user.relationTo").equals(user.collection()))
                    .into()
            }
        })
    };
    let mut collection = internal(PREFERENCES)
        .endpoints(endpoints())
        .field(
            relationship("user", users.to_vec())
                .index()
                .required()
                .before_validate(|args: FieldHookArgs| {
                    FieldHookOutput::value(args.req.user.as_ref().map_or(
                        Value::Null,
                        |user| json!({ "relationTo": user.collection(), "value": user.get("id") }),
                    ))
                }),
        )
        .field(text("key").index())
        .field(json("value").validate(|_: ValidateArgs| Validity::Valid));
    collection.access.delete = Some(own());
    collection.access.read = Some(own());
    collection.access.update = Some(own());
    collection
}

pub(crate) fn locked_documents(
    users: &[String],
    collections: &[Collection],
    globals: &[Global],
) -> Option<Collection> {
    let lockable: Vec<String> = collections
        .iter()
        .filter(|collection| !collection.lock_documents.is_disabled())
        .map(|collection| collection.slug.clone())
        .collect();
    let is_global_lockable = globals
        .iter()
        .any(|global| !global.lock_documents.is_disabled());
    if users.is_empty() || (lockable.is_empty() && !is_global_lockable) {
        return None;
    }
    let mut collection = internal(LOCKED_DOCUMENTS);
    if !lockable.is_empty() {
        collection = collection.field(relationship("document", lockable).index().max_depth(0));
    }
    Some(
        collection
            .field(text("globalSlug").index())
            .field(relationship("user", users.to_vec()).max_depth(1).required()),
    )
}

pub(crate) fn upload_sessions() -> Collection {
    let required = |name: &str| text(name).required();
    let mut collection = internal("payload-upload-sessions")
        .access(denied())
        .field(
            select(
                "status",
                ["pending", "active", "completed", "failed", "cancelled"],
            )
            .index()
            .required(),
        )
        .field(required("ownerCollection").index())
        .field(required("ownerID").index())
        .field(required("collectionSlug"))
        .field(select("operation", ["create", "update"]).required())
        .field(text("targetID"))
        .field(text("reservedFilename").index())
        .field(required("reservationKey").unique())
        .field(json("file").required())
        .field(json("storage").required())
        .field(json("transfer").required())
        .field(json("error"))
        .field(json("intent"))
        .field(select("cancelReason", ["user", "expired"]))
        .field(text("documentID"))
        .field(date("expiresAt").index().required())
        .field(date("lastActivityAt").required())
        .endpoints(cargohold_files::session_endpoints())
        .graphql(false);
    for name in [
        "finalizingUntil",
        "fileReferencesValidUntil",
        "storageCompletedAt",
        "completedAt",
        "cancelledAt",
    ] {
        collection = collection.field(date(name));
    }
    collection
        .field(date("cleanupCompletedAt").index())
        .field(date("stagingCleanupDueAt").index())
        .field(number("stagingCleanupAttempts"))
}

pub(crate) fn job_stats() -> Global {
    Global::new("payload-jobs-stats")
        .access(GlobalAccess {
            read: Some(deny()),
            update: Some(deny()),
            ..GlobalAccess::default()
        })
        .admin(GlobalAdmin::new().group("System").hidden(true))
        .authorship(false)
        .field(json("stats"))
        .versions(false)
}

pub(crate) fn jobs(jobs: &Jobs) -> Result<Collection> {
    let workflows: BTreeSet<&str> = jobs.workflows.iter().map(|one| one.slug.as_str()).collect();
    if let Some(task) = jobs
        .tasks
        .iter()
        .find(|task| workflows.contains(task.slug.as_str()))
    {
        return Err(Error::internal(format!(
            "Task slug \"{}\" is already used by a workflow. No tasks are allowed to have the same slug as a workflow.",
            task.slug
        )));
    }
    let mut tasks = vec!["inline".to_owned()];
    for task in &jobs.tasks {
        if !tasks.contains(&task.slug) {
            tasks.push(task.slug.clone());
        }
    }
    let options = |slugs: &[String]| -> Vec<SelectOption> {
        slugs.iter().map(|slug| slug.as_str().into()).collect()
    };
    let described = |text: &str| FieldAdmin::new().description(text);
    let sidebar = || FieldAdmin::new().position(Position::Sidebar);
    let day_and_time = || document! { "pickerAppearance": "dayAndTime" };

    let log = array("log")
        .admin(described("Task execution log"))
        .field(date("executedAt").required())
        .field(date("completedAt").required())
        .field(select("taskSlug", options(&tasks)).required())
        .field(text("taskID").required())
        .field(json("input").required())
        .field(json("output"))
        .field(radio("state", ["failed", "succeeded"]).required())
        .field(json("error").required().admin(FieldAdmin::new().condition(
            |args: ConditionArgs| args.sibling_data.get("state") == Some(&"failed".into()),
        )))
        .field(
            group("parent")
                .field(select("taskSlug", options(&tasks)))
                .field(text("taskID")),
        );
    let status =
        unnamed_tab("Status")
            .field(date("completedAt").index())
            .field(number("totalTried").default_value(0).index())
            .field(
                checkbox("hasError")
                    .admin(described(
                        "If hasError is true this job will not be retried",
                    ))
                    .default_value(false)
                    .index(),
            )
            .field(json("error").admin(
                described("If hasError is true, this is the error that caused it").condition(
                    |args: ConditionArgs| args.data.get("hasError") == Some(&true.into()),
                ),
            ))
            .field(log);

    let mut collection = internal(JOBS)
        .access(denied())
        .field(json("input").admin(described("Input data provided to the job")))
        .field(json("taskStatus").virtual_field())
        .field(json("meta"))
        .field(tabs().tab(status));
    collection.admin.group = Some("System".into());
    if !jobs.workflows.is_empty() {
        let mut slugs: Vec<String> = Vec::new();
        for workflow in &jobs.workflows {
            if !slugs.contains(&workflow.slug) {
                slugs.push(workflow.slug.clone());
            }
        }
        collection = collection.field(
            select("workflowSlug", options(&slugs))
                .admin(sidebar())
                .index(),
        );
    }
    Ok(collection
        .field(select("taskSlug", options(&tasks)).admin(sidebar()).index())
        .field(
            text("queue")
                .admin(sidebar())
                .default_value("default")
                .index(),
        )
        .field(
            date("waitUntil")
                .admin(FieldAdmin::new().date(day_and_time()))
                .index(),
        )
        .field(
            date("processingUntil")
                .admin(sidebar().date(day_and_time()))
                .index(),
        )
        .field(text("processingToken").admin(FieldAdmin::new().hidden(true).read_only(true)))
        .field(
            text("concurrencyKey")
                .admin(
                    sidebar()
                        .description("Used for concurrency control. Jobs with the same key are subject to exclusive/supersedes rules.")
                        .read_only(true),
                )
                .index(),
        )
        .after_read(|mut args: ReadHookArgs| {
            if args.doc.get("input").is_none_or(Value::is_null) {
                args.doc.insert("input".into(), Document::new().into());
            }
            args.doc.insert("taskStatus".into(), task_status(&args.doc));
            args.doc
        })
        .before_change(|mut args: BeforeChangeArgs| {
            let is_cancelled = args
                .original_doc
                .as_ref()
                .and_then(|doc| doc.get("error")?.get("cancelled"))
                == Some(&true.into());
            if is_cancelled {
                args.data.insert("processingToken".into(), Value::Null);
                args.data.insert("processingUntil".into(), Value::Null);
                args.data.insert("hasError".into(), true.into());
                args.data.shift_remove("completedAt");
                args.data.shift_remove("waitUntil");
            }
            args.data
        }))
}

fn task_status(job: &Document) -> Value {
    let mut tasks = Document::new();
    let logs = job.get("log").and_then(Value::as_array);
    for entry in logs.into_iter().flatten().filter_map(Value::as_object) {
        let text = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default();
        let is_complete = text("state") == "succeeded";
        let ids = tasks
            .entry(text("taskSlug"))
            .or_insert_with(|| Document::new().into());
        let Value::Object(ids) = ids else {
            continue;
        };
        let status = ids
            .entry(text("taskID"))
            .or_insert_with(|| Document::new().into());
        let Value::Object(status) = status else {
            continue;
        };
        let tried = status.get("totalTried").and_then(Value::as_i64);
        if tried.is_none() || is_complete {
            status.insert("complete".into(), is_complete.into());
            for name in ["input", "output", "taskSlug"] {
                match entry.get(name) {
                    Some(value) => status.insert(name.into(), value.clone()),
                    None => status.shift_remove(name),
                };
            }
        }
        status.insert("totalTried".into(), (tried.unwrap_or(0) + 1).into());
    }
    tasks.into()
}

pub(crate) fn schedule_publish(
    users: &[String],
    collections: Vec<String>,
    globals: Vec<String>,
) -> Task {
    let mut input: Vec<Field> = vec![
        radio("type", ["publish", "unpublish"])
            .default_value("publish")
            .into(),
        text("locale").into(),
    ];
    if !collections.is_empty() {
        input.push(relationship("doc", collections).into());
    }
    input.push(select("global", globals.iter().map(String::as_str)).into());
    input.push(relationship("user", users.to_vec()).into());
    Task::new("schedulePublish")
        .handler(|_: TaskArgs| Err::<TaskOutput, _>(Error::not_implemented("scheduled publishing")))
        .input_schema(input)
}
