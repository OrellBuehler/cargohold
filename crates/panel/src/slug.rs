use cargohold_contracts::{
    Access, AccessArgs, Document, EntityConfig, FlattenedField, Req, Result, SlugifyCall, Value,
    execute_access, json,
};
use cargohold_fields::SuggestSlug;

use crate::entity;

fn find<'a>(mut fields: &'a [FlattenedField], path: &str) -> Option<&'a FlattenedField> {
    let mut found = None;
    for name in path.split('.') {
        let field = fields.iter().find(|field| field.name() == Some(name))?;
        fields = &field.fields;
        found = Some(field);
    }
    found
}

pub(crate) async fn slugify(req: &Req, args: SlugifyCall) -> Result<Value> {
    let entity = entity::find(
        req,
        args.collection_slug.as_deref(),
        args.global_slug.as_deref(),
    )?;
    let path = args.path.as_deref().unwrap_or_default();
    let collection = match &entity {
        EntityConfig::Collection(collection) => {
            let access = AccessArgs::new(req, collection.slug.as_str());
            let read = execute_access(collection.access.read.as_ref(), access, true).await?;
            Some(&**collection).filter(|_| matches!(read, Access::Allow))
        }
        EntityConfig::Global(_) => None,
    };
    let suggest = SuggestSlug {
        req,
        collection,
        field: find(entity.flattened_fields(), path),
        id: args.id.as_ref(),
        locale: args.locale.as_deref(),
        data: args.data.unwrap_or_else(Document::new),
    };
    let value = args.value_to_slugify.unwrap_or_default();
    Ok(json!(suggest.of(&value).await?))
}
