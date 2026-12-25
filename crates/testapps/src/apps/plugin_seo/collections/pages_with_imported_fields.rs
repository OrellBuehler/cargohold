use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Component, Field, FieldAdmin, FieldComponents,
    Labels, Position, UrlArgs, document, group,
    js::{Js, Prop},
    tab, tabs, text, textarea, ui, unnamed_tab, upload,
};

fn tabs_field() -> Field {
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
                .field(
                    text("title")
                        .admin(FieldAdmin::new().components(FieldComponents {
                            field: Some(Component::with_props(
                                "@payloadcms/plugin-seo/client#MetaTitleComponent",
                                document! { "hasGenerateTitleFn": true },
                            )),
                            ..FieldComponents::default()
                        }))
                        .localized()
                        .required(),
                )
                .field(
                    ui("preview")
                        .admin(FieldAdmin::new().components(FieldComponents {
                            field: Some(Component::with_props(
                                "@payloadcms/plugin-seo/client#PreviewComponent",
                                document! {
                                    "descriptionPath": "metaAndSEO.innerMeta.description",
                                    "titlePath": "metaAndSEO.title",
                                },
                            )),
                            ..FieldComponents::default()
                        }))
                        .label("Preview"),
                )
                .field(
                    group("innerMeta").field(
                        textarea("description")
                            .admin(FieldAdmin::new().components(FieldComponents {
                                field: Some(Component::with_props(
                                    "@payloadcms/plugin-seo/client#MetaDescriptionComponent",
                                    document! { "hasGenerateDescriptionFn": true },
                                )),
                                ..FieldComponents::default()
                            }))
                            .localized(),
                    ),
                )
                .field(
                    group("innerMedia").field(
                        upload("image", "media")
                            .admin(
                                FieldAdmin::new()
                                    .components(FieldComponents {
                                        field: Some(Component::with_props(
                                            "@payloadcms/plugin-seo/client#MetaImageComponent",
                                            document! { "hasGenerateImageFn": true },
                                        )),
                                        ..FieldComponents::default()
                                    })
                                    .description(
                                        "Maximum upload file size: 12MB. Recommended file size for images \
        is <500KB.",
                                    ),
                            )
                            .label("Meta Image")
                            .localized(),
                    ),
                ),
        )
        .into()
}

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
        .field(
            ui("overview")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/plugin-seo/client#OverviewComponent",
                        document! {
                            "descriptionPath": "metaAndSEO.innerMeta.description",
                            "imagePath": "metaAndSEO.innerMedia.image",
                            "titlePath": "metaAndSEO.title",
                        },
                    )),
                    ..FieldComponents::default()
                }))
                .label("Overview"),
        )
        .field(tabs_field())
}
