use cargohold::{
    Document, Error, FindGlobal, LocalApi, Req, Result, Value,
    js::{Assign, Fetch, Js, Prop, fetch, hmac_sha256_hex, log, run_async, settled, stringify},
    json, now_iso,
};

pub async fn notify(req: &Req, event: Option<&Value>, data: Option<&Value>) -> Result<()> {
    let settings = req
        .cms
        .find_global(
            FindGlobal::new("settings")
                .depth(0)
                .req(req)
                .override_access(true),
        )
        .await?;
    let hooks = settings
        .prop("webhooks")
        .defined_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|hook| {
                    hook.prop("events").includes(event) && hook.prop("enabled").is_truthy()
                })
                .cloned()
                .collect::<Value>()
        });
    if !hooks.length().is_truthy() {
        return Ok(());
    }
    let body = stringify(
        Document::new()
            .with("event", event)
            .with("data", data)
            .with("at", now_iso()),
    );
    let results = {
        let mut items = Vec::new();
        for item in hooks.list().into_iter().flatten() {
            items.push(settled(
                run_async(async {
                    let signature = hmac_sha256_hex(item.prop("secret"), &body);
                    let response = fetch(
                        Fetch::new(item.prop("url"))
                            .method("POST")
                            .set("Content-Type", "application/json")
                            .set("X-Signature", &signature)
                            .body(&body),
                    )
                    .await?;
                    if !response.is_ok() {
                        return Err(Error::internal(format!(
                            "{} answered with {}",
                            item.prop("url").to_text(),
                            response.status
                        ))
                        .with_name("Error"));
                    }
                    Ok(Some(Value::from(response.status)))
                })
                .await,
            ));
        }
        Value::Array(items)
    };
    for (result, index_2) in results.list().into_iter().flatten().zip(0i64..) {
        if result.prop("status").is("rejected") {
            log::error(format!(
                "Webhook {} failed: {}",
                hooks.prop(index_2).prop("url").to_text(),
                result.prop("reason").prop("message").to_text()
            ));
        }
    }
    Ok(())
}
