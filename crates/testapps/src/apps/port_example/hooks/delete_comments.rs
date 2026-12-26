use cargohold::{
    AfterDeleteArgs, DeleteById, Document, Find, LocalApi, Result, field,
    js::{Js, Prop},
};

pub async fn delete_comments(args: AfterDeleteArgs) -> Result<Option<Document>> {
    let answers = args
        .req
        .cms
        .find(
            Find::new("posts")
                .depth(0)
                .pagination(false)
                .req(&args.req)
                .filter(field("parent").equals(args.id.to_json())),
        )
        .await?;
    for answer in &answers.docs {
        args.req
            .cms
            .delete_by_id(DeleteById::new("posts", answer.prop("id").to_id()).req(&args.req))
            .await?;
    }
    Ok(None)
}
