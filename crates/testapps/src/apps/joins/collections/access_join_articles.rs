use cargohold::{
    Access, AccessArgs, Collection, array, field, group, js::Js, json, number, point, relationship,
    select, tab, tabs, text,
};

pub fn access_join_articles() -> Collection {
    Collection::new("access-join-articles")
        .trash(true)
        .read_access(access_join_articles_read_access)
        .field(relationship("parent", "access-join-parents"))
        .field(text("title"))
        .field(text("availability"))
        .field(number("score"))
        .field(point("coordinates"))
        .field(
            select(
                "tags",
                [
                    "allowed-marker",
                    "available",
                    "not-permitted",
                    "unavailable",
                ],
            )
            .has_many(true),
        )
        .field(select("mixedTags", ["available", "not-permitted"]).has_many(true))
        .field(text("variantValue"))
        .field(select("variantSelect", ["available", "unavailable"]))
        .field(
            select("localizedTags", ["available", "unavailable"])
                .has_many(true)
                .localized(),
        )
        .field(select("articleTags", ["available", "unavailable"]).has_many(true))
        .field(relationship("owner", "users"))
        .field(json("settings"))
        .field(array("items").field(select("tags", ["available", "unavailable"]).has_many(true)))
        .field(
            group("details")
                .field(select("articleTags", ["available", "unavailable"]).has_many(true))
                .field(text("status"))
                .field(select("tags", ["available", "not-permitted"]).has_many(true))
                .field(select("mixedTags", ["available", "not-permitted"]).has_many(true)),
        )
        .field(
            tabs().tab(
                tab("articleMeta")
                    .field(select("articleTags", ["available", "unavailable"]).has_many(true))
                    .field(text("status")),
            ),
        )
}

fn access_join_articles_read_access(args: AccessArgs) -> Access {
    if args.req.context.get("useNearAccessConstraint").is_truthy() {
        return Access::Where(field("coordinates").near(json!([0, 0, 1000])));
    }
    if args
        .req
        .context
        .get("useMixedFieldShapeAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("mixedTags").equals("available"));
    }
    if args
        .req
        .context
        .get("useNestedHasManyAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("details.tags").exists(false));
    }
    if args
        .req
        .context
        .get("useNestedMixedFieldShapeAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("details.mixedTags").equals("available"));
    }
    if args
        .req
        .context
        .get("useContainsAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("tags").contains("available"));
    }
    if args
        .req
        .context
        .get("useMixedScalarFieldShapeAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("variantValue").equals(5));
    }
    if args
        .req
        .context
        .get("useScalarSelectAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("variantSelect").equals("available"));
    }
    if args
        .req
        .context
        .get("useLocalizedHasManyAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("localizedTags").equals("available"));
    }
    if args
        .req
        .context
        .get("useArrayHasManyAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("items.tags").exists(false));
    }
    if args
        .req
        .context
        .get("useNotEqualsAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("tags").not_equals("unavailable"));
    }
    if args.req.context.get("useNotInAccessConstraint").is_truthy() {
        return Access::Where(field("tags").not_in(json!(["unavailable"])));
    }
    if args
        .req
        .context
        .get("useEmptyInAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("tags").is_in(json!([])));
    }
    if args
        .req
        .context
        .get("useMultipleInAccessConstraint")
        .is_truthy()
    {
        return Access::Where(
            field("availability")
                .equals("available")
                .and(field("tags").is_in(json!(["not-permitted", "allowed-marker"]))),
        );
    }
    if args
        .req
        .context
        .get("useMissingHasManyAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("articleTags").exists(false));
    }
    if args
        .req
        .context
        .get("useMissingGroupHasManyAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("details.articleTags").exists(false));
    }
    if args
        .req
        .context
        .get("useMissingTabHasManyAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("articleMeta.articleTags").exists(false));
    }
    if args
        .req
        .context
        .get("useMissingEverywhereAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("missingTags").exists(false));
    }
    if args
        .req
        .context
        .get("useMissingGroupEverywhereAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("details.missingTags").exists(false));
    }
    if args
        .req
        .context
        .get("useMissingTabEverywhereAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("articleMeta.missingTags").exists(false));
    }
    if args
        .req
        .context
        .get("useFlattenedFieldCollisionAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("details.status").equals("available"));
    }
    if args
        .req
        .context
        .get("useReverseFlattenedFieldCollisionAccessConstraint")
        .is_truthy()
    {
        return Access::Allow;
    }
    if args
        .req
        .context
        .get("useCombinedFlattenedFieldCollisionAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("details.status").equals("available"));
    }
    if args.req.context.get("useIDAccessConstraint").is_truthy() {
        return Access::Where(field("id").equals(args.req.context.get("allowedChildID")));
    }
    if args
        .req
        .context
        .get("useUndefinedInAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("id").is_in(args.req.context.get("allowedChildIDs")));
    }
    if args
        .req
        .context
        .get("useOperatorHandlerAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("title").not_like("nino"));
    }
    if args
        .req
        .context
        .get("useSystemIDOperatorHandlerAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("id").not_equals(args.req.context.get("excludedChildID")));
    }
    if args
        .req
        .context
        .get("useNumberLikeAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("score").like("5"));
    }
    if args
        .req
        .context
        .get("useNestedRelationshipAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("owner.email").exists(false));
    }
    if args
        .req
        .context
        .get("useNestedJSONAccessConstraint")
        .is_truthy()
    {
        return Access::Where(field("settings.approved").exists(false));
    }
    Access::Where(
        field("availability")
            .not_equals("missing")
            .and(field("tags").equals("available"))
            .and(field("title").not_equals("restricted child")),
    )
}
