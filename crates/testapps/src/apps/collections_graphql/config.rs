use cargohold::{
    AfterDeleteArgs, BeforeChangeArgs, Collection, CollectionVersions, Config, Document, Error,
    FieldHookArgs, FieldHookOutput, Localization, Result, TypescriptConfig, checkbox, collapsible,
    field, group, number, point, relationship, row, tab, tabs, text, unnamed_tab, upload,
};

fn relation() -> Collection {
    Collection::new("relation")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| field("name").not_equals("restricted"))
        .update_access(|_| true)
        .field(text("name"))
        .versions(CollectionVersions::new().drafts(true))
}

fn dummy() -> Collection {
    Collection::new("dummy")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("name"))
        .versions(false)
}

fn users() -> Collection {
    Collection::new("users")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .auth(true)
        .versions(false)
}

fn point_collection() -> Collection {
    Collection::new("point")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(point("point"))
        .versions(false)
}

fn posts() -> Collection {
    Collection::new("posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(text("description"))
        .field(number("number"))
        .field(number("min").min(10))
        .field(relationship("relationField", "relation"))
        .field(relationship("relationToCustomID", "custom-ids"))
        .field(relationship("relationHasManyField", "relation").has_many(true))
        .field(relationship(
            "relationMultiRelationTo",
            ["relation", "dummy"],
        ))
        .field(relationship("relationMultiRelationToHasMany", ["relation", "dummy"]).has_many(true))
        .field(group("A1").field(text("A2").default_value("textInRowInGroup")))
        .field(
            group("B1").field(
                collapsible("Collapsible").field(text("B2").default_value("textInRowInGroup")),
            ),
        )
        .field(group("C1").field(text("C2Text")).field(row().field(
            collapsible("Collapsible2").field(
                group("C2").field(row().field(collapsible("Collapsible2").field(text("C3")))),
            ),
        )))
        .field(
            tabs().tab(
                tab("D1")
                    .field(
                        group("D2").field(row().field(collapsible("Collapsible2").field(
                            tabs().tab(unnamed_tab("Tab1").field(group("D3").field(
                                row().field(collapsible("Collapsible2").field(text("D4"))),
                            ))),
                        ))),
                    )
                    .label("Tab1"),
            ),
        )
        .versions(CollectionVersions::new().drafts(true))
}

fn custom_ids() -> Collection {
    Collection::new("custom-ids")
        .read_access(|_| true)
        .field(number("id"))
        .field(text("title"))
        .versions(false)
}

fn error_on_hooks() -> Collection {
    Collection::new("error-on-hooks")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(checkbox("errorBeforeChange"))
        .versions(false)
        .after_delete(error_on_hooks_after_delete)
        .before_change(error_on_hooks_before_change)
}

// Not ported yet: collections-graphql/config.ts:293
//
// ({ doc }) => {
//   if (doc?.errorAfterDelete) {
//     throw new Error('Error After Delete Thrown')
//   }
// }
fn error_on_hooks_after_delete(_: AfterDeleteArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("collections-graphql/config.ts:293"))
}

// Not ported yet: collections-graphql/config.ts:300
//
// ({ originalDoc }) => {
//   if (originalDoc?.errorBeforeChange) {
//     throw new Error('Error Before Change Thrown')
//   }
// }
fn error_on_hooks_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("collections-graphql/config.ts:300"))
}

fn payload_api_test_ones() -> Collection {
    Collection::new("payload-api-test-ones")
        .read_access(|_| true)
        .field(text("payloadAPI").after_read(payload_api_after_read))
        .versions(false)
}

// Not ported yet: collections-graphql/config.ts:319
//
// ({ req }) => req.payloadAPI
fn payload_api_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("collections-graphql/config.ts:319"))
}

fn payload_api_test_twos() -> Collection {
    Collection::new("payload-api-test-twos")
        .read_access(|_| true)
        .field(text("payloadAPI").after_read(payload_api_test_twos_payload_api_after_read))
        .field(relationship("relation", "payload-api-test-ones"))
        .versions(false)
}

// Not ported yet: collections-graphql/config.ts:335
//
// ({ req }) => req.payloadAPI
fn payload_api_test_twos_payload_api_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("collections-graphql/config.ts:335"))
}

fn content_type() -> Collection {
    Collection::new("content-type")
        .read_access(|_| true)
        .field(text("contentType").after_read(content_type_after_read))
        .versions(false)
}

// Not ported yet: collections-graphql/config.ts:356
//
// ({ req }) => req.headers?.get('content-type')
fn content_type_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("collections-graphql/config.ts:356"))
}

fn cyclical_relationship() -> Collection {
    Collection::new("cyclical-relationship")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title").localized())
        .field(relationship("relationToSelf", "cyclical-relationship"))
        .field(upload("media", "media"))
        .versions(CollectionVersions::new().drafts(true))
}

fn media() -> Collection {
    Collection::new("media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .upload(true)
        .versions(false)
}

fn sort() -> Collection {
    Collection::new("sort")
        .field(text("title"))
        .field(number("number"))
        .versions(false)
}

// Not ported yet: graphQL.queries, collections-graphql/config.ts:414
pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .collection(point_collection())
        .collection(posts())
        .collection(custom_ids())
        .collection(relation())
        .collection(dummy())
        .collection(error_on_hooks())
        .collection(payload_api_test_ones())
        .collection(payload_api_test_twos())
        .collection(content_type())
        .collection(cyclical_relationship())
        .collection(media())
        .collection(sort())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
