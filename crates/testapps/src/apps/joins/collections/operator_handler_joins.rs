use cargohold::{
    Access, AccessArgs, Collection, document, field, join, js::Js, relationship, text,
};

fn operator_handler_join_articles_read_access(args: AccessArgs) -> Access {
    if args
        .req
        .context
        .get("useOperatorHandlerIDAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("id").not_like(args.req.context.get("excludedChildID")));
    }
    if args
        .req
        .context
        .get("useFieldSpecificOperatorHandlerAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("title").not_equals("blocked"));
    }
    Access::Allow
}

pub fn operator_handler_join_articles() -> Collection {
    Collection::new("operator-handler-join-articles")
        .read_access(operator_handler_join_articles_read_access)
        .field(text("id"))
        .field(relationship("parent", "operator-handler-join-parents"))
        .field(text("title").custom(document! { "useCaseInsensitiveComparison": false }))
        .versions(false)
}

pub fn operator_handler_join_notes() -> Collection {
    Collection::new("operator-handler-join-notes")
        .read_access(operator_handler_join_articles_read_access)
        .field(text("id"))
        .field(relationship("parent", "operator-handler-join-parents"))
        .field(text("title").custom(document! { "useCaseInsensitiveComparison": true }))
        .versions(false)
}

pub fn operator_handler_join_parents() -> Collection {
    Collection::new("operator-handler-join-parents")
        .field(join(
            "children",
            [
                "operator-handler-join-articles",
                "operator-handler-join-notes",
            ],
            "parent",
        ))
        .versions(false)
}
