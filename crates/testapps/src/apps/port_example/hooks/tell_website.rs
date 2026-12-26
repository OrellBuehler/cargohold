use std::env;

use cargohold::{
    AfterChangeArgs, Document, Result, Value,
    js::{Assign, Fetch, Js, Prop, fetch, log, run_async, stringify},
    json,
};

pub async fn tell_website(args: AfterChangeArgs) -> Result<Option<Document>> {
    let paths = json!([
        args.doc.prop("slug").cloned(),
        args.previous_doc.prop("slug").cloned()
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .filter(|item| item.is_truthy())
            .cloned()
            .collect::<Value>()
    });
    if let Err(error) = run_async(async {
        let answer = fetch(
            Fetch::new(format!(
                "{}/api/revalidate",
                env::var("WEBSITE_URL").ok().to_text()
            ))
            .body(stringify(Document::new().with("paths", &paths)))
            .set("Content-Type", "application/json")
            .set("x-secret", env::var("WEBSITE_SECRET").ok().truthy_or(""))
            .method("POST"),
        )
        .await?;
        if !answer.is_ok() {
            log::warn(format!("The website answered with {}", answer.status));
        }
        Ok(())
    })
    .await
    {
        log::error(format!("The website did not answer: {}", error));
    }
    Ok(Some(args.doc))
}
