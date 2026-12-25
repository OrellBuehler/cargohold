use cargohold_contracts::{
    AllOr, Document, Error, Field, FieldOperation, Label, RenderField, Req, Result, Value, json,
};
use serde::Deserialize;

use crate::{
    component::Props,
    entity,
    form_state::Build,
    schema::{self, Paths, Schema},
};

fn is_label(label: &Value) -> bool {
    match label {
        Value::Bool(is_shown) => !is_shown,
        Value::String(_) => true,
        Value::Object(languages) => languages.values().all(Value::is_string),
        _ => false,
    }
}

fn target(req: &Req, path: &str) -> Option<(String, Field)> {
    let mut parts = path.splitn(3, '.');
    let (kind, slug, field) = (parts.next()?, parts.next()?, parts.next()?);
    let entity = match kind {
        "collection" => entity::find(req, Some(slug), None),
        "global" => entity::find(req, None, Some(slug)),
        _ => return None,
    };
    let fields = entity::fields(req, &entity.ok()?);
    let schema = format!("{slug}.{field}");
    match schema::find(&req.cms.config, &fields, &Paths::root(slug), &schema)? {
        Schema::Field(field) => Some((slug.into(), field)),
        Schema::Fields(_) => None,
    }
}

pub(crate) async fn render(req: &Req, args: RenderField) -> Result<Value> {
    let path = &args.schema_path;
    let schema_path = path.split_once('.').map_or("", |(_, path)| path);
    let Some((slug, mut field)) = target(req, path) else {
        return Err(Error::internal(format!(
            "Could not find target field at schemaPath: {path}"
        )));
    };
    if field.name().is_some()
        && let Some(name) = args.name.filter(|name| !name.is_empty())
    {
        field.name = Some(name);
    }
    if let Some(label) = args.label.filter(is_label) {
        field.label = Some(Label::deserialize(&label)?);
    }
    if let Some(hidden) = args.hidden {
        field.admin.hidden = hidden;
    }
    let data = match (field.name(), args.initial_value) {
        (Some(name), Some(value)) => Document::from_iter([(name.into(), value)]),
        (None, Some(Value::Object(data))) => data,
        _ => Document::new(),
    };
    let path = args.path.or_else(|| field.name().map(str::to_owned));
    let path = path.unwrap_or_default();
    let mut build = Build::new(req, slug);
    build.field_paths = Some(Paths {
        path: path.clone(),
        ..Paths::root(schema_path)
    });
    build.operation = FieldOperation::Create;
    build.permissions = Some(AllOr::All);
    build.render_all = true;
    build.skip_validation = true;
    let state = build.run(&[field], data).await?;
    Ok(json!(
        state
            .get(&path)
            .map(|state| &state.custom_components)
            .unwrap_or(&Props::new())
    ))
}
