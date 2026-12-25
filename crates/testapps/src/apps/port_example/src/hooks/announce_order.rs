use cargohold::{
    AfterChangeArgs, Document, EmailMessage, Find, FindGlobal, LocalApi, Operation, Result, Value,
    field,
    js::{Js, Prop, addresses, log, run_async},
};

pub async fn announce_order(args: AfterChangeArgs) -> Result<Option<Document>> {
    let settings = args
        .req
        .cms
        .find_global(FindGlobal::new("settings").depth(0).req(&args.req))
        .await?;
    if args.operation != Operation::Create || !settings.prop("sendsEmails").is_truthy() {
        return Ok(Some(args.doc));
    }
    let source = args
        .req
        .cms
        .find(
            Find::new("users")
                .limit(0)
                .req(&args.req)
                .filter(field("roles").contains("admin")),
        )
        .await?;
    let emails = source
        .docs
        .iter()
        .map(|user| user.prop("email").cloned())
        .collect::<Value>()
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        });
    if let Err(err) = run_async(async {
        for to in emails.list().into_iter().flatten() {
            args.req
                .cms
                .send_email(
                    EmailMessage::default()
                        .subject(format!("Order {}", args.doc.prop("number").to_text()))
                        .text(args.doc.prop("total").to_text())
                        .to(addresses(to)),
                )
                .await?;
        }
        Ok(())
    })
    .await
    {
        log::error(format!("The order was not announced: {}", err));
    }
    Ok(Some(args.doc))
}
