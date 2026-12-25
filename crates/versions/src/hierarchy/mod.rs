mod delete;
mod parent;
mod paths;
mod tree;
mod types;

use cargohold_contracts::{Collection, Field, FieldKind, Id, Value};

pub use delete::{clear_references, delete_children};
pub use parent::check_parent;
pub use paths::{add_paths, select_paths};
pub use tree::{Ancestor, LoadTree, LoadedParent, Tree, ancestors, load_tree};
pub use types::{check_item, check_types};

struct Names<'a> {
    parent: &'a str,
    slug: Option<&'a str>,
    slug_path: &'a str,
    title: &'a str,
    title_path: &'a str,
    types: Option<&'a str>,
}

impl<'a> Names<'a> {
    fn of(collection: &'a Collection) -> Option<Self> {
        let hierarchy = collection.hierarchy.get()?;
        let types = hierarchy.collection_specific.get();
        let is_field = |name: &&str| title_field(&collection.fields, name).is_some();
        Some(Self {
            parent: hierarchy.parent_field_name.as_deref()?,
            slug: hierarchy.slug_field.as_deref().filter(is_field),
            slug_path: hierarchy.slug_path_field_name.as_deref()?,
            title: collection.admin.use_as_title.as_deref().unwrap_or("id"),
            title_path: hierarchy.title_path_field_name.as_deref()?,
            types: types.and_then(|types| types.field_name.as_deref()),
        })
    }
}

pub fn title_field<'a>(fields: &'a [Field], name: &str) -> Option<&'a Field> {
    fields.iter().find_map(|field| match &field.kind {
        FieldKind::Number(_) | FieldKind::Text(_) | FieldKind::Textarea(_) => {
            (field.name() == Some(name)).then_some(field)
        }
        FieldKind::Collapsible(_)
        | FieldKind::Group(_)
        | FieldKind::Row(_)
        | FieldKind::Tab(_)
        | FieldKind::Tabs(_)
            if field.name().is_none() =>
        {
            title_field(field.fields(), name)
        }
        _ => None,
    })
}

fn id_of(value: Option<&Value>) -> Option<Id> {
    match value? {
        Value::Object(document) => document.get("id").and_then(Id::from_value),
        value => Id::from_value(value),
    }
}
