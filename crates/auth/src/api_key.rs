use std::sync::Arc;

use cargohold_contracts::{
    AccessArgs, Document, DocumentExt, DocumentRef, EntityConfig, Error, FieldAccessArgs, FindById,
    Id, Req, Result, Select, db::FindOne, execute_access,
};

use crate::{
    base_access::can_access_admin,
    keyring::Keyring,
    user::{Collection, by_id, context},
};

pub(crate) const MASKED: &str = "••••";
const SAFE_LENGTH: usize = 24;

pub(crate) fn last_four(api_key: &str) -> String {
    let units: Vec<u16> = api_key.encode_utf16().collect();
    if units.len() < SAFE_LENGTH {
        return MASKED.into();
    }
    String::from_utf16_lossy(&units[units.len() - 4..])
}

pub(crate) async fn find_api_key(
    req: &Req,
    collection: &Collection,
    id: Id,
) -> Result<Option<String>> {
    let forbidden = || Error::forbidden(&req.i18n);
    if req.user.is_none() {
        return Err(forbidden());
    }
    can_access_admin(req).await?;
    let slug = collection.slug.as_str();
    let find = FindById {
        depth: Some(0),
        disable_errors: true,
        ..FindById::new(slug, id.clone())
    };
    let read = &req.cms.operations.read;
    let Some(user) = read.find_by_id(req.clone(), find).await? else {
        return Ok(None);
    };
    let user = Arc::new(user);
    let access_args = AccessArgs {
        id: Some(id.clone()),
        data: Some(user.clone()),
        ..AccessArgs::new(req, slug)
    };
    let access = execute_access(collection.access.update.as_ref(), access_args, false).await?;
    let filter = by_id(&id);
    let filter = match access.filter() {
        Some(access) => filter.and(access),
        None => filter,
    };
    let find = FindOne::new(slug)
        .select(Select::include(["apiKey"]))
        .filter(filter);
    let stored = req.cms.db.find_one(&context(req), find).await?;
    let stored = stored.ok_or_else(forbidden)?;

    let fields = &collection.flattened_fields;
    let field = fields.iter().find(|field| field.name() == Some("apiKey"));
    let update = field.and_then(|field| field.access.update.as_ref());
    let nothing = Document::new();
    let args = FieldAccessArgs {
        req: req.clone(),
        entity: EntityConfig::Collection(collection.clone()),
        id: Some(id),
        data: Some(Arc::new(nothing.clone())),
        doc: Some(user),
        sibling_data: Some(DocumentRef::from(nothing)),
        block_data: None,
    };
    if !update.ok_or_else(forbidden)?.call(args).await? {
        return Err(forbidden());
    }
    let Some(encrypted) = stored.text("apiKey") else {
        return Ok(None);
    };
    Ok(Some(Keyring::of(&req.cms.config)?.decrypt(encrypted)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_keys_are_masked() {
        assert_eq!(last_four("short"), MASKED);
        assert_eq!(last_four("0123456789abcdef01234567"), "4567");
    }
}
