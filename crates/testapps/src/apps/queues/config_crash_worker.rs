use std::env;

use cargohold::{
    AdminConfig, AutoLogin, AutoRun, AutoRunCron, Collection, CollectionAdmin, Concurrency,
    ConcurrencyArgs, Config, Document, Field, IdColumn, Jobs, ProcessingOrder, Result, Step,
    SyncFunction, Task, TaskArgs, TypescriptConfig, Value, Workflow, WorkflowArgs, checkbox,
    document,
    js::{Assign, Js, Prop, When},
    number, relationship, rich_text,
    richtext::lexical,
    sqlite, steps, text,
};

use crate::apps::queues::{
    get_config,
    runners::{external_task, external_workflow, update_post},
    tasks::{
        create_simple_retries_undefined_task, create_simple_retries0_task, create_simple_task,
        create_simple_with_duplicate_message_task, self_cancel_task, throw_error_task,
    },
    workflows::{
        exclusive_concurrency, fails_immediately, fast_parallel_task_workflow, inline_task_test,
        inline_task_test_delayed, long_running, no_concurrency, no_retries_set,
        parallel_task_workflow, queue_specific_concurrency, retries_backoff_test,
        retries_rollback_test, retries_test, retries_workflow_level_test, retries0, self_cancel,
        sub_task, sub_task_fails, supersedes_concurrency, throws_in_handler_no_retries,
        throws_in_handler_retries1, update_post as workflows_update_post,
        workflow_and_tasks_retries_undefined, workflow_retries2_tasks_retries_undefined,
        workflow_retries2_tasks_retries0,
    },
};

fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(rich_text("content"))
        .field(text("jobStep1Ran"))
        .field(text("jobStep2Ran"))
        .after_change(get_config::posts_after_change)
        .versions(false)
}

fn simple() -> Collection {
    Collection::new("simple")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .versions(false)
}

pub async fn update_post_json_workflow_handler(args: WorkflowArgs) -> Result<()> {
    let first = Step::task("UpdatePost", "1").input(|job| {
        let input = &job["input"];
        document! { "post": input["post"].clone(), "message": input["message"].clone() }
    });
    let second = Step::task("UpdatePostStep2", "2")
        .input(|job| {
            let first = &job["taskStatus"]["UpdatePost"]["1"];
            document! {
                "post": first["input"]["post"].clone(),
                "messageTwice": first["output"]["messageTwice"].clone(),
            }
        })
        .condition(|job| {
            let first = job.prop("taskStatus").prop("UpdatePost").prop("1");
            first.prop("complete").is_truthy()
        })
        .completes_job(true);
    steps([first, second]).call(args).await
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(AutoLogin {
            email: Some("dev@payloadcms.com".into()),
            password: Some("test".into()),
            prefill_only: true,
            ..AutoLogin::default()
        }))
        .collection(posts())
        .collection(simple())
        .editor(lexical())
        .jobs(
            Jobs::new()
                .auto_run(AutoRun::Crons(vec![
                    AutoRunCron::new()
                        .silent(true)
                        .cron("* * * * * *")
                        .limit(100)
                        .queue("autorunSecond"),
                ]))
                .jobs_collection_overrides(get_config::jobs_collection_overrides)
                .processing_order(ProcessingOrder::Queues {
                    default: None,
                    queues: [("lifo".into(), "-createdAt".into())].into(),
                })
                .should_auto_run(|_| true)
                .tasks([
                    Task::new("UpdatePost")
                        .retries(2)
                        .interface_name("MyUpdatePostType")
                        .input_schema([
                            Field::from(relationship("post", "posts").max_depth(0).required()),
                            Field::from(text("message").required()),
                        ])
                        .output_schema([text("messageTwice").required()])
                        .handler(update_post::update_post_step1),
                    Task::new("UpdatePostStep2")
                        .retries(2)
                        .input_schema([
                            Field::from(relationship("post", "posts").max_depth(0).required()),
                            Field::from(text("messageTwice").required()),
                        ])
                        .handler(update_post::update_post_step2),
                    Task::new("CreateSimple")
                        .retries(3)
                        .input_schema([
                            Field::from(text("message").required()),
                            Field::from(checkbox("shouldFail")),
                        ])
                        .output_schema([text("simpleID").required()])
                        .handler(create_simple_task::create_simple_handler),
                    Task::new("CreateSimpleRetriesUndefined")
                        .input_schema([
                            Field::from(text("message").required()),
                            Field::from(checkbox("shouldFail")),
                        ])
                        .output_schema([text("simpleID").required()])
                        .handler(create_simple_retries_undefined_task::create_simple_retries_undefined_handler),
                    Task::new("CreateSimpleRetries0")
                        .retries(0)
                        .input_schema([
                            Field::from(text("message").required()),
                            Field::from(checkbox("shouldFail")),
                        ])
                        .output_schema([text("simpleID").required()])
                        .handler(create_simple_retries0_task::create_simple_retries0_handler),
                    Task::new("CreateSimpleWithDuplicateMessage")
                        .retries(2)
                        .input_schema([
                            Field::from(text("message").required()),
                            Field::from(checkbox("shouldFail")),
                        ])
                        .output_schema([text("simpleID").required()])
                        .handler(create_simple_with_duplicate_message_task::create_simple_with_duplicate_message_handler),
                    Task::new("ExternalTask")
                        .retries(2)
                        .input_schema([text("message").required()])
                        .output_schema([text("simpleID").required()])
                        .handler(external_task::external_task_handler),
                    Task::new("ThrowError")
                        .retries(0)
                        .handler(throw_error_task::throw_error_handler),
                    Task::new("DoNothingTask")
                        .retries(2)
                        .input_schema([text("message").required()])
                        .handler(|args: TaskArgs| Document::new().with("message", args.input.prop("message"))),
                    Task::new("SelfCancel")
                        .input_schema([checkbox("shouldCancel").default_value(false)])
                        .retries(4)
                        .handler(self_cancel_task::self_cancel_handler),
                ])
                .workflows([
                    Workflow::new("selfCancel")
                        .input_schema([checkbox("shouldCancel").default_value(false)])
                        .retries(4)
                        .handler(self_cancel::self_cancel_handler),
                    Workflow::new("updatePost")
                        .interface_name("MyUpdatePostWorkflowType")
                        .input_schema([
                            Field::from(relationship("post", "posts").max_depth(0).required()),
                            Field::from(text("message").required()),
                        ])
                        .handler(workflows_update_post::update_post_handler),
                    Workflow::new("updatePostJSONWorkflow")
                        .input_schema([
                            Field::from(relationship("post", "posts").max_depth(0).required()),
                            Field::from(text("message").required()),
                        ])
                        .handler(update_post_json_workflow_handler),
                    Workflow::new("retriesTest")
                        .input_schema([text("message").required()])
                        .handler(retries_test::retries_test_handler),
                    Workflow::new("retriesRollbackTest")
                        .input_schema([text("message").required()])
                        .handler(retries_rollback_test::retries_rollback_test_handler),
                    Workflow::new("retriesWorkflowLevelTest")
                        .input_schema([text("message").required()])
                        .retries(2)
                        .handler(retries_workflow_level_test::retries_workflow_level_test_handler),
                    Workflow::new("workflowNoRetriesSet")
                        .input_schema([text("message").required()])
                        .handler(no_retries_set::workflow_no_retries_set_handler),
                    Workflow::new("workflowRetries0")
                        .input_schema([text("message").required()])
                        .retries(0)
                        .handler(retries0::workflow_retries0_handler),
                    Workflow::new("workflowAndTasksRetriesUndefined")
                        .input_schema([text("message").required()])
                        .handler(workflow_and_tasks_retries_undefined::workflow_and_tasks_retries_undefined_handler),
                    Workflow::new("workflowRetries2TasksRetriesUndefined")
                        .retries(2)
                        .input_schema([text("message").required()])
                        .handler(workflow_retries2_tasks_retries_undefined::workflow_retries2_tasks_retries_undefined_handler),
                    Workflow::new("workflowRetries2TasksRetries0")
                        .retries(2)
                        .input_schema([text("message").required()])
                        .handler(workflow_retries2_tasks_retries0::workflow_retries2_tasks_retries0_handler),
                    Workflow::new("inlineTaskTest")
                        .input_schema([text("message").required()])
                        .handler(inline_task_test::inline_task_test_handler),
                    Workflow::new("failsImmediately")
                        .retries(0)
                        .handler(fails_immediately::fails_immediately_handler),
                    Workflow::new("fastParallelTask")
                        .input_schema([number("amount").required()])
                        .handler(fast_parallel_task_workflow::fast_parallel_task_handler),
                    Workflow::new("inlineTaskTestDelayed")
                        .input_schema([text("message").required()])
                        .handler(inline_task_test_delayed::inline_task_test_delayed_handler),
                    Workflow::new("externalWorkflow")
                        .input_schema([text("message").required()])
                        .handler(external_workflow::external_workflow_handler),
                    Workflow::new("retriesBackoffTest")
                        .input_schema([text("message").required()])
                        .handler(retries_backoff_test::retries_backoff_test_handler),
                    Workflow::new("subTask")
                        .input_schema([text("message").required()])
                        .handler(sub_task::sub_task_handler),
                    Workflow::new("subTaskFails")
                        .input_schema([text("message").required()])
                        .retries(3)
                        .handler(sub_task_fails::sub_task_fails_handler),
                    Workflow::new("longRunning")
                        .input_schema([text("postTitle")])
                        .retries(4)
                        .handler(long_running::long_running_handler),
                    Workflow::new("parallelTask")
                        .input_schema([number("amount").required()])
                        .handler(parallel_task_workflow::parallel_task_handler),
                    Workflow::new("exclusiveConcurrency")
                        .input_schema([
                            Field::from(text("resourceId").required()),
                            Field::from(number("delayMs")),
                        ])
                        .concurrency(Concurrency::new(|args: ConcurrencyArgs| {
                            format!("exclusive:{}", args.input.prop("resourceId").to_text())
                        }))
                        .handler(exclusive_concurrency::exclusive_concurrency_handler),
                    Workflow::new("noConcurrency")
                        .input_schema([
                            Field::from(text("resourceId").required()),
                            Field::from(number("delayMs")),
                        ])
                        .handler(no_concurrency::no_concurrency_handler),
                    Workflow::new("queueSpecificConcurrency")
                        .input_schema([
                            Field::from(text("resourceId").required()),
                            Field::from(number("delayMs")),
                        ])
                        .concurrency(Concurrency::new(|args: ConcurrencyArgs| {
                            format!(
                                "{}:exclusive:{}",
                                args.queue,
                                args.input.prop("resourceId").to_text()
                            )
                        }))
                        .handler(queue_specific_concurrency::queue_specific_concurrency_handler),
                    Workflow::new("supersedesConcurrency")
                        .input_schema([
                            Field::from(text("resourceId").required()),
                            Field::from(number("delayMs")),
                        ])
                        .concurrency(Concurrency {
                            key: SyncFunction::new(|args: ConcurrencyArgs| format!("supersedes:{}", args.input.prop("resourceId").to_text())),
                            exclusive: true,
                            supersedes: true,
                        })
                        .handler(supersedes_concurrency::supersedes_concurrency_handler),
                    Workflow::new("throwsInHandlerNoRetries").handler(throws_in_handler_no_retries::throws_in_handler_no_retries_handler),
                    Workflow::new("throwsInHandlerRetries1")
                        .retries(1)
                        .handler(throws_in_handler_retries1::throws_in_handler_retries1_handler),
                ]),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .db(sqlite(
            env::var("SQLITE_URL")
                .ok()
                .truthy_or(env::var("DATABASE_URL").ok())
                .truthy_or("file:./payload.db")
                .to_text(),
        )
        .when(
            (if env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuid") {
                Some(Value::from("uuid"))
            } else if env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuidv7") {
                Some(Value::from("uuidv7"))
            } else {
                None
            })
            .is_truthy(),
            |options| {
                options
                    .when(
                        env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuid"),
                        |options| options.id_type(IdColumn::Uuid),
                    )
                    .when(
                        !env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuid"),
                        |options| {
                            options.when(
                                env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuidv7"),
                                |options| options.id_type(IdColumn::UuidV7),
                            )
                        },
                    )
            },
        )
        .when(
            !(if env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuid") {
                Some(Value::from("uuid"))
            } else if env::var("PAYLOAD_DATABASE").ok().is("sqlite-uuidv7") {
                Some(Value::from("uuidv7"))
            } else {
                None
            })
            .is_truthy(),
            |options| options.auto_increment(true),
        )
        .push(false))
}
