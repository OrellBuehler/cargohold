use cargohold::{
    Document, EmailMessage, Find, LocalApi, Result, TaskArgs, TaskOutput, Value, field,
    js::{
        Assign, Js, Prop, When, add, addresses, count_of, get_date, log, now_ms, set_date,
        valid_iso_date,
    },
    json,
};

pub async fn remind_handler(args: TaskArgs) -> Result<TaskOutput> {
    let mut limit = now_ms();
    limit = set_date(
        limit,
        [get_date(limit) - args.input.prop("days").defined_or(7).to_number()],
    );
    let mut sent: Option<Value> = Some(json!(0));
    let mut page: Option<Value> = Some(json!(1));
    let mut has_next_page: Option<Value> = Some(Value::from(true));
    while has_next_page.is_truthy() {
        let result = args
            .req
            .cms
            .find(
                Find::new("orders")
                    .when_some(count_of(&page), |query, own| query.page(own))
                    .limit(100)
                    .filter(
                        field("status")
                            .equals("open")
                            .and(field("createdAt").less_than(valid_iso_date(limit)?)),
                    )
                    .override_access(true),
            )
            .await?;
        for order in &result.docs {
            args.req
                .cms
                .send_email(
                    EmailMessage::default()
                        .to(addresses(order.prop("email")))
                        .subject("Reminder")
                        .text(format!(
                            "Order {} is still open",
                            order.prop("number").to_text()
                        )),
                )
                .await?;
            sent = Some(add(&sent, 1));
        }
        has_next_page = Some(Value::from(result.info.has_next_page));
        page = Some(add(&page, 1));
    }
    log::info(format!("{} reminders sent", sent.to_text()));
    Ok(Document::new().with("sent", &sent))
}
