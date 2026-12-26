mod breadcrumbs;
mod fields;
mod hooks;
mod parents;

use std::sync::Arc;

use cargohold_contracts::{
    AfterChangeArgs, BeforeChangeArgs, Collection, Config, Document, Field, FieldKind, Function,
    Plugin, Req, SanitizedCollection, Value,
};

pub use fields::{breadcrumbs_field, parent_field};
pub use parents::parents;

use crate::options::options;

options! {
    pub struct NestedDocsOptions {
        breadcrumbs_field_slug: Option<String>,
        collections: Vec<String>,
        generate_label: fn(BreadcrumbArgs) -> Option<String>,
        generate_url: fn(BreadcrumbArgs) -> Option<String>,
        override_access: bool,
        parent_field_slug: Option<String>,
    }
}

impl NestedDocsOptions {
    fn breadcrumbs_field(&self) -> &str {
        self.breadcrumbs_field_slug
            .as_deref()
            .unwrap_or("breadcrumbs")
    }

    fn parent_field(&self) -> &str {
        self.parent_field_slug.as_deref().unwrap_or("parent")
    }
}

#[derive(Clone, Debug)]
pub struct BreadcrumbArgs {
    pub docs: Vec<Document>,
    pub doc: Document,
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

pub fn nested_docs_plugin(options: NestedDocsOptions) -> Plugin {
    let options = Arc::new(options);
    Plugin::new(move |mut config: Config| {
        for collection in &mut config.collections {
            if options.collections.contains(&collection.slug) {
                extend(collection, &options);
            }
        }
        config
    })
    .slug("@payloadcms/plugin-nested-docs")
}

fn extend(collection: &mut Collection, options: &Arc<NestedDocsOptions>) {
    let find = |fields: &[Field], name: &str| {
        let mut names = fields.iter().map(Field::name);
        names.position(|own| own == Some(name))
    };
    let filter = || fields::parent_filter(options.parent_field());
    let breadcrumbs = find(&collection.fields, options.breadcrumbs_field());
    match find(&collection.fields, options.parent_field()) {
        Some(index) => {
            let field = &mut collection.fields[index];
            if let FieldKind::Relationship(kind) = &mut field.kind
                && kind.filter_options.is_none()
            {
                kind.filter_options = Some(filter());
            }
        }
        None if options.parent_field_slug.is_none() => {
            let field = parent_field("parent", &collection.slug).filter_options(filter());
            collection.fields.push(field.into());
        }
        None => {}
    }
    if breadcrumbs.is_none() && options.breadcrumbs_field_slug.is_none() {
        let field = breadcrumbs_field("breadcrumbs", &collection.slug);
        collection.fields.push(field.into());
    }

    let own = options.clone();
    let resave_children = Function::new(move |args: AfterChangeArgs| {
        let options = own.clone();
        async move { hooks::resave_children(&options, args).await }
    });
    let own = options.clone();
    let resave_self = Function::new(move |args: AfterChangeArgs| {
        let options = own.clone();
        async move { hooks::resave_self(&options, args).await }
    });
    let own = options.clone();
    let populate = Function::new(move |args: BeforeChangeArgs| {
        let options = own.clone();
        async move { hooks::populate(&options, args).await }
    });
    let hooks = &mut collection.hooks;
    hooks
        .after_change
        .splice(0..0, [resave_children, resave_self]);
    hooks.before_change.insert(0, populate);
}

fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

fn has_status(doc: &Document, status: &str) -> bool {
    doc.get("_status").and_then(Value::as_str) == Some(status)
}
