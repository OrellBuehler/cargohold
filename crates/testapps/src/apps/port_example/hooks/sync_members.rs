use cargohold::{
    AfterChangeArgs, Document, FindById, LocalApi, Result, UpdateById, Value,
    js::{Assign, Js, Prop, Set, join_lists},
    json,
};

pub async fn sync_members(args: AfterChangeArgs) -> Result<Option<Document>> {
    let removed = args
        .previous_doc
        .prop("members")
        .truthy_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|id| !args.doc.prop("members").truthy_or(json!([])).includes(id))
                .cloned()
                .collect::<Value>()
        });
    let added = args
        .doc
        .prop("members")
        .truthy_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|id| {
                    !args
                        .previous_doc
                        .prop("members")
                        .truthy_or(json!([]))
                        .includes(id)
                })
                .cloned()
                .collect::<Value>()
        });
    for id in join_lists([removed.clone(), added.clone()])
        .list()
        .into_iter()
        .flatten()
    {
        let user = args
            .req
            .cms
            .find_by_id(FindById::new("users", id.to_id()).depth(0).req(&args.req))
            .await?;
        let mut projects = Set::new(user.prop("projects").truthy_or(json!([])));
        if added.includes(id) {
            projects.add(args.doc.prop("id"));
        } else {
            projects.delete(args.doc.prop("id"));
        }
        args.req
            .cms
            .update_by_id(
                UpdateById::new(
                    "users",
                    id.to_id(),
                    Document::new().with("projects", projects.values()),
                )
                .req(&args.req),
            )
            .await?;
    }
    Ok(Some(args.doc))
}
