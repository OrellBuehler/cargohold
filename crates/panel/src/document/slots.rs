use cargohold_contracts::{
    Component, Document, DocumentPermission, EntityConfig, Id, Label, Node, Permissions, Req,
    Value, json,
};
use cargohold_fields::js::is_truthy;
use tracing::error;

use crate::{
    client_config::static_label,
    component::{self, Props, ui},
    document::permissions::is_permitted,
    entity::{collection, components, has_drafts},
    preview::is_preview_enabled,
};

const INSTRUCTIONS: &str = "payload-llm-instructions";
const INSTRUCTIONS_ITEM: &str = "@payloadcms/ui#LLMInstructionsMenuItem";

pub(crate) async fn menu_items(
    req: &Req,
    entity: &EntityConfig,
    items: Option<&Value>,
    permissions: &Permissions,
) -> Vec<Component> {
    let is_instructions = |item: &Component| match item {
        Component::Path(path) => path == INSTRUCTIONS_ITEM,
        _ => false,
    };
    let mut items = component::list(items);
    if !items.iter().any(is_instructions) {
        return items;
    }
    let (kind, flags) = match entity {
        EntityConfig::Collection(collection) => {
            let permissions = permissions.collections.get(&collection.slug);
            let flags = permissions.map(|permissions| (&permissions.read, &permissions.update));
            ("collection", flags)
        }
        EntityConfig::Global(global) => {
            let permissions = permissions.globals.get(&global.slug);
            let flags = permissions.map(|permissions| (&permissions.read, &permissions.update));
            ("global", flags)
        }
    };
    let can_use = flags.is_some_and(|(read, update)| is_permitted(read) && is_permitted(update));
    let mut can_edit = false;
    if can_use && req.cms.config.collection(INSTRUCTIONS).is_some() {
        let id = Id::from(format!("{kind}-{}", entity.slug()));
        let args = DocumentPermission::new(INSTRUCTIONS).id(id);
        let auth = &req.cms.operations.auth;
        match auth.document_permissions(req.clone(), args).await {
            Ok(found) => can_edit = is_permitted(&found.read) && is_permitted(&found.update),
            Err(error) => error!("the instructions' permissions could not be read: {error}"),
        }
    }
    items.retain(|item| can_edit || !is_instructions(item));
    items
}

fn file_preview<'a>(config: &'a Value, mime_type: &str) -> Option<&'a Value> {
    let Some(by_type) = config.as_object().filter(|map| !map.contains_key("path")) else {
        return Some(config);
    };
    let category = mime_type.split('/').next().unwrap_or_default();
    by_type
        .get(mime_type)
        .or_else(|| by_type.get(&format!("{category}/*")))
        .or_else(|| by_type.get("*"))
}

pub(crate) async fn slots(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
    doc: Option<&Document>,
    can_save: bool,
    permissions: &Permissions,
) -> Props {
    let own = components(entity);
    let edit = |key: &str| own.get("edit").and_then(|edit| edit.get(key));
    let none = Props::new();
    let mut slots = Props::new();
    let mut set = |name: &str, node: Node| {
        if !component::is_empty(&node) {
            slots.insert(name.into(), node);
        }
    };
    set(
        "BeforeDocumentControls",
        component::render(edit("beforeDocumentControls"), &none),
    );
    set(
        "BeforeDocumentMeta",
        component::render(edit("BeforeDocumentMeta"), &none),
    );
    let items = menu_items(req, entity, edit("editMenuItems"), permissions).await;
    set("EditMenuItems", component::nodes(&items, &none));
    if is_preview_enabled(entity) {
        set(
            "PreviewButton",
            component::render(edit("PreviewButton"), &none),
        );
    }
    let live_preview = own
        .get("views")
        .and_then(|views| views.get("edit")?.get("livePreview")?.get("Component"));
    set("LivePreview", component::render(live_preview, &none));

    let description = match entity {
        EntityConfig::Collection(collection) => collection.admin.description.as_ref(),
        EntityConfig::Global(global) => global.admin.description.as_ref(),
    };
    let description = description.map(|label: &Label| static_label(label, &req.i18n));
    let description = description.filter(|text| is_truthy(Some(text)));
    let props = component::props([
        (
            "collectionSlug",
            json!(collection(entity).map(|collection| &collection.slug)).into(),
        ),
        ("description", json!(description).into()),
    ]);
    let standard = ui("ViewDescription").props(props.clone()).into();
    match own.get("Description").and_then(component::parse) {
        Some(custom) => set("Description", component::node_or(&custom, &props, standard)),
        None if description.is_some() => set("Description", standard),
        None => {}
    }

    let buttons: &[&str] = match (has_drafts(entity), can_save) {
        (true, true) => &[
            "Status",
            "PublishButton",
            "UnpublishButton",
            "SaveDraftButton",
        ],
        (true, false) => &["Status"],
        (false, true) => &["SaveButton"],
        (false, false) => &[],
    };
    for name in buttons {
        set(name, component::render(edit(name), &none));
    }

    let upload = collection(entity).and_then(|collection| collection.upload.get());
    if let Some(upload) = upload {
        let own = |key: &str| upload.admin.get("components").and_then(|own| own.get(key));
        set("Upload", component::render(edit("Upload"), &none));
        set("UploadControls", component::render(own("controls"), &none));
        if id.is_some() {
            let actions = component::render(own("toolbarActions"), &none);
            set("UploadToolbarActions", actions);
        }
        let value = |key: &str| {
            doc.and_then(|doc| doc.get(key))
                .cloned()
                .unwrap_or_default()
        };
        let mime_type = value("mimeType");
        let mime_type = mime_type.as_str().unwrap_or_default();
        if let Some(preview) = own("filePreview").and_then(|config| file_preview(config, mime_type))
        {
            let props = component::props([
                ("filename", value("filename").into()),
                ("filesize", value("filesize").into()),
                ("fileSrc", value("url").into()),
                ("height", value("height").into()),
                ("mimeType", mime_type.into()),
                ("width", value("width").into()),
            ]);
            set(
                "UploadFilePreview",
                component::render(Some(preview), &props),
            );
        }
    }
    slots
}
