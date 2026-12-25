use std::time::Duration;

use cargohold::{
    Create, Document, LocalApi, Result, TaskArgs, WorkflowArgs, document,
    js::{Js, Prop},
};
use tokio::time::sleep;

pub async fn long_running_handler(args: WorkflowArgs) -> Result<()> {
    for id in 0..4 {
        let task = async |_: TaskArgs| sleep(Duration::from_millis(500)).await;
        args.tasks
            .inline(id.to_string(), Document::new(), task)
            .await?;
    }
    let title = args.job.prop("input").prop("postTitle");
    if title.is_truthy() {
        let create = Create::new("posts", document! { "title": title.to_text() });
        let create = create.override_access(true).req(&args.req);
        args.req.cms.create(create).await?;
    }
    Ok(())
}
