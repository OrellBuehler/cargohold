use cargohold_contracts::{
    Component, Document, FieldAdmin, FieldBuilder, FieldComponents, TextField, TextareaField,
    UiField, UploadField, document, text, textarea, ui, upload,
};

pub(super) const DESCRIPTION: &str = "@payloadcms/plugin-seo/client#MetaDescriptionComponent";
pub(super) const IMAGE: &str = "@payloadcms/plugin-seo/client#MetaImageComponent";
pub(super) const TITLE: &str = "@payloadcms/plugin-seo/client#MetaTitleComponent";

fn component(path: &str, props: Document) -> FieldAdmin {
    FieldAdmin::new().components(FieldComponents {
        field: Some(Component::with_props(path, props)),
        ..FieldComponents::default()
    })
}

pub fn meta_title_field(has_generate_fn: bool) -> FieldBuilder<TextField> {
    text("title")
        .admin(component(
            TITLE,
            document! { "hasGenerateTitleFn": has_generate_fn },
        ))
        .localized()
}

pub fn meta_description_field(has_generate_fn: bool) -> FieldBuilder<TextareaField> {
    textarea("description")
        .admin(component(
            DESCRIPTION,
            document! { "hasGenerateDescriptionFn": has_generate_fn },
        ))
        .localized()
}

pub fn meta_image_field(relation_to: &str, has_generate_fn: bool) -> FieldBuilder<UploadField> {
    let admin = component(IMAGE, document! { "hasGenerateImageFn": has_generate_fn });
    upload("image", relation_to)
        .admin(admin.description(
            "Maximum upload file size: 12MB. Recommended file size for images is <500KB.",
        ))
        .label("Meta Image")
        .localized()
}

pub fn overview_field(props: Document) -> FieldBuilder<UiField> {
    ui("overview")
        .admin(component(
            "@payloadcms/plugin-seo/client#OverviewComponent",
            props,
        ))
        .label("Overview")
}

pub fn preview_field(props: Document) -> FieldBuilder<UiField> {
    ui("preview")
        .admin(component(
            "@payloadcms/plugin-seo/client#PreviewComponent",
            props,
        ))
        .label("Preview")
}
