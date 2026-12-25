use cargohold::{
    Collection, CollectionAdmin, FieldOperation, Find, LocalApi, Result, ValidateArgs, Validity,
    field, json, text,
};

pub fn prev_value() -> Collection {
    Collection::new("prev-value")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required().validate(title_validate))
        .field(text("description"))
        .versions(false)
}

async fn title_validate(args: ValidateArgs) -> Result<Validity> {
    let Some(id) = args
        .id
        .filter(|_| args.operation != Some(FieldOperation::Create))
    else {
        return Ok(Validity::Valid);
    };
    let find = Find::new("prev-value-relation")
        .req(&args.req)
        .override_access(true)
        .filter(field("previousValueRelation").is_in(json!([id])));
    let related = args.req.cms.find(find).await?;
    if related.docs.is_empty() || args.value == args.previous_value {
        return Ok(Validity::Valid);
    }
    Ok("Doc is being referenced, cannot change title".into())
}
