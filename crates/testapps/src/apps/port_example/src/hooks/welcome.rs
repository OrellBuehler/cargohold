use cargohold::{
    AfterChangeArgs, Document, EmailMessage, Operation, Result,
    js::{Js, Prop, addresses},
};

pub async fn welcome(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.operation == Operation::Create {
        args.req
            .cms
            .send_email(
                EmailMessage::default()
                    .html(format!("<p>Hello {}</p>", args.doc.prop("name").to_text()))
                    .subject("Welcome")
                    .to(addresses(args.doc.prop("email"))),
            )
            .await?;
    }
    Ok(None)
}
