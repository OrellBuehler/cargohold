use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, FieldAdmin, Labels, Position, UrlArgs,
    document, group,
    js::{Js, Prop},
    plugins::seo::{
        meta_description_field, meta_image_field, meta_title_field, overview_field, preview_field,
    },
    tab, tabs, text, unnamed_tab,
};

pub fn pages_with_imported_fields() -> Collection {
    Collection::new("pagesWithImportedFields")
        .labels(Labels::new(
            "Page with imported fields",
            "Pages with imported fields",
        ))
        .frontend_url(|args: UrlArgs| {
            Some(format!(
                "/{}/{}",
                args.req.locale.to_text(),
                args.data.prop("slug").defined_or("").to_text()
            ))
        })
        .admin(CollectionAdmin::new().use_as_title("title"))
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").label("Title").required())
        .field(overview_field(document! {
            "titlePath": "metaAndSEO.title",
            "descriptionPath": "metaAndSEO.innerMeta.description",
            "imagePath": "metaAndSEO.innerMedia.image",
        }))
        .field(
            tabs()
                .tab(
                    unnamed_tab("General")
                        .field(text("excerpt").label("Excerpt"))
                        .field(
                            text("slug")
                                .required()
                                .admin(FieldAdmin::new().position(Position::Sidebar)),
                        ),
                )
                .tab(
                    tab("metaAndSEO")
                        .label("Meta")
                        .field(meta_title_field(true).required())
                        .field(preview_field(document! {
                            "titlePath": "metaAndSEO.title",
                            "descriptionPath": "metaAndSEO.innerMeta.description",
                        }))
                        .field(group("innerMeta").field(meta_description_field(true)))
                        .field(group("innerMedia").field(meta_image_field("media", true))),
                ),
        )
}
