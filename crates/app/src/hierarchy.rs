use cargohold_contracts::{
    Collection, CollectionAdmin, CollectionSpecific, Component, ComponentConfig, Document, Error,
    Field, FieldAdmin, FieldKind, Hierarchy, HierarchyAdmin, Label, Labels, Position,
    RelatedCollection, Relation, Result, SelectOption, Settings, SyncFunction, Toggle, Value,
    document, join, json, relationship, select, text,
};
use cargohold_fields::slugify;

use crate::{base_fields::translated, hierarchy_hooks as hooks, position_of};

const CONTENTS: &str = "_h_contents";
const SLUG_PATH: &str = "_h_slugPath";
const TITLE_PATH: &str = "_h_titlePath";
const HIDDEN_FIELD: &str = "@payloadcms/ui#NullField";

pub(crate) fn field_name(slug: &str) -> String {
    format!("_h_{slug}")
}

pub fn folder_field(folders: &str) -> Field {
    let mut field: Field = relationship(field_name(folders), folders)
        .index()
        .label("Folder")
        .admin(FieldAdmin::new().position(Position::Sidebar))
        .custom(header_button())
        .into();
    field.admin.components.field = Some(HIDDEN_FIELD.into());
    field
}

pub fn tag_field(tags: &str) -> Field {
    let mut field: Field = relationship(field_name(tags), tags)
        .has_many(true)
        .index()
        .label("Tags")
        .admin(FieldAdmin::new().position(Position::Sidebar))
        .into();
    field.admin.components.field = Some("@payloadcms/ui/rsc#HierarchyField".into());
    field
}

fn header_button() -> Document {
    document! { "hierarchy": { "injectHeaderButton": true } }
}

fn has_header_button(field: &Field) -> bool {
    field
        .custom
        .get("hierarchy")
        .and_then(|hierarchy| hierarchy.get("injectHeaderButton"))
        == Some(&true.into())
}

fn parent_field(name: &str, slug: &str, in_header: bool) -> Field {
    let mut field: Field = relationship(name, slug)
        .index()
        .label("Parent")
        .admin(FieldAdmin::new().position(Position::Sidebar))
        .into();
    if in_header {
        field.admin.components.field = Some(HIDDEN_FIELD.into());
        field.custom = header_button();
    }
    field
}

pub(crate) fn prepare(collection: &mut Collection) -> Result<()> {
    let folders = std::mem::take(&mut collection.folders);
    let tags = std::mem::take(&mut collection.tags);
    let count = [&folders, &tags, &collection.hierarchy]
        .iter()
        .filter(|option| option.is_enabled())
        .count();
    if count > 1 {
        return Err(Error::internal(format!(
            "Collection \"{}\": Only one of 'folders', 'tags', or 'hierarchy' can be specified",
            collection.slug
        )));
    }
    let (icon, labels) = match (&folders, &tags) {
        (Toggle::Enabled(_), _) => ("FolderIcon", Some(("Folder", "Folders"))),
        (_, Toggle::Enabled(_)) => ("TagIcon", Some(("Tag", "Tags"))),
        _ => ("DiagramIcon", None),
    };
    if count > 0 {
        let components = &mut collection.admin.components;
        if components.get("Icon").is_none_or(Value::is_null) {
            components.insert("Icon".into(), format!("@payloadcms/ui#{icon}").into());
        }
    }
    let is_folders = folders.is_enabled();
    let (Some((singular, plural)), Toggle::Enabled(mut hierarchy)) =
        (labels, if is_folders { folders } else { tags })
    else {
        return Ok(());
    };
    collection
        .labels
        .get_or_insert_with(|| Labels::new(singular, plural));
    hierarchy
        .parent_field_name
        .get_or_insert_with(|| field_name(&collection.slug));
    if is_folders {
        hierarchy.admin.use_header_button.get_or_insert(true);
        hierarchy.allow_has_many = Some(false);
    }
    if !is_folders || hierarchy.admin.inject_sidebar_tab != Some(false) {
        collection.admin.group.get_or_insert(Label::Hidden);
    }
    collection.hierarchy = hierarchy.into();
    Ok(())
}

pub(crate) fn sanitize(collection: &mut Collection) -> Result<()> {
    let Toggle::Enabled(hierarchy) = std::mem::take(&mut collection.hierarchy) else {
        return Ok(());
    };
    let slug = collection.slug.clone();
    let parent = hierarchy
        .parent_field_name
        .unwrap_or_else(|| field_name(&slug));
    let own = position_of(&collection.fields, &parent).map(|index| &collection.fields[index]);
    if let Some(own) = own {
        let problem = match &own.kind {
            FieldKind::Relationship(kind) if kind.relation_to != Relation::One(slug.clone()) => {
                format!("must use relationTo: \"{slug}\"")
            }
            FieldKind::Relationship(kind) if kind.has_many => {
                "must have hasMany set to false".into()
            }
            FieldKind::Relationship(_) if own.localized => {
                "cannot be localized. The parent relationship must be consistent across all locales."
                    .into()
            }
            FieldKind::Relationship(_) => String::new(),
            _ => "must be a relationship field".into(),
        };
        if !problem.is_empty() {
            return Err(Error::internal(format!(
                "Hierarchy parent field \"{parent}\" in collection \"{slug}\" {problem}"
            )));
        }
    } else {
        let in_header = hierarchy.admin.use_header_button.unwrap_or(true);
        let field = parent_field(&parent, &slug, in_header);
        collection.fields.insert(0, field);
    }

    let slug_path = hierarchy
        .slug_path_field_name
        .unwrap_or_else(|| SLUG_PATH.into());
    let title_path = hierarchy
        .title_path_field_name
        .unwrap_or_else(|| TITLE_PATH.into());
    let title = collection
        .admin
        .use_as_title
        .clone()
        .unwrap_or_else(|| "id".into());
    if title != "id" && title_field(&collection.fields, &title).is_none() {
        return Err(Error::internal(format!(
            "The hierarchy title field \"{title}\" was not found. It cannot be nested within named fields i.e. named groups, named tabs, etc."
        )));
    }
    for (name, label) in [(&slug_path, "Slug Path"), (&title_path, "Title Path")] {
        if position_of(&collection.fields, name).is_none() {
            collection.fields.push(
                text(name)
                    .index()
                    .label(label)
                    .virtual_field()
                    .admin(FieldAdmin::new().hidden(true).read_only(true))
                    .into(),
            );
        }
    }
    let searchable = &mut collection.admin.list_searchable_fields;
    if !searchable.contains(&title) {
        searchable.push(title.clone());
    }
    let specific = match hierarchy.collection_specific {
        Toggle::Enabled(specific) => Toggle::Enabled(CollectionSpecific {
            field_name: Some(
                specific
                    .field_name
                    .unwrap_or_else(|| "hierarchyType".into()),
            ),
        }),
        _ => Toggle::Disabled,
    };
    let slug_field = hierarchy.slug_field;
    let paths = [slug_path.clone(), title_path.clone()];
    let own = &mut collection.hooks;
    own.after_read.push(hooks::add_paths());
    own.before_change.push(hooks::check_parent(parent.clone()));
    own.before_delete
        .push(hooks::delete_children(parent.clone()));
    own.before_operation.push(hooks::select_paths(paths));
    if let Some(name) = specific
        .get()
        .and_then(|specific| specific.field_name.clone())
    {
        own.before_validate
            .push(hooks::check_types(parent.clone(), name));
    }
    collection.hierarchy = Toggle::Enabled(Hierarchy {
        admin: HierarchyAdmin {
            inject_sidebar_tab: Some(hierarchy.admin.inject_sidebar_tab.unwrap_or(true)),
            tree_limit: Some(hierarchy.admin.tree_limit.unwrap_or(100)),
            use_header_button: Some(hierarchy.admin.use_header_button.unwrap_or(false)),
        },
        allow_has_many: Some(hierarchy.allow_has_many.unwrap_or(true)),
        collection_specific: specific,
        parent_field_name: Some(parent),
        related_collections: Default::default(),
        slug_field,
        slugify: Some(
            hierarchy
                .slugify
                .unwrap_or_else(|| SyncFunction::new(|text: String| slugify(&text))),
        ),
        slug_path_field_name: Some(slug_path),
        title_path_field_name: Some(title_path),
    });
    Ok(())
}

pub(crate) fn title_field<'a>(fields: &'a [Field], name: &str) -> Option<&'a Field> {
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

pub(crate) fn resolve(settings: &mut Settings, collections: &mut [Collection]) {
    for index in 0..collections.len() {
        let Toggle::Enabled(mut hierarchy) = std::mem::take(&mut collections[index].hierarchy)
        else {
            continue;
        };
        let slug = collections[index].slug.clone();
        let parent = hierarchy.parent_field_name.clone().unwrap_or_default();
        let specific = hierarchy
            .collection_specific
            .get()
            .and_then(|specific| specific.field_name.clone());
        let own = position_of(&collections[index].fields, &parent);
        if own.is_some_and(|own| has_header_button(&collections[index].fields[own])) {
            add_button(&mut collections[index].admin, &slug, &parent);
        }
        for collection in collections.iter_mut().filter(|one| one.slug != slug) {
            let Some(field) = related_field(collection, &slug) else {
                continue;
            };
            field.base.name = Some(parent.clone());
            if specific.is_some() {
                hooks::check_item(field);
            }
            let in_header = has_header_button(field);
            let is_hidden = field
                .admin
                .components
                .field
                .as_ref()
                .and_then(Component::reference)
                .is_some_and(|reference| reference == HIDDEN_FIELD);
            let related = RelatedCollection {
                field_name: parent.clone(),
                has_many: field.has_many(),
                uses_header_picker: in_header && is_hidden,
            };
            if in_header {
                add_button(&mut collection.admin, &slug, &parent);
            }
            hierarchy
                .related_collections
                .insert(collection.slug.clone(), related);
        }
        let related: Vec<String> = hierarchy.related_collections.keys().cloned().collect();
        if let Some(name) = specific {
            let field = type_field(collections, &related, &name, &parent);
            let fields = &mut collections[index].fields;
            match position_of(fields, &name) {
                Some(own) => fields[own] = field,
                None => fields.push(field),
            }
        }
        if !related.is_empty() {
            if position_of(&collections[index].fields, CONTENTS).is_none() {
                let field = contents_field(collections, &slug, &related, &parent);
                collections[index].fields.push(field);
            }
            let names = hierarchy
                .related_collections
                .iter()
                .map(|(slug, related)| (slug.clone(), related.field_name.clone()))
                .collect();
            let own = &mut collections[index].hooks;
            own.after_delete.push(hooks::clear_references(names));
        }
        if hierarchy.admin.inject_sidebar_tab != Some(false) {
            add_sidebar_tab(settings, &collections[index]);
            collections[index].admin.group.get_or_insert(Label::Hidden);
        }
        collections[index].hierarchy = hierarchy.into();
    }
}

fn related_field<'a>(collection: &'a mut Collection, hierarchy: &str) -> Option<&'a mut Field> {
    let index = position_of(&collection.fields, &field_name(hierarchy))?;
    let field = &mut collection.fields[index];
    let is_related = matches!(&field.kind, FieldKind::Relationship(kind) if kind.relation_to == Relation::One(hierarchy.into()));
    is_related.then_some(field)
}

fn type_field(collections: &[Collection], related: &[String], name: &str, parent: &str) -> Field {
    let options: Vec<SelectOption> = related
        .iter()
        .map(|slug| SelectOption::Labeled {
            label: plural_label(collections, slug),
            value: slug.clone(),
        })
        .collect();
    let mut field: Field = select(name, options.clone())
        .has_many(true)
        .label(translated("general:allowedTypes"))
        .admin(FieldAdmin::new().position(Position::Sidebar))
        .into();
    field.admin.components.field = Some(
        ComponentConfig {
            path: "@payloadcms/ui/rsc#HierarchyTypeFieldServer".into(),
            server_props: Some(document! {
                "collectionOptions": options,
                "parentFieldName": parent,
            }),
            ..ComponentConfig::default()
        }
        .into(),
    );
    field
}

fn plural_label(collections: &[Collection], slug: &str) -> Label {
    collections
        .iter()
        .find(|collection| collection.slug == slug)
        .and_then(|collection| collection.labels.as_ref())
        .map_or_else(|| slug.into(), |labels| labels.plural.clone())
}

fn contents_field(
    collections: &[Collection],
    slug: &str,
    related: &[String],
    parent: &str,
) -> Field {
    let mut slugs = vec![slug.to_owned()];
    slugs.extend_from_slice(related);
    let mut titles = Vec::new();
    for collection in collections.iter().filter(|one| slugs.contains(&one.slug)) {
        let title = collection.admin.use_as_title.as_deref().unwrap_or("id");
        if !titles.contains(&title.to_owned()) {
            titles.push(title.to_owned());
        }
    }
    join(CONTENTS, slugs, parent)
        .has_many(true)
        .max_depth(1)
        .label(translated("general:documents"))
        .admin(FieldAdmin::new().default_columns(titles))
        .into()
}

fn add_button(admin: &mut CollectionAdmin, hierarchy: &str, parent: &str) {
    const PATH: &str = "@payloadcms/ui/rsc#HierarchyButton";
    let edit = admin
        .components
        .entry("edit")
        .or_insert_with(|| Document::new().into());
    let Value::Object(edit) = edit else {
        return;
    };
    let existing = edit
        .entry("BeforeDocumentMeta")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Value::Array(existing) = existing else {
        return;
    };
    let is_button = |component: &Value| {
        component.as_str() == Some(PATH)
            || component.get("path").and_then(Value::as_str) == Some(PATH)
    };
    if !existing.iter().any(is_button) {
        existing.insert(
            0,
            json!({
                "path": PATH,
                "serverProps": {
                    "fieldName": parent,
                    "hierarchyCollectionSlug": hierarchy,
                    "parentFieldName": parent,
                },
            }),
        );
    }
}

fn add_sidebar_tab(settings: &mut Settings, collection: &Collection) {
    let tab_slug = format!("hierarchy-{}", collection.slug);
    let mut level = &mut settings.admin.components;
    for name in ["sidebar", "tabs"] {
        let Value::Object(next) = level.entry(name).or_insert_with(|| Document::new().into())
        else {
            return;
        };
        level = next;
    }
    let Value::Array(items) = level
        .entry("items")
        .or_insert_with(|| Value::Array(Vec::new()))
    else {
        return;
    };
    let is_same = |tab: &Value| tab.get("slug").and_then(Value::as_str) == Some(&tab_slug);
    if items.iter().any(is_same) {
        return;
    }
    let label = collection.labels.as_ref().map_or_else(
        || collection.slug.as_str().into(),
        |labels| labels.plural.clone(),
    );
    items.push(json!({
        "slug": tab_slug,
        "components": {
            "Content": {
                "clientProps": { "hierarchyCollectionSlug": collection.slug },
                "path": "@payloadcms/ui/rsc#HierarchySidebarTabServer",
            },
            "Icon": {
                "clientProps": { "collectionSlug": collection.slug, "placement": "sidebar-tab" },
                "path": "@payloadcms/ui#CollectionIcon",
            },
        },
        "label": label,
    }));
}
