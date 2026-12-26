use cargohold_app::only_writable;
use cargohold_contracts::{
    CollectionPermissions, EntityConfig, GlobalPermissions, Hidden, HiddenArgs, Permitted, Result,
    Value, document, json,
};

use super::{Call, ToolResponse, json_block};
use crate::mcp::McpItemKind;

fn is_permitted(permitted: &Permitted) -> bool {
    *permitted != Permitted::No
}

pub(super) async fn config_info(call: &Call) -> Result<ToolResponse> {
    let req = &call.data.req;
    let permissions = call.permissions().await?;
    let is_visible = |hidden: &Option<Hidden>| match (hidden, &req.user) {
        (None, _) | (_, None) => true,
        (Some(Hidden::Always(is_hidden)), _) => !is_hidden,
        (Some(Hidden::Function(hidden)), user) => !hidden.call(HiddenArgs { user: user.clone() }),
    };
    let has_item = |name: &str, is_global: bool| {
        call.mcp.items.iter().any(|item| match &item.kind {
            McpItemKind::CollectionTool { slug, .. } => !is_global && slug == name,
            McpItemKind::GlobalTool { slug, .. } => is_global && slug == name,
            _ => false,
        })
    };
    let collections = req.cms.config.collections.iter().filter(|collection| {
        let may_read = permissions.as_ref().is_none_or(|permissions| {
            let own = permissions.collections.get(&collection.slug);
            own.is_some_and(|own| is_permitted(&own.read))
        });
        may_read && has_item(&collection.slug, false) && is_visible(&collection.admin.hidden)
    });
    let globals = req.cms.config.globals.iter().filter(|global| {
        let may_read = permissions.as_ref().is_none_or(|permissions| {
            let own = permissions.globals.get(&global.slug);
            own.is_some_and(|own| is_permitted(&own.read))
        });
        may_read && has_item(&global.slug, true) && is_visible(&global.admin.hidden)
    });
    let list = |slugs: Vec<&str>| match slugs.is_empty() {
        true => "none".into(),
        false => slugs.join(", "),
    };
    Ok(ToolResponse::text(format!(
        "Collections: {}\nGlobals: {}",
        list(
            collections
                .map(|collection| collection.slug.as_str())
                .collect()
        ),
        list(globals.map(|global| global.slug.as_str()).collect())
    )))
}

fn not_enabled(name: &str, entity: &str, slug: &str) -> ToolResponse {
    ToolResponse::error(format!(
        "Error: MCP access to \"{name}\" is not enabled for {entity} \"{slug}\""
    ))
}

async fn described(
    call: &Call,
    text: String,
    schema: Value,
    upload: Option<Value>,
) -> ToolResponse {
    let mut details = document! { "slug": call.data.slug, "schema": schema };
    if let Some(upload) = upload {
        details.insert("upload".into(), upload);
    }
    let mut response = ToolResponse::text(text);
    let instructions = call.data.instructions(call.mcp.override_access).await;
    if !instructions.is_empty() {
        response = response.and_text(instructions.clone());
        details.insert("instructions".into(), instructions.into());
    }
    response.structured_content(details)
}

pub(super) async fn collection_schema(call: &Call) -> Result<ToolResponse> {
    let slug = &call.data.slug;
    let config = &call.data.req.cms.config;
    let mut entity = call.data.entity.clone();
    if let Some(permissions) = call.permissions().await? {
        let none = CollectionPermissions::default();
        let own = permissions.collections.get(slug).unwrap_or(&none);
        let (create, update) = (is_permitted(&own.create), is_permitted(&own.update));
        if !create && !update {
            return Ok(not_enabled("getCollectionSchema", "collection", slug));
        }
        let fields = own.fields.as_ref();
        entity = entity.map(|entity| only_writable(config, &entity, create, update, fields));
    }
    let Some(entity) = entity else {
        return Ok(ToolResponse::error(format!(
            "Error: Collection \"{slug}\" not found"
        )));
    };
    let schema = call.data.schema_of(&entity)?;
    let upload = upload(call, &entity);
    let text = format!(
        "Schema for collection \"{slug}\":\n{}\nUpload configuration:\n{}",
        json_block(&schema),
        json_block(&upload)
    );
    Ok(described(call, text, schema, Some(upload)).await)
}

fn upload(call: &Call, entity: &EntityConfig) -> Value {
    let info = call.data.upload();
    let paste_url = match entity {
        EntityConfig::Collection(collection) => collection.upload.get(),
        EntityConfig::Global(_) => None,
    };
    let Some(upload) = paste_url else {
        return info;
    };
    let mut sources = vec!["externalURL", "base64", "uploadReference"];
    if upload.paste_url.is_disabled() {
        sources.remove(0);
    }
    let mut ordered = document! {};
    for (name, value) in info.as_object().into_iter().flatten() {
        ordered.insert(name.clone(), value.clone());
        if name == "mimeTypes" {
            ordered.insert("sources".into(), json!(sources));
        }
    }
    ordered.into()
}

pub(super) async fn global_schema(call: &Call) -> Result<ToolResponse> {
    let slug = &call.data.slug;
    let config = &call.data.req.cms.config;
    let mut entity = call.data.entity.clone();
    if let Some(permissions) = call.permissions().await? {
        let none = GlobalPermissions::default();
        let own = permissions.globals.get(slug).unwrap_or(&none);
        if !is_permitted(&own.update) {
            return Ok(not_enabled("getGlobalSchema", "global", slug));
        }
        let fields = own.fields.as_ref();
        entity = entity.map(|entity| only_writable(config, &entity, false, true, fields));
    }
    let Some(entity) = entity else {
        return Ok(ToolResponse::error(format!(
            "Error: Global \"{slug}\" not found"
        )));
    };
    let schema = call.data.schema_of(&entity)?;
    let text = format!("Schema for global \"{slug}\":\n{}", json_block(&schema));
    Ok(described(call, text, schema, None).await)
}
