use cargohold::{
    Access, AccessArgs, Collection, Error, Result, document, join, relationship, text,
};

// Not ported yet: joins/collections/OperatorHandlerJoins.ts:12
//
// ({ req }) => {
//   if (req.context.useOperatorHandlerIDAccessConstraint) {
//     return { id: { not_like: req.context.excludedChildID } }
//   }
//
//   if (req.context.useFieldSpecificOperatorHandlerAccessConstraint) {
//     return { title: { not_equals: 'blocked' } }
//   }
//
//   return true
// }
fn operator_handler_join_articles_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "joins/collections/OperatorHandlerJoins.ts:12",
    ))
}

// Not ported yet: title: a function in data, joins/collections/OperatorHandlerJoins.ts:41
pub fn operator_handler_join_articles() -> Collection {
    Collection::new("operator-handler-join-articles")
        .read_access(operator_handler_join_articles_read_access)
        .field(text("id"))
        .field(relationship("parent", "operator-handler-join-parents"))
        .field(
            text("title")
                .custom(document! { "useCaseInsensitiveComparison": { "$function": true } }),
        )
        .versions(false)
}

// Not ported yet: title: a function in data, joins/collections/OperatorHandlerJoins.ts:65
pub fn operator_handler_join_notes() -> Collection {
    Collection::new("operator-handler-join-notes")
        .read_access(operator_handler_join_articles_read_access)
        .field(text("id"))
        .field(relationship("parent", "operator-handler-join-parents"))
        .field(
            text("title")
                .custom(document! { "useCaseInsensitiveComparison": { "$function": true } }),
        )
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
