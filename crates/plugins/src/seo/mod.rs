mod endpoints;
mod fields;

use std::sync::Arc;

use cargohold_contracts::{
    BlockRef, Collection, Component, Config, Document, EntityConfig, Field, FieldKind, Label,
    Plugin, Req, Toggle, Value, group, tabs, unnamed_tab,
};

pub use fields::{
    meta_description_field, meta_image_field, meta_title_field, overview_field, preview_field,
};

use crate::{options::options, translations::add_translations};

options! {
    pub struct SeoOptions {
        collections: Vec<String>,
        fields: fn(Vec<Field>) -> Vec<Field>,
        generate_description: async fn(GenerateArgs) -> String,
        generate_image: async fn(GenerateArgs) -> Value,
        generate_title: async fn(GenerateArgs) -> String,
        globals: Vec<String>,
        interface_name: Option<String>,
        tabbed_ui: bool,
        uploads_collection: Option<String>,
    }
}

#[derive(Clone, Debug)]
pub struct GenerateArgs {
    pub req: Req,
    pub doc: Document,
    pub locale: Option<String>,
    pub entity: EntityConfig,
    pub data: Document,
}

pub fn seo_plugin(options: SeoOptions) -> Plugin {
    let options = Arc::new(options);
    Plugin::new(move |mut config: Config| {
        let generating = config.collections.iter().filter(|collection| {
            options.collections.contains(&collection.slug)
                || can_generate(&config, &collection.fields, &mut Vec::new())
        });
        let generating = generating.map(|one| one.slug.clone()).collect();
        for collection in &mut config.collections {
            if options.collections.contains(&collection.slug) {
                add_to_collection(collection, &options);
            }
        }
        for global in &mut config.globals {
            if options.globals.contains(&global.slug) {
                let label = global.label.clone();
                add_fields(&mut global.fields, label, meta(&options), &options);
            }
        }
        add_translations(&mut config, include_str!("../../translations/seo.json"));
        let endpoints = endpoints::endpoints(options.clone(), generating);
        config.settings.endpoints.extend(endpoints);
        config
    })
    .slug("@payloadcms/plugin-seo")
}

fn meta(options: &SeoOptions) -> Field {
    let mut fields: Vec<Field> = vec![
        overview_field(Document::new()).into(),
        meta_title_field(options.generate_title.is_some()).into(),
        meta_description_field(options.generate_description.is_some()).into(),
    ];
    if let Some(uploads) = &options.uploads_collection {
        fields.push(meta_image_field(uploads, options.generate_image.is_some()).into());
    }
    fields.push(preview_field(Document::new()).into());
    let mut field = group("meta").label("SEO").fields(match &options.fields {
        Some(change) => change.call(fields),
        None => fields,
    });
    field.kind.interface_name = options.interface_name.clone();
    field.into()
}

fn add_to_collection(collection: &mut Collection, options: &SeoOptions) {
    let has_login = matches!(&collection.auth, Toggle::Enabled(auth) if !auth.disable_local_strategy.is_enabled());
    let fields = &mut collection.fields;
    let email = fields
        .iter()
        .position(|field| field.name() == Some("email"))
        .filter(|_| has_login && options.tabbed_ui)
        .map(|index| fields[index].clone());
    if let Some(email) = email {
        if let [_] = fields.as_slice() {
            fields.push(tabs().tab(unnamed_tab("SEO").field(meta(options))).into());
            return;
        }
        if !matches!(fields[0].kind, FieldKind::Tabs(_)) {
            fields.retain(|field| field.name().is_some_and(|name| name != "email"));
        }
        let label = collection.labels.as_ref().map(|one| one.singular.clone());
        add_fields(fields, label, meta(options), options);
        fields.insert(0, email);
        return;
    }
    let label = collection.labels.as_ref().map(|one| one.singular.clone());
    add_fields(fields, label, meta(options), options);
}

fn add_fields(fields: &mut Vec<Field>, label: Option<Label>, meta: Field, options: &SeoOptions) {
    if !options.tabbed_ui {
        fields.push(meta);
        return;
    }
    let meta = unnamed_tab("SEO").field(meta).into();
    if let Some(first) = fields.first_mut()
        && let FieldKind::Tabs(kind) = &mut first.kind
    {
        kind.tabs.push(meta);
        return;
    }
    let content = unnamed_tab(label.unwrap_or_else(|| "Content".into()));
    let content = content.fields(std::mem::take(fields));
    fields.push(tabs().tab(content).tab(meta).into());
}

fn can_generate<'a>(config: &'a Config, fields: &'a [Field], seen: &mut Vec<&'a str>) -> bool {
    fields.iter().any(|field| {
        let has_function = match &field.admin.components.field {
            Some(Component::WithProps(component)) => {
                let prop = match component.path.as_str() {
                    fields::DESCRIPTION => "hasGenerateDescriptionFn",
                    fields::IMAGE => "hasGenerateImageFn",
                    fields::TITLE => "hasGenerateTitleFn",
                    _ => "",
                };
                let props = component.client_props.as_ref();
                props.and_then(|props| props.get(prop)) == Some(&Value::Bool(true))
            }
            _ => false,
        };
        let blocks = match &field.kind {
            FieldKind::Blocks(kind) => kind.blocks.as_slice(),
            _ => &[],
        };
        has_function
            || can_generate(config, field.fields(), seen)
            || blocks.iter().any(|block| match block {
                BlockRef::Block(block) => can_generate(config, &block.fields, seen),
                BlockRef::Slug(slug) if seen.contains(&slug.as_str()) => false,
                BlockRef::Slug(slug) => {
                    seen.push(slug);
                    let block = config.blocks.iter().find(|block| block.slug == *slug);
                    block.is_some_and(|block| can_generate(config, &block.fields, seen))
                }
            })
    })
}
