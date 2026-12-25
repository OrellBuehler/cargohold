use cargohold::{
    AfterDeleteArgs, BeforeChangeArgs, Collection, CollectionVersions, Config, Document, Error,
    FieldHookArgs, GraphqlConfig, GraphqlOperation, Localization, Result, TypescriptConfig, Value,
    checkbox, collapsible, field, group,
    js::{Header, Js, Prop},
    number, point, relationship, row, tab, tabs, text, unnamed_tab, upload,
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

fn error_on_hooks_after_delete(args: AfterDeleteArgs) -> Result<Option<Document>> {
    if args.doc.prop("errorAfterDelete").is_truthy() {
        return Err(Error::internal("Error After Delete Thrown").with_name("Error"));
    }
    Ok(None)
}

fn error_on_hooks_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.original_doc.prop("errorBeforeChange").is_truthy() {
        return Err(Error::internal("Error Before Change Thrown").with_name("Error"));
    }
    Ok(None)
}

fn payload_api_test_ones() -> Collection {
    Collection::new("payload-api-test-ones")
        .read_access(|_| true)
        .field(text("payloadAPI").after_read(|args: FieldHookArgs| args.req.api.to_json()))
        .versions(false)
}

fn payload_api_test_twos() -> Collection {
    Collection::new("payload-api-test-twos")
        .read_access(|_| true)
        .field(text("payloadAPI").after_read(|args: FieldHookArgs| args.req.api.to_json()))
        .field(relationship("relation", "payload-api-test-ones"))
        .versions(false)
}

fn content_type() -> Collection {
    Collection::new("content-type")
        .read_access(|_| true)
        .field(
            text("contentType").after_read(|args: FieldHookArgs| {
                args.req.headers.header("content-type").to_json()
            }),
        )
        .versions(false)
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

fn query_with_internal_error() -> GraphqlOperation {
    GraphqlOperation::new("QueryWithInternalError", "QueryWithInternalError").resolve(|_| {
        let message = "Lost connection to the Pentagon. Secret data: ******";
        Err::<Value, _>(Error::internal(message).with_name("Error"))
    })
}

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
        .graphql(
            GraphqlConfig::new()
                .type_definitions("type QueryWithInternalError { text: String }")
                .queries([query_with_internal_error()]),
        )
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
