use cargohold::{
    Block, Collection, CollectionAdmin, Error, FieldAdmin, FieldHookArgs, FieldHookOutput, Result,
    blocks, code, document, json, rich_text, select, text,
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

// Not ported yet: lexical_custom_fields: editor (lexicalEditor), lexical/collections/RichText/index.ts:33
// Not ported yet: lexical: editor (lexicalEditor), lexical/collections/RichText/index.ts:115
pub fn rich_text_fields() -> Collection {
    Collection::new("rich-text-fields")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .read_access(|_| true)
        .field(text("title").required())
        .field(rich_text("lexicalCustomFields").required())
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
                .admin(
                    FieldAdmin::new().description("This rich text field uses the lexical editor."),
                )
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

fn text_block() -> Block {
    Block::new("textBlock").field(text("text"))
}
