use cargohold_contracts::{
    CollectionPermissions, Document, DocumentPermission, EntityConfig, GlobalPermission, Id,
    Permitted, Req, Result, SanitizedCollection, SanitizedGlobal, now_iso,
};
use tracing::error;

use crate::entity::has_drafts;

#[derive(Default)]
pub(crate) struct DocumentPermissions {
    pub(crate) document: Option<CollectionPermissions>,
    pub(crate) can_delete: bool,
    pub(crate) can_publish: bool,
    pub(crate) can_save: bool,
    pub(crate) can_trash: bool,
}

pub(crate) fn is_permitted(permitted: &Permitted) -> bool {
    *permitted != Permitted::No
}

fn with_status(data: &Document, status: &str) -> Document {
    let mut data = data.clone();
    data.insert("_status".into(), status.into());
    data
}

async fn of_collection(
    req: &Req,
    entity: &EntityConfig,
    collection: &SanitizedCollection,
    id: Option<&Id>,
    data: &Document,
) -> Result<DocumentPermissions> {
    let ask = |data: Document| {
        let mut args = DocumentPermission::new(collection.slug.as_str()).data(data);
        args.id = id.cloned();
        req.cms
            .operations
            .auth
            .document_permissions(req.clone(), args)
    };
    let document = ask(with_status(data, "draft")).await?;
    let mut permissions = DocumentPermissions {
        can_delete: is_permitted(&document.delete),
        ..DocumentPermissions::default()
    };
    if has_drafts(entity) {
        let published = ask(with_status(data, "published")).await?;
        permissions.can_publish = is_permitted(&published.update);
    }
    if collection.trash {
        let mut data = data.clone();
        data.shift_remove("deletedAt");
        permissions.can_delete = is_permitted(&ask(data.clone()).await?.delete);
        data.insert("deletedAt".into(), now_iso().into());
        permissions.can_trash = is_permitted(&ask(data).await?.delete);
    }
    permissions.document = Some(document);
    Ok(permissions)
}

async fn of_global(
    req: &Req,
    entity: &EntityConfig,
    global: &SanitizedGlobal,
    data: &Document,
) -> Result<DocumentPermissions> {
    let ask = |status: &str| {
        let args = GlobalPermission::new(global.slug.as_str()).data(with_status(data, status));
        req.cms
            .operations
            .auth
            .global_permissions(req.clone(), args)
    };
    let document = ask("draft").await?;
    let mut permissions = DocumentPermissions::default();
    if has_drafts(entity) {
        permissions.can_publish = is_permitted(&ask("published").await?.update);
    }
    permissions.document = Some(CollectionPermissions {
        read: document.read,
        read_versions: document.read_versions,
        update: document.update,
        validate: document.validate,
        fields: document.fields,
        ..CollectionPermissions::default()
    });
    Ok(permissions)
}

pub(crate) async fn permissions(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
    data: Option<&Document>,
) -> DocumentPermissions {
    let empty = Document::new();
    let data = data.unwrap_or(&empty);
    let found = match entity {
        EntityConfig::Collection(collection) => {
            of_collection(req, entity, collection, id, data).await
        }
        EntityConfig::Global(global) => of_global(req, entity, global, data).await,
    };
    let mut permissions = found.unwrap_or_else(|error| {
        error!("the permissions of a document could not be read: {error}");
        DocumentPermissions::default()
    });
    let is_new = matches!(entity, EntityConfig::Collection(_)) && id.is_none();
    permissions.can_save = permissions.document.as_ref().is_some_and(|document| {
        is_permitted(if is_new {
            &document.create
        } else {
            &document.update
        })
    });
    permissions
}
