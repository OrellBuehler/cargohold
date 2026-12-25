pub mod blocks;

use cargohold::{
    Block, Collection, CollectionAdmin, Error, Field, FieldAdmin, FieldHookArgs, FieldHookOutput,
    Result, blocks, code, document, json, rich_text,
    richtext::{blocks_feature, lexical, link_feature, tree_view_feature, upload_feature},
    select, text,
};

// Not ported yet:  of a package
//
// async({currentDepth,depth,draft,overrideAccess,req,showHiddenFields,siblingData})=>{const lexicalFieldData=siblingData[lexicalFieldName];if(!lexicalFieldData){return""}const htmlPopulateFn=await getPayloadPopulateFn({currentDepth:currentDepth??0,depth:depth??req.payload.config.defaultDepth,draft:draft??false,overrideAccess:overrideAccess??false,req,showHiddenFields:showHiddenFields??false});return await convertLexicalToHTMLAsync({converters,data:lexicalFieldData,populate:htmlPopulateFn})}
fn lexical_custom_fields_html_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(" of a package"))
}

// Not ported yet:  of a package
//
// ({siblingData})=>{delete siblingData[htmlFieldName];return null}
fn lexical_custom_fields_html_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(" of a package"))
}

pub fn rich_text_fields() -> Collection {
    Collection::new("rich-text-fields")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .read_access(|_| true)
        .field(text("title").required())
        .field(
            rich_text("lexicalCustomFields")
                .required()
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([
                        tree_view_feature(),
                        link_feature()
                            .fields(|args| {
                                let mut fields = args.default_fields;
                                fields.push(
                                    select("rel", ["noopener", "noreferrer", "nofollow"])
                                        .label("Rel Attribute")
                                        .has_many(true)
                                        .admin(FieldAdmin::new().description(
                                            "The rel attribute defines the relationship between a linked resource \
        and the current document. This is a custom link field.",
                                        ))
                                        .into(),
                                );
                                fields
                            })
                            .into(),
                        upload_feature()
                            .collection("uploads", rich_text_fields_fields())
                            .into(),
                        blocks_feature()
                            .block(blocks::text_block())
                            .block(blocks::upload_and_rich_text_block())
                            .block(blocks::select_field_block())
                            .block(blocks::relationship_block())
                            .into(),
                    ]);
                    features
                })),
        )
        .field(
            code("lexicalCustomFields_html")
                .admin(
                    FieldAdmin::new()
                        .editor_options(document! { "language": "html" })
                        .hidden(true),
                )
                .after_read(lexical_custom_fields_html_after_read)
                .before_change(lexical_custom_fields_html_before_change),
        )
        .field(
            rich_text("lexical")
                .admin(FieldAdmin::new().description("This rich text field uses the lexical editor."))
                .default_value(json!({
                    "root": {
                        "children": [
                            {
                                "children": [{ "text": "This is a paragraph.", "type": "text" }],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "type": "paragraph",
                                "version": 1,
                            },
                        ],
                        "direction": null,
                        "format": "",
                        "indent": 0,
                        "type": "root",
                        "version": 1,
                    },
                }))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(tree_view_feature());
                    features
                })),
        )
        .field(
            select(
                "selectHasMany",
                [
                    ("one", "Value One"),
                    ("two", "Value Two"),
                    ("three", "Value Three"),
                    ("four", "Value Four"),
                    ("five", "Value Five"),
                    ("six", "Value Six"),
                ],
            )
            .has_many(true)
            .admin(FieldAdmin::new().description(
                "This select field is rendered here to ensure its options dropdown \
        renders above the rich text toolbar.",
            )),
        )
        .field(blocks("blocks").block(text_block()))
        .versions(false)
}

fn rich_text_fields_fields() -> Vec<Field> {
    vec![rich_text("caption").editor(lexical()).into()]
}

fn text_block() -> Block {
    Block::new("textBlock").field(text("text"))
}
