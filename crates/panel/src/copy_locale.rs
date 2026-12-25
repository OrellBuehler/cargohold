use cargohold_contracts::{
    BlockRef, CopyDataFromLocale, Document, Error, Field, FieldKind, FindById, FindGlobal, Joins,
    Req, Result, SanitizedConfig, UpdateById, UpdateGlobal, Value, json,
};
use tracing::error;

use crate::{entity, join::both};

fn block_fields<'a>(config: &'a SanitizedConfig, field: &'a Field, row: &Value) -> &'a [Field] {
    let FieldKind::Blocks(kind) = &field.kind else {
        return field.fields();
    };
    let Some(slug) = row.get("blockType").and_then(Value::as_str) else {
        return &[];
    };
    if let Some(block) = config.block(slug) {
        return &block.block.fields;
    }
    let own = kind.blocks.iter().find_map(|block| match block {
        BlockRef::Block(block) if block.slug == slug => Some(&block.fields[..]),
        _ => None,
    });
    own.unwrap_or_default()
}

fn merge(config: &SanitizedConfig, fields: &[Field], from: &Document, to: &mut Document) {
    for field in fields {
        let Some(name) = field.name() else {
            merge(config, field.fields(), from, to);
            continue;
        };
        let Some(source) = from.get(name) else {
            continue;
        };
        let Some(target) = to.get_mut(name) else {
            to.insert(name.into(), source.clone());
            continue;
        };
        let is_empty = matches!(field.kind, FieldKind::Blocks(_))
            && target.as_array().is_some_and(Vec::is_empty);
        match (target, source) {
            (target, source) if is_empty || target.is_null() => *target = source.clone(),
            (Value::Array(rows), Value::Array(sources))
                if matches!(field.kind, FieldKind::Array(_) | FieldKind::Blocks(_)) =>
            {
                for (row, source) in rows.iter_mut().zip(sources) {
                    let fields = block_fields(config, field, row);
                    if let (Value::Object(row), Value::Object(source)) = (row, source) {
                        merge(config, fields, source, row);
                    }
                }
            }
            (Value::Object(target), Value::Object(source))
                if matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_)) =>
            {
                merge(config, field.fields(), source, target);
            }
            _ => {}
        }
    }
}

fn remove_ids(config: &SanitizedConfig, fields: &[Field], data: &mut Document, is_localized: bool) {
    if is_localized {
        data.shift_remove("id");
    }
    for field in fields {
        let Some(name) = field.name() else {
            remove_ids(config, field.fields(), data, is_localized);
            continue;
        };
        let is_localized = is_localized || field.localized;
        match data.get_mut(name) {
            Some(Value::Array(rows))
                if matches!(field.kind, FieldKind::Array(_) | FieldKind::Blocks(_)) =>
            {
                for row in rows {
                    let fields = block_fields(config, field, row);
                    if let Value::Object(row) = row {
                        remove_ids(config, fields, row, is_localized);
                    }
                }
            }
            Some(Value::Object(data))
                if matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_)) =>
            {
                remove_ids(config, field.fields(), data, is_localized);
            }
            _ => {}
        }
    }
}

async fn read(req: &Req, args: &CopyDataFromLocale, locale: &str) -> Result<Document> {
    let user = req.user.clone();
    let read = &req.cms.operations.read;
    let found = match (&args.global_slug, &args.collection_slug, &args.doc_id) {
        (Some(slug), ..) => {
            let mut find = FindGlobal::new(slug)
                .depth(0)
                .draft(true)
                .locale(locale)
                .user(user);
            let req = req.cms.request(std::mem::take(&mut find.request));
            let globals = req.cms.operations.globals.clone();
            globals.find_global(req, find).await
        }
        (None, Some(slug), Some(id)) => {
            let mut find = FindById::new(slug, id.clone())
                .depth(0)
                .draft(true)
                .joins(Joins::Disabled)
                .locale(locale)
                .user(user);
            let req = req.cms.request(std::mem::take(&mut find.request));
            read.find_by_id(req, find).await
        }
        _ => Ok(None),
    };
    let problem = || Error::internal(format!("Error fetching data from locale \"{locale}\""));
    match found {
        Ok(found) => found.ok_or_else(problem),
        Err(error) => {
            error!("the locale \"{locale}\" could not be read: {error}");
            Err(problem())
        }
    }
}

pub(crate) async fn copy(req: &Req, args: CopyDataFromLocale) -> Result<Value> {
    let collection = args.collection_slug.as_deref();
    let entity = entity::find(
        req,
        collection.filter(|_| args.global_slug.is_none()),
        args.global_slug.as_deref(),
    )?;
    let config = &req.cms.config;
    let fields = entity.fields();
    let (from, to) = both(
        read(req, &args, &args.from_locale),
        read(req, &args, &args.to_locale),
    )
    .await;
    let (from, mut to) = (from?, to?);
    let mut data = if args.override_data {
        from
    } else {
        merge(config, fields, &from, &mut to);
        to
    };
    remove_ids(config, fields, &mut data, false);
    let locale = args.to_locale.as_str();
    let operations = &req.cms.operations;
    if let Some(slug) = &args.global_slug {
        let mut update = UpdateGlobal::new(slug, data).draft(true).locale(locale);
        update.request.req = Some(req.clone());
        let req = req.cms.request(std::mem::take(&mut update.request));
        return Ok(json!(operations.globals.update_global(req, update).await?));
    }
    let (Some(slug), Some(id)) = (&args.collection_slug, args.doc_id) else {
        return Ok(Value::Null);
    };
    let mut update = UpdateById::new(slug, id, data).draft(true).locale(locale);
    update.request.req = Some(req.clone());
    let req = req.cms.request(std::mem::take(&mut update.request));
    Ok(json!(operations.write.update_by_id(req, update).await?))
}
