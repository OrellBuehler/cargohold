use cargohold::{
    AfterChangeArgs, Cms, Document, EmailMessage, Find, LocalApi, Operation, Result, Update,
    document, field,
    js::{Js, Prop, addresses, in_background, log},
};

async fn welcome(cms: &Cms, project: &Document) -> Result<()> {
    let source = cms
        .find(
            Find::new("users")
                .limit(project.prop("members").length().unwrap_or_default() as i64)
                .filter(field("id").is_in(project.prop("members").cloned())),
        )
        .await?;
    for user in &source.docs {
        cms.send_email(
            EmailMessage::default()
                .subject(format!("Welcome to {}", project.prop("title").to_text()))
                .to(addresses(user.prop("email"))),
        )
        .await?;
    }
    Ok(())
}

pub fn welcome_members(args: AfterChangeArgs) -> Option<Document> {
    if args.operation == Operation::Create && args.doc.prop("members").is_truthy() {
        {
            let cms = args.req.cms.clone();
            let doc = args.doc.clone();
            in_background(async move {
                if let Err(err) = welcome(&cms, &doc).await {
                    log::error(format!("No mail was sent: {}", err));
                }
                Ok(())
            });
        }
    }
    {
        let doc = args.doc.clone();
        in_background(async move {
            log::info(format!("Project {} was saved", doc.prop("id").to_text()));
            Ok(())
        });
    }
    {
        let cms = args.req.cms.clone();
        let doc = args.doc.clone();
        in_background(async move {
            cms.update(
                Update::new("projects", document! { "hasChild": true })
                    .filter(field("id").equals(doc.prop("parent").cloned())),
            )
            .await?;
            Ok(())
        });
    }
    Some(args.doc)
}
