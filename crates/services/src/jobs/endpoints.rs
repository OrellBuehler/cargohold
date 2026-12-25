use cargohold_auth::without_cross_site_user;
use cargohold_contracts::{
    Document, DocumentExt, Endpoint, HandleSchedules, Jobs, Req, Response, Result, RunJobs, Value,
    json, json_response,
};
use http::StatusCode;

use super::{queue::is_allowed, schedules::has_schedules};

pub fn job_endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::get("/run", run),
        Endpoint::get("/handle-schedules", handle_schedules),
    ]
}

fn message(status: StatusCode, message: impl Into<String>) -> Result<Response> {
    json_response(status, &json!({ "message": message.into() }))
}

fn has_jobs(jobs: &Jobs) -> bool {
    !jobs.tasks.is_empty() || !jobs.workflows.is_empty()
}

async fn may_run(req: &Req) -> Result<bool> {
    is_allowed(req.cms.config.jobs.access.run.as_ref(), req).await
}

fn schedules(query: &Document) -> HandleSchedules {
    let all_queues = !matches!(query.text("allQueues"), None | Some("" | "false"));
    let mut args = HandleSchedules::new().all_queues(all_queues);
    args.queue = query.text("queue").map(String::from);
    args
}

async fn run(req: Req) -> Result<Response> {
    let config = &req.cms.config.jobs;
    if !has_jobs(config) {
        return message(StatusCode::OK, "No jobs to run.");
    }
    let req = without_cross_site_user(&req);
    if !may_run(&req).await? {
        return message(StatusCode::UNAUTHORIZED, req.t("error:unauthorized"));
    }
    let args = schedules(&req.query);
    let jobs = &req.cms.operations.jobs;
    if req.query.text("disableScheduling") != Some("true") && has_schedules(config) {
        jobs.handle_schedules(req.clone(), args.clone()).await?;
    }
    let mut run = RunJobs::new()
        .all_queues(args.all_queues)
        .override_access(true)
        .silent(req.query.text("silent") == Some("true"));
    run.queue = args.queue;
    if let Some(limit) = req.query.text("limit") {
        run.limit = limit.trim().parse().ok();
    }
    match jobs.run(req.clone(), run).await {
        Ok(result) => json_response(
            StatusCode::OK,
            &json!({
                "message": req.t("general:success"),
                "noJobsRemaining": result.no_jobs_remaining,
                "remainingJobsFromQueried": result.remaining_jobs_from_queried,
            }),
        ),
        Err(error) => {
            tracing::error!("There was an error running jobs: {error}");
            json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({
                    "message": req.t("error:unknown"),
                    "noJobsRemaining": true,
                    "remainingJobsFromQueried": 0,
                }),
            )
        }
    }
}

fn without_functions(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.retain(|_, value| value.get("$function").is_none());
            object.values_mut().for_each(without_functions);
        }
        Value::Array(items) => items.iter_mut().for_each(without_functions),
        _ => {}
    }
}

async fn handle_schedules(req: Req) -> Result<Response> {
    let config = &req.cms.config.jobs;
    if !has_jobs(config) {
        return message(StatusCode::OK, "No jobs to schedule.");
    }
    let req = without_cross_site_user(&req);
    if !may_run(&req).await? {
        return message(StatusCode::UNAUTHORIZED, req.t("error:unauthorized"));
    }
    if !has_schedules(config) {
        return message(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Cannot handle schedules because no tasks or workflows with schedules are defined.",
        );
    }
    let args = schedules(&req.query);
    let handled = req.cms.operations.jobs.handle_schedules(req.clone(), args);
    let handled = handled.await?;
    let mut body = json!({
        "errored": handled.errored,
        "message": req.t("general:success"),
        "queued": handled.queued,
        "skipped": handled.skipped,
    });
    without_functions(&mut body);
    json_response(StatusCode::OK, &body)
}
