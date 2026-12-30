use cargohold::{
    AfterScheduleArgs, Count, Create, Delete, Document, EmailMessage, Error, Find, LocalApi,
    Result, TaskArgs, TaskOutput, Value, WorkflowArgs, field,
    js::{
        Assign, DateFormat, Js, Listed, Prop, ScheduleParts, When, add, addresses, count_of,
        entries, get_date, iso_date, join_lists, now_ms, set_date, sleep, sum_of, time_of,
        valid_iso_date,
    },
    json,
};

use crate::apps::port_club::lib::list;

pub async fn remind_members_after_schedule(args: AfterScheduleArgs) -> Result<()> {
    args.req
        .cms
        .create(
            Create::new(
                "audit-log",
                Document::new()
                    .with(
                        "action",
                        format!("schedule {}", args.outcome.schedule_status()),
                    )
                    .with(
                        "changes",
                        json!([Some(Value::from(
                            Document::new()
                                .with(
                                    "field",
                                    args.queueable.task_config.as_ref().map(|own| &own.slug)
                                )
                                .with("to", args.outcome.schedule_job().is_some())
                        ))]),
                    )
                    .with("slug", "jobs"),
            )
            .override_access(true),
        )
        .await?;
    args.default_after_schedule
        .clone()
        .call(args.clone())
        .await?;
    Ok(())
}

pub async fn remind_members_handler(args: TaskArgs) -> Result<TaskOutput> {
    let days = args.input.prop("days").defined_or(14);
    let mut until = now_ms();
    until = set_date(until, [sum_of(get_date(until), &days)]);
    let mut page: Option<Value> = Some(json!(1));
    let mut sent: Option<Value> = Some(json!(0));
    let mut has_next_page: Option<Value> = Some(Value::from(true));
    while has_next_page.is_truthy() {
        let result = args
            .req
            .cms
            .find(
                Find::new("users")
                    .limit(100)
                    .when_some(count_of(&page), |query, own| query.page(own))
                    .filter(
                        field("memberUntil")
                            .less_than_equal(valid_iso_date(until)?)
                            .and(field("reminded").not_equals(true)),
                    )
                    .override_access(true),
            )
            .await?;
        for group in list::chunk(
            Some(&result.docs.iter().cloned().collect::<Value>()),
            Some(&json!(10)),
        )
        .each()
        .iter()
        {
            for user in group.list().into_iter().flatten() {
                args.req
                    .cms
                    .send_email(
                        EmailMessage::default()
                            .subject("Your membership ends soon")
                            .text(format!(
                                "Dear {}, your membership ends on {}.",
                                user.prop("name").to_text(),
                                DateFormat::new("de-CH").format(time_of(user.prop("memberUntil")))
                            ))
                            .to(addresses(user.prop("email"))),
                    )
                    .await?;
            }
            sent = Some(add(&sent, group.length()));
            sleep(1000).await;
        }
        has_next_page = Some(Value::from(result.info.has_next_page));
        page = result.info.next_page.defined_or(add(&page, 1));
    }
    Ok(Document::new().with("sent", &sent))
}

pub async fn clean_up_handler(args: TaskArgs) -> Result<TaskOutput> {
    let old = iso_date(time_of(
        now_ms() - ((((1000.0 * 60.0) * 60.0) * 24.0) * 365.0),
    ));
    let source = args
        .req
        .cms
        .delete(
            Delete::new("audit-log")
                .filter(field("createdAt").less_than(old.to_json()))
                .override_access(true),
        )
        .await?;
    if source.errors.listed().length().is_truthy() {
        return Err(Error::internal(
            source
                .errors
                .listed()
                .list()
                .map(|items| {
                    items
                        .iter()
                        .map(|error| error.prop("message").cloned())
                        .collect::<Value>()
                })
                .join("; ")
                .to_text(),
        )
        .with_name("Error"));
    }
    Ok(Document::new().with("deleted", source.docs.len()))
}

pub async fn note_good_handler(args: TaskArgs) -> Result<TaskOutput> {
    let source = args
        .req
        .cms
        .count(
            Count::new("goods")
                .override_access(true)
                .filter(field("name").equals(args.input.prop("name").cloned())),
        )
        .await?;
    args.req
        .cms
        .create(
            Create::new(
                "audit-log",
                Document::new()
                    .with("action", "noted")
                    .with(
                        "changes",
                        json!([Some(Value::from(
                            Document::new().with("found", source.total_docs)
                        ))]),
                    )
                    .with("document", args.input.prop("name"))
                    .with("slug", "goods"),
            )
            .override_access(true)
            .req(&args.req),
        )
        .await?;
    Ok(Document::new())
}

pub async fn report_handler(args: WorkflowArgs) -> Result<()> {
    let source = args.tasks.run("cleanUp", "clean", Document::new()).await?;
    let source_2 = args
        .req
        .cms
        .find(Find::new("users").pagination(false).override_access(true))
        .await?;
    let by_rank = list::group_by(
        Some(&source_2.docs.iter().cloned().collect::<Value>()),
        |user| user.prop("rank").defined_or("guest"),
    );
    let lines = entries(&by_rank).list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(format!(
                    "{}: {}",
                    item.prop(0).to_text(),
                    item.prop(1).length().to_text()
                )))
            })
            .collect::<Value>()
    });
    args.req
        .cms
        .send_email(EmailMessage {
            text: join_lists([
                Some(json!([format!(
                    "Deleted entries: {}",
                    source.prop("deleted").to_text()
                )])),
                lines.clone(),
            ])
            .join("\n")
            .string(),
            ..EmailMessage::default()
                .subject(format!("Report {}", args.tasks.job().prop("id").to_text()))
                .to(addresses(args.tasks.job().prop("input").prop("to")))
        })
        .await?;
    Ok(())
}
