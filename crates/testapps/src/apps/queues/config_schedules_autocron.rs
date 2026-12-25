use cargohold::{
    AdminConfig, AutoLogin, AutoRun, AutoRunCron, Collection, CollectionAdmin, Concurrency,
    ConcurrencyArgs, Config, Error, Field, Jobs, ProcessingOrder, Result, Schedule, SyncFunction,
    Task, TaskArgs, TaskOutput, TypescriptConfig, Workflow, WorkflowArgs, checkbox,
    js::{Js, Prop},
    number, relationship, rich_text, text,
};

use crate::apps::queues::{
    get_config,
    runners::update_post,
    tasks::{
        create_simple_retries_undefined_task, create_simple_retries0_task, create_simple_task,
        create_simple_with_duplicate_message_task, do_nothing_task, every_second_max2_task,
        every_second_task, self_cancel_task, throw_error_task,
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

// Not ported yet: runners/externalTask.ts#externalTaskHandler
//
// import type { TaskHandler } from 'payload'
//
// export const externalTaskHandler: TaskHandler<'ExternalTask'> = async ({ input, req }) => {
//   const newSimple = await req.payload.create({
//     collection: 'simple',
//     req,
//     data: {
//       title: input.message,
//     },
//     overrideAccess: true,
//   })
//   return {
//     output: {
//       simpleID: newSimple.id,
//     },
//   }
// }
fn external_task_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented(
        "runners/externalTask.ts#externalTaskHandler",
    ))
}

// Not ported yet: queues/workflows/updatePostJSON.ts:19
//
// [
//   {
//     task: 'UpdatePost',
//     id: '1',
//     input: ({ job }) => ({
//       post: job.input.post,
//       message: job.input.message,
//     }),
//   },
//   {
//     task: 'UpdatePostStep2',
//     id: '2',
//     input: ({ job }) => ({
//       post: job.taskStatus.UpdatePost['1'].input.post,
//       messageTwice: job.taskStatus.UpdatePost['1'].output.messageTwice,
//     }),
//     condition({ job }) {
//       return !!job?.taskStatus?.UpdatePost?.['1']?.complete
//     },
//     completesJob: true,
//   },
// ]
fn update_post_json_workflow_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/updatePostJSON.ts:19",
    ))
}

// Not ported yet: runners/externalWorkflow.ts#externalWorkflowHandler
//
// import type { WorkflowHandler } from 'payload'
//
// export const externalWorkflowHandler: WorkflowHandler<'externalWorkflow'> = async ({
//   job,
//   tasks,
// }) => {
//   await tasks.ExternalTask('1', {
//     input: {
//       message: job.input.message,
//     },
//   })
// }
fn external_workflow_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "runners/externalWorkflow.ts#externalWorkflowHandler",
    ))
}

// Not ported yet: editor (lexicalEditor), queues/config.schedules-autocron.ts:11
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
        .jobs(
            Jobs::new()
                .auto_run(AutoRun::Crons(vec![
                    AutoRunCron::new()
                        .silent(true)
                        .cron("* * * * * *")
                        .limit(100)
                        .queue("autorunSecond")
                        .disable_scheduling(false),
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
                        .handler(external_task_handler),
                    Task::new("ThrowError")
                        .retries(0)
                        .handler(throw_error_task::throw_error_handler),
                    Task::new("DoNothingTask")
                        .retries(2)
                        .input_schema([text("message").required()])
                        .handler(do_nothing_task::do_nothing_task_handler),
                    Task::new("SelfCancel")
                        .input_schema([checkbox("shouldCancel").default_value(false)])
                        .retries(4)
                        .handler(self_cancel_task::self_cancel_handler),
                    Task::new("EverySecond")
                        .schedule([Schedule::new("* * * * * *", "autorunSecond")
                            .before_schedule(every_second_task::every_second_before_schedule)
                            .after_schedule(every_second_task::every_second_after_schedule)])
                        .input_schema([text("message").required()])
                        .handler(every_second_task::every_second_handler),
                    Task::new("EverySecondMax2")
                        .schedule([Schedule::new("* * * * * *", "default")
                            .before_schedule(every_second_max2_task::every_second_max2_before_schedule)
                            .after_schedule(every_second_max2_task::every_second_max2_after_schedule)])
                        .input_schema([text("message").required()])
                        .handler(every_second_max2_task::every_second_max2_handler),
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
                        .handler(external_workflow_handler),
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
}
