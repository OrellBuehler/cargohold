use cargohold::{
    BeforeChangeArgs, BoxFuture, Document, FindById, LocalApi, Req, Result, Value,
    js::{Assign, Js, Prop},
};

fn path_of<'f>(id: Option<&'f Value>, req: &'f Req) -> BoxFuture<'f, Result<String>> {
    Box::pin(async move {
        let post = req
            .cms
            .find_by_id(FindById::new("posts", id.to_id()).depth(0).req(req))
            .await?;
        if !post.prop("parent").is_truthy() {
            return Ok(format!("/{}", post.prop("slug").to_text()));
        }
        Ok(format!(
            "{}/{}",
            path_of(post.prop("parent"), req).await?,
            post.prop("slug").to_text()
        ))
    })
}

pub async fn page_path(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = if args.data.prop("parent").is_truthy() {
        format!(
            "{}/{}",
            path_of(args.data.prop("parent"), &args.req).await?,
            args.data.prop("slug").to_text()
        )
    } else {
        format!("/{}", args.data.prop("slug").to_text())
    };
    args.data.assign("path", value);
    Ok(Some(args.data))
}
