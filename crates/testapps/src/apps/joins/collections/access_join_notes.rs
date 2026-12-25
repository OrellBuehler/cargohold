use cargohold::{
    Access, AccessArgs, Collection, Error, Result, array, group, json, number, point, relationship,
    select, tab, tabs, text,
};

pub fn access_join_notes() -> Collection {
    Collection::new("access-join-notes")
        .read_access(access_join_notes_read_access)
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
        .field(select("mixedTags", ["available", "not-permitted"]))
        .field(number("variantValue"))
        .field(select("variantSelect", ["available", "unavailable"]))
        .field(
            select("localizedTags", ["available", "unavailable"])
                .has_many(true)
                .localized(),
        )
        .field(relationship("owner", "users"))
        .field(json("settings"))
        .field(text("details_status"))
        .field(array("items").field(select("tags", ["available", "unavailable"]).has_many(true)))
        .field(
            group("details")
                .field(select("tags", ["available", "not-permitted"]).has_many(true))
                .field(select("mixedTags", ["available", "not-permitted"])),
        )
        .field(tabs().tab(tab("articleMeta").field(text("status"))))
}

// Not ported yet: joins/collections/AccessJoinNotes.ts:8
//
// ({ req }) => {
//   if (req.context.useNearAccessConstraint) {
//     return { coordinates: { near: [0, 0, 1000] } }
//   }
//
//   if (req.context.useMixedFieldShapeAccessConstraint) {
//     return { mixedTags: { equals: 'available' } }
//   }
//
//   if (req.context.useNestedHasManyAccessConstraint) {
//     return { 'details.tags': { exists: false } }
//   }
//
//   if (req.context.useNestedMixedFieldShapeAccessConstraint) {
//     return { 'details.mixedTags': { equals: 'available' } }
//   }
//
//   if (req.context.useContainsAccessConstraint) {
//     return { tags: { contains: 'available' } }
//   }
//
//   if (req.context.useMixedScalarFieldShapeAccessConstraint) {
//     return { variantValue: { equals: 5 } }
//   }
//
//   if (req.context.useScalarSelectAccessConstraint) {
//     return { variantSelect: { equals: 'available' } }
//   }
//
//   if (req.context.useLocalizedHasManyAccessConstraint) {
//     return { localizedTags: { equals: 'available' } }
//   }
//
//   if (req.context.useArrayHasManyAccessConstraint) {
//     return { 'items.tags': { exists: false } }
//   }
//
//   if (req.context.useNotEqualsAccessConstraint) {
//     return { tags: { not_equals: 'unavailable' } }
//   }
//
//   if (req.context.useNotInAccessConstraint) {
//     return { tags: { not_in: ['unavailable'] } }
//   }
//
//   if (req.context.useEmptyInAccessConstraint) {
//     return { tags: { in: [] } }
//   }
//
//   if (req.context.useMultipleInAccessConstraint) {
//     return {
//       availability: { equals: 'available' },
//       tags: { in: ['not-permitted', 'allowed-marker'] },
//     }
//   }
//
//   if (req.context.useMissingHasManyAccessConstraint) {
//     return true
//   }
//
//   if (req.context.useMissingGroupHasManyAccessConstraint) {
//     return true
//   }
//
//   if (req.context.useMissingTabHasManyAccessConstraint) {
//     return true
//   }
//
//   if (req.context.useMissingEverywhereAccessConstraint) {
//     return { missingTags: { exists: false } }
//   }
//
//   if (req.context.useMissingGroupEverywhereAccessConstraint) {
//     return { 'details.missingTags': { exists: false } }
//   }
//
//   if (req.context.useMissingTabEverywhereAccessConstraint) {
//     return { 'articleMeta.missingTags': { exists: false } }
//   }
//
//   if (req.context.useFlattenedFieldCollisionAccessConstraint) {
//     return true
//   }
//
//   if (req.context.useReverseFlattenedFieldCollisionAccessConstraint) {
//     return { details_status: { equals: 'available' } }
//   }
//
//   if (req.context.useCombinedFlattenedFieldCollisionAccessConstraint) {
//     return { details_status: { equals: 'available' } }
//   }
//
//   if (req.context.useIDAccessConstraint) {
//     return { id: { equals: req.context.allowedChildID } }
//   }
//
//   if (req.context.useUndefinedInAccessConstraint) {
//     return { id: { in: req.context.allowedChildIDs } }
//   }
//
//   if (req.context.useOperatorHandlerAccessConstraint) {
//     return { title: { not_like: 'nino' } }
//   }
//
//   if (req.context.useSystemIDOperatorHandlerAccessConstraint) {
//     return { id: { not_equals: req.context.excludedChildID } }
//   }
//
//   if (req.context.useNumberLikeAccessConstraint) {
//     return { score: { like: '5' } }
//   }
//
//   if (req.context.useNestedRelationshipAccessConstraint) {
//     return { 'owner.email': { exists: false } }
//   }
//
//   if (req.context.useNestedJSONAccessConstraint) {
//     return { 'settings.approved': { exists: false } }
//   }
//
//   return {
//     availability: { not_equals: 'missing' },
//     tags: { equals: 'available' },
//     title: { not_equals: 'restricted child' },
//   }
// }
fn access_join_notes_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "joins/collections/AccessJoinNotes.ts:8",
    ))
}
