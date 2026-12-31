use cargohold::{
    BeforeChangeArgs, Collection, Config, Document, FieldAdmin, Operation, Value,
    js::{Assign, Prop, change_collection},
    json, relationship,
};

pub fn signed(args: BeforeChangeArgs) -> Option<Document> {
    if args.req.user.is_none() {
        return Some(args.data);
    }
    Some(
        args.data
            .with("changedBy", args.req.user.prop("id"))
            .with_all(if args.operation == Operation::Create {
                Some(Value::from(
                    Document::new().with("madeBy", args.req.user.prop("id")),
                ))
            } else {
                Some(json!({}))
            }),
    )
}

fn redirects_changes(collection: Collection) -> Collection {
    collection
        .before_change(signed)
        .field(relationship("madeBy", "users").admin(FieldAdmin::new().read_only(true)))
        .field(relationship("changedBy", "users").admin(FieldAdmin::new().read_only(true)))
}

pub fn plugin(mut config: Config) -> Config {
    change_collection(&mut config, "redirects", redirects_changes);
    config
}
