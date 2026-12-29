use std::collections::HashMap;

use cargohold_contracts::{
    Access, BlocksFilter, Document, EntityConfig, Error, Field, FieldKind, FieldOperation,
    FilterOptions, FilterOptionsArgs, Find, Id, IdType, PathSegment, Relation, Req, Result,
    SelectFilterOptionsArgs, SelectOption, Timezone, ValidateArgs, ValidateEvent, Validity, Value,
    document, field, js_number,
};

use crate::{
    js::{is_number, is_truthy, parse_float, text_length, to_json_text, to_number, to_text},
    json_schema, parse_date,
};

const MIN_PASSWORD_LENGTH: i64 = 3;

pub async fn validate(args: ValidateArgs) -> Result<Validity> {
    match &args.field.validate {
        Some(validate) => validate.clone().call(args).await,
        None => validate_default(args).await,
    }
}

pub async fn validate_default(args: ValidateArgs) -> Result<Validity> {
    let field = args.field.clone();
    let error = match &field.kind {
        FieldKind::Array(kind) => rows(&args, kind.min_rows, kind.max_rows),
        FieldKind::Blocks(kind) => match rows(&args, kind.min_rows, kind.max_rows) {
            Some(error) => Some(error),
            None => blocks(&args).await?,
        },
        FieldKind::Checkbox(_) => checkbox(&args),
        FieldKind::Code(_) => required(&args),
        FieldKind::Date(_) => return Ok(validate_date(&args)),
        FieldKind::Email(_) => email(&args),
        FieldKind::Json(kind) => match (json(&args), &kind.json_schema) {
            (None, Some(schema)) => json_schema::validate(schema, args.value.as_ref())?,
            (error, _) => error,
        },
        FieldKind::Number(_) => return Ok(validate_number(&args)),
        FieldKind::Point(_) => point(&args),
        FieldKind::Radio(kind) => radio(&args, &kind.options),
        FieldKind::Relationship(kind) => {
            let limits = (kind.min_rows, kind.max_rows);
            relationship(&args, &kind.relation_to, limits, &kind.filter_options).await?
        }
        FieldKind::RichText(kind) => {
            let Some(editor) = &kind.editor else {
                return Err(Error::internal("richText field has no editor property."));
            };
            return editor.validate(args).await;
        }
        FieldKind::Select(kind) => {
            let options = match &kind.filter_options {
                Some(filter) => {
                    let args = SelectFilterOptionsArgs {
                        req: args.req.clone(),
                        options: kind.options.clone(),
                        data: args.data.clone(),
                        sibling_data: args.sibling_data.clone(),
                    };
                    &filter.call(args).await?
                }
                None => &kind.options,
            };
            select(&args, options, kind.has_many)
        }
        FieldKind::Text(_) => return Ok(validate_text(&args)),
        FieldKind::Textarea(_) => return Ok(validate_textarea(&args)),
        FieldKind::Upload(kind) => {
            let limits = (kind.min_rows, kind.max_rows);
            relationship(&args, &kind.relation_to, limits, &kind.filter_options).await?
        }
        FieldKind::Collapsible(_)
        | FieldKind::Group(_)
        | FieldKind::Join(_)
        | FieldKind::Row(_)
        | FieldKind::Slug(_)
        | FieldKind::Tab(_)
        | FieldKind::Tabs(_)
        | FieldKind::Ui(_) => None,
    };
    Ok(validity(error))
}

fn lengths(field: &Field) -> (Option<i64>, Option<i64>) {
    match &field.kind {
        FieldKind::Text(kind) => (kind.min_length, kind.max_length),
        FieldKind::Textarea(kind) => (kind.min_length, kind.max_length),
        _ => (None, None),
    }
}

pub fn validate_checkbox(args: &ValidateArgs) -> Validity {
    validity(checkbox(args))
}

pub fn validate_code(args: &ValidateArgs) -> Validity {
    validity(required(args))
}

pub fn validate_date(args: &ValidateArgs) -> Validity {
    let timezone = match &args.field.kind {
        FieldKind::Date(kind) => kind.timezone.as_ref(),
        _ => None,
    };
    match is_replaced(args) {
        true => Validity::Valid,
        false => validity(date(args, timezone)),
    }
}

pub fn validate_email(args: &ValidateArgs) -> Validity {
    validity(email(args))
}

pub fn validate_number(args: &ValidateArgs) -> Validity {
    let FieldKind::Number(kind) = &args.field.kind else {
        return validity(number(args, None, None));
    };
    let rows = kind
        .has_many
        .then(|| rows(args, kind.min_rows, kind.max_rows))
        .flatten();
    validity(rows.or_else(|| number(args, kind.min, kind.max)))
}

pub fn validate_point(args: &ValidateArgs) -> Validity {
    validity(point(args))
}

pub fn validate_text(args: &ValidateArgs) -> Validity {
    if !args.field.required && is_nullish(args.value.as_ref()) {
        return Validity::Valid;
    }
    let rows = match &args.field.kind {
        FieldKind::Text(kind) if kind.has_many => rows(args, kind.min_rows, kind.max_rows),
        _ => None,
    };
    let (min, max) = lengths(&args.field);
    validity(rows.or_else(|| text(args, min, max)))
}

pub fn validate_textarea(args: &ValidateArgs) -> Validity {
    let (min, max) = lengths(&args.field);
    validity(length(args, min, max).or_else(|| required(args)))
}

pub fn validate_password(args: ValidateArgs) -> Validity {
    let (min, max) = lengths(&args.field);
    let min = min.unwrap_or(MIN_PASSWORD_LENGTH);
    validity(length(&args, Some(min), max).or_else(|| required(&args)))
}

pub fn validate_username(args: ValidateArgs) -> Validity {
    let error = missing_login(&args, "email")
        .or_else(|| length(&args, None, None))
        .or_else(|| required(&args));
    validity(error)
}

pub async fn invalid_blocks(args: &ValidateArgs) -> Result<Vec<String>> {
    let FieldKind::Blocks(kind) = &args.field.kind else {
        return Ok(Vec::new());
    };
    let allowed = match &kind.filter_options {
        None => None,
        Some(BlocksFilter::Slugs(slugs)) => Some(slugs.clone()),
        Some(BlocksFilter::Function(function)) => {
            function.call(filter_options_args(args, None)).await?
        }
    };
    let Some(allowed) = allowed else {
        return Ok(Vec::new());
    };
    let rows = args.value.as_ref().and_then(Value::as_array);
    Ok(rows
        .into_iter()
        .flatten()
        .filter_map(|row| row.get("blockType")?.as_str())
        .filter(|slug| !slug.is_empty() && !allowed.iter().any(|allowed| allowed == slug))
        .map(Into::into)
        .collect())
}

fn validity(error: Option<String>) -> Validity {
    error.map_or(Validity::Valid, Validity::Invalid)
}

fn is_nullish(value: Option<&Value>) -> bool {
    value.is_none_or(Value::is_null)
}

fn required(args: &ValidateArgs) -> Option<String> {
    (args.field.required && !is_truthy(args.value.as_ref()))
        .then(|| args.req.t("validation:required"))
}

fn with_label(req: &Req, key: &str, label: &str, mut vars: Document) -> String {
    vars.insert("label".into(), req.t(label).into());
    req.t_with(key, &vars)
}

fn rows(args: &ValidateArgs, min: Option<i64>, max: Option<i64>) -> Option<String> {
    let count = match args.value.as_ref() {
        Some(Value::Array(rows)) => Some(rows.len() as f64).filter(|count| *count > 0.0),
        value => value.filter(|_| is_truthy(value)).map(to_number),
    };
    let is_empty = count.is_none();
    let count = count.unwrap_or_default();
    let message = |key, count: i64, label| {
        let vars = document! { "count": count };
        Some(with_label(&args.req, key, label, vars))
    };
    if !args.field.required && is_empty {
        return None;
    }
    if let Some(min) = min.filter(|min| *min != 0 && count < *min as f64) {
        return message("validation:requiresAtLeast", min, "general:rows");
    }
    if let Some(max) = max.filter(|max| *max != 0 && count > *max as f64) {
        return message("validation:requiresNoMoreThan", max, "general:rows");
    }
    if is_empty {
        return message("validation:requiresAtLeast", 1, "general:row");
    }
    None
}

fn text(args: &ValidateArgs, min: Option<i64>, max: Option<i64>) -> Option<String> {
    let max = max.unwrap_or(args.req.cms.config.default_max_text_length);
    let values = match &args.value {
        Some(Value::Array(values)) => values.iter().map(Some).collect(),
        value => vec![value.as_ref()],
    };
    for value in values {
        let length = match value {
            Some(Value::String(text)) => text_length(text),
            Some(Value::Array(items)) => items.len() as i64,
            _ => 0,
        };
        let message = |key, name: &str, limit: i64| {
            let vars = document! { name: limit, "stringValue": value };
            Some(with_label(&args.req, key, "general:value", vars))
        };
        if length > max {
            return message("validation:shorterThanMax", "maxLength", max);
        }
        if let Some(min) = min.filter(|min| length < *min) {
            return message("validation:longerThanMin", "minLength", min);
        }
    }
    if args.field.required && args.value.as_ref().and_then(Value::as_array) == Some(&Vec::new()) {
        return Some(args.req.t("validation:required"));
    }
    required(args)
}

fn length(args: &ValidateArgs, min: Option<i64>, max: Option<i64>) -> Option<String> {
    let length = match &args.value {
        Some(Value::String(text)) if !text.is_empty() => text_length(text),
        Some(Value::Array(items)) => items.len() as i64,
        _ => return None,
    };
    let max = max.unwrap_or(args.req.cms.config.default_max_text_length);
    if max != 0 && length > max {
        let vars = document! { "maxLength": max };
        return Some(args.req.t_with("validation:shorterThanMax", &vars));
    }
    let min = min.filter(|min| *min != 0 && length < *min)?;
    let vars = document! { "minLength": min };
    Some(args.req.t_with("validation:longerThanMin", &vars))
}

fn missing_login(args: &ValidateArgs, other: &str) -> Option<String> {
    let Some(EntityConfig::Collection(collection)) = &args.entity else {
        return None;
    };
    let login = collection.auth.get()?.login_with_username.get()?;
    let is_missing = !login.require_username
        && !login.require_email
        && !is_truthy(args.value.as_ref())
        && !is_truthy(args.sibling_data.get(other));
    is_missing.then(|| args.req.t("validation:required"))
}

fn email(args: &ValidateArgs) -> Option<String> {
    if let Some(error) = missing_login(args, "username").or_else(|| required(args)) {
        return Some(error);
    }
    let value = args
        .value
        .as_ref()
        .filter(|value| is_truthy(Some(*value)))?;
    (!is_email(&to_text(value))).then(|| args.req.t("validation:emailAddress"))
}

fn is_email(text: &str) -> bool {
    let is_local =
        |byte: u8| byte.is_ascii_alphanumeric() || b"_!#$%&'*+/=?^`{|}~-".contains(&byte);
    let is_label = |label: &str| {
        let bytes = label.as_bytes();
        let is_edge = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphanumeric);
        is_edge(bytes.first())
            && is_edge(bytes.last())
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    };
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    let Some((domain, ending)) = domain.rsplit_once('.') else {
        return false;
    };
    let local = local.as_bytes();
    !text.contains("..")
        && local.first().copied().is_some_and(is_local)
        && local.last().copied().is_some_and(is_local)
        && local.iter().all(|byte| is_local(*byte) || *byte == b'.')
        && domain.split('.').all(is_label)
        && ending.len() >= 2
        && ending.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn json(args: &ValidateArgs) -> Option<String> {
    let is_broken = matches!(&args.value, Some(Value::String(text))
        if serde_json::from_str::<serde::de::IgnoredAny>(text).is_err());
    required(args).or_else(|| is_broken.then(|| args.req.t("validation:invalidInput")))
}

fn checkbox(args: &ValidateArgs) -> Option<String> {
    let is_boolean = matches!(args.value, Some(Value::Bool(_)));
    let must_be = args.field.required || is_truthy(args.value.as_ref());
    (must_be && !is_boolean).then(|| args.req.t("validation:trueOrFalse"))
}

fn is_replaced(args: &ValidateArgs) -> bool {
    let is_update_time = matches!(&args.path[..], [PathSegment::Key(name)] if name == "updatedAt");
    is_update_time && args.operation == Some(FieldOperation::Update)
}

fn date(args: &ValidateArgs, timezone: Option<&Timezone>) -> Option<String> {
    let Some(value) = args.value.as_ref().filter(|value| is_truthy(Some(*value))) else {
        return required(args);
    };
    let text = to_text(value);
    if parse_date(&text).is_none() {
        let vars = document! { "value": text };
        return Some(args.req.t_with("validation:notValidDate", &vars));
    }
    let has_timezone = timezone.is_some_and(|zone| !matches!(zone, Timezone::Enabled(false)));
    let name = format!("{}_tz", args.field.name().unwrap_or_default());
    (has_timezone && args.field.required && !is_truthy(args.sibling_data.get(&name)))
        .then(|| args.req.t("validation:timezoneRequired"))
}

fn number(args: &ValidateArgs, min: Option<f64>, max: Option<f64>) -> Option<String> {
    let value = args.value.as_ref();
    let Some(value) = value.filter(|value| is_truthy(Some(*value)) || is_number(value)) else {
        return required(args);
    };
    for value in value
        .as_array()
        .map_or(std::slice::from_ref(value), |list| list)
    {
        if !is_number(value) {
            return Some(args.req.t("validation:enterNumber"));
        }
        let number = parse_float(&to_text(value));
        let message = |key, name: &str, limit: f64| {
            let vars = document! { name: js_number(limit), "value": js_number(number) };
            Some(with_label(&args.req, key, "general:value", vars))
        };
        if let Some(max) = max.filter(|max| number > *max) {
            return message("validation:greaterThanMax", "max", max);
        }
        if let Some(min) = min.filter(|min| number < *min) {
            return message("validation:lessThanMin", "min", min);
        }
    }
    None
}

fn point(args: &ValidateArgs) -> Option<String> {
    let message = |key| Some(args.req.t(key));
    let (coordinates, is_pair) = match &args.value {
        Some(Value::Null) => return required(args),
        Some(Value::Array(items)) => ([0, 1].map(|at| items.get(at).cloned()), items.len() == 2),
        Some(Value::String(text)) => {
            let mut letters = text.chars().map(|letter| Value::from(letter.to_string()));
            ([letters.next(), letters.next()], true)
        }
        Some(value) => (["0", "1"].map(|key| value.get(key).cloned()), true),
        None => ([Some("".into()), Some("".into())], true),
    };
    let [longitude, latitude] = coordinates.each_ref().map(|value| {
        value
            .as_ref()
            .map_or(f64::NAN, |value| parse_float(&to_text(value)))
    });
    let [has_longitude, has_latitude] = coordinates
        .each_ref()
        .map(|value| is_truthy(value.as_ref()) && *value != Some("NaN".into()));
    if args.field.required && (longitude.is_nan() || latitude.is_nan() || !is_pair) {
        return message("validation:requiresTwoNumbers");
    }
    if (has_latitude && longitude.is_nan()) || (has_longitude && latitude.is_nan()) {
        return message("validation:invalidInput");
    }
    if has_longitude && longitude.abs() > 180.0 {
        return message("validation:longitudeOutOfBounds");
    }
    if has_latitude && latitude.abs() > 90.0 {
        return message("validation:latitudeOutOfBounds");
    }
    None
}

fn is_option(options: &[SelectOption], value: &Value) -> bool {
    options
        .iter()
        .any(|option| value.as_str() == Some(option.value()))
}

fn radio(args: &ValidateArgs, options: &[SelectOption]) -> Option<String> {
    match args.value.as_ref().filter(|value| is_truthy(Some(*value))) {
        Some(value) => {
            (!is_option(options, value)).then(|| args.req.t("validation:invalidSelection"))
        }
        None => required(args),
    }
}

fn select(args: &ValidateArgs, options: &[SelectOption], has_many: bool) -> Option<String> {
    let is_known = match &args.value {
        Some(Value::Array(values)) => values.iter().all(|value| is_option(options, value)),
        Some(value @ Value::String(_)) => is_option(options, value),
        _ => true,
    };
    if !is_known {
        return Some(args.req.t("validation:invalidSelection"));
    }
    let values = args.value.as_ref().and_then(Value::as_array);
    if let Some(values) = values.filter(|_| has_many) {
        let mut counts: Vec<(&Value, usize)> = Vec::new();
        for value in values {
            match counts.iter_mut().find(|(seen, _)| *seen == value) {
                Some((_, count)) => *count += 1,
                None => counts.push((value, 1)),
            }
        }
        let duplicates: Vec<_> = counts
            .into_iter()
            .filter(|(_, count)| *count > 1)
            .flat_map(|(value, count)| std::iter::repeat_n(to_json_text(value), count))
            .collect();
        if !duplicates.is_empty() {
            let message = args.req.t("validation:invalidSelections");
            return Some(format!("{message} {}", duplicates.join(", ")));
        }
    }
    let is_empty = is_nullish(args.value.as_ref()) || (has_many && values == Some(&Vec::new()));
    (args.field.required && is_empty).then(|| args.req.t("validation:required"))
}

async fn blocks(args: &ValidateArgs) -> Result<Option<String>> {
    let invalid = invalid_blocks(args).await?;
    Ok((!invalid.is_empty()).then(|| {
        let vars = document! { "blocks": invalid.join(", ") };
        args.req.t_with("validation:invalidBlocks", &vars)
    }))
}

fn filter_options_args(args: &ValidateArgs, relation_to: Option<&str>) -> FilterOptionsArgs {
    FilterOptionsArgs {
        req: args.req.clone(),
        id: args.id.clone(),
        relation_to: relation_to.map(Into::into),
        data: args.data.clone(),
        sibling_data: args.sibling_data.clone(),
        block_data: args.block_data.clone(),
    }
}

fn related<'a>(
    relation_to: &'a Relation,
    value: &'a Value,
) -> (Option<&'a str>, Option<&'a Value>) {
    match relation_to {
        Relation::One(collection) => (Some(collection), Some(value)),
        Relation::Many(_) => match value.get("relationTo") {
            Some(collection) if is_truthy(Some(collection)) => {
                (collection.as_str(), value.get("value"))
            }
            _ => (None, None),
        },
    }
}

async fn relationship(
    args: &ValidateArgs,
    relation_to: &Relation,
    (min, max): (Option<i64>, Option<i64>),
    filter_options: &Option<FilterOptions>,
) -> Result<Option<String>> {
    let req = &args.req;
    let list = args.value.as_ref().and_then(Value::as_array);
    let is_empty = match (&args.value, list) {
        (_, Some(list)) => list.is_empty(),
        (Some(Value::Number(_)), _) => false,
        (value, _) => !is_truthy(value.as_ref()),
    };
    if is_empty && args.field.required {
        return Ok(Some(req.t("validation:required")));
    }
    if let Some(list) = list.filter(|list| !list.is_empty()) {
        let count = list.len() as i64;
        let message = |key, name: &str, limit: i64| {
            let vars = document! { name: limit, "value": count };
            Ok(Some(with_label(req, key, "general:rows", vars)))
        };
        if let Some(min) = min.filter(|min| count < *min) {
            return message("validation:lessThanMin", "min", min);
        }
        if let Some(max) = max.filter(|max| *max != 0 && count > *max) {
            return message("validation:greaterThanMax", "max", max);
        }
    }
    let Some(value) = args.value.as_ref().filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let values = list.map_or(std::slice::from_ref(value), |list| list);
    let invalid: Vec<_> = values
        .iter()
        .filter(|value| {
            let (collection, id) = related(relation_to, value);
            let id_type = collection
                .and_then(|slug| req.cms.config.collection(slug))
                .and_then(|collection| collection.custom_id_type)
                .unwrap_or_else(|| req.cms.db.default_id_type());
            let is_valid = match (id, id_type) {
                (Some(Value::Null), _) => relation_to.is_polymorphic(),
                (Some(Value::Number(_)), IdType::Number) => true,
                (Some(Value::String(id)), IdType::Text) => !id.is_empty(),
                _ => false,
            };
            !is_valid
        })
        .enumerate()
        .map(|(index, value)| format!("{} {index}", to_text(value)))
        .collect();
    if !invalid.is_empty() {
        return Ok(Some(format!(
            "This relationship field has the following invalid relationships: {}",
            invalid.join(", ")
        )));
    }
    let has_filter = args.event != Some(ValidateEvent::Change) && is_truthy(Some(value));
    match filter_options.as_ref().filter(|_| has_filter) {
        Some(filter) => excluded_by_filter(args, relation_to, filter, values).await,
        None => Ok(None),
    }
}

async fn excluded_by_filter(
    args: &ValidateArgs,
    relation_to: &Relation,
    filter: &FilterOptions,
    values: &[Value],
) -> Result<Option<String>> {
    let mut allowed: HashMap<&str, Vec<Id>> = HashMap::new();
    for collection in relation_to.collections() {
        let ids: Vec<Value> = values
            .iter()
            .map(|value| related(relation_to, value))
            .filter(|(slug, _)| *slug == Some(collection))
            .filter_map(|(_, id)| id.filter(|id| !id.is_null()).cloned())
            .collect();
        match allowed_ids(args, collection, filter, ids).await {
            Ok(ids) => {
                allowed.insert(collection, ids);
            }
            Err(error) if error.is("NotImplemented") => return Err(error),
            Err(error) => {
                eprintln!("Error validating filter options for collection {collection}: {error}");
            }
        }
    }
    let invalid: Vec<_> = values
        .iter()
        .filter(|value| {
            let (collection, id) = related(relation_to, value);
            let id = id.and_then(Id::from_value);
            !collection
                .and_then(|collection| allowed.get(collection))
                .is_some_and(|ids| id.is_some_and(|id| ids.contains(&id)))
        })
        .map(to_json_text)
        .collect();
    let Some((last, others)) = invalid.split_last() else {
        return Ok(None);
    };
    let mut message = args.req.t("validation:invalidSelections");
    for value in others {
        message += &format!(" {value} ");
    }
    Ok(Some(format!("{message} {last}, ")))
}

async fn allowed_ids(
    args: &ValidateArgs,
    collection: &str,
    filter: &FilterOptions,
    ids: Vec<Value>,
) -> Result<Vec<Id>> {
    let filter = match filter {
        FilterOptions::Where(filter) => Access::Where(filter.clone()),
        FilterOptions::Function(function) => {
            function
                .call(filter_options_args(args, Some(collection)))
                .await?
        }
    };
    if ids.is_empty() || filter.is_denied() {
        return Ok(Vec::new());
    }
    let find = Find::new(collection)
        .depth(0)
        .disable_errors(true)
        .limit(0)
        .override_access(args.override_access)
        .pagination(false)
        .filter(
            field("id")
                .is_in(ids)
                .and(filter.filter().unwrap_or_default()),
        );
    let page = args.req.data_loader.find(&args.req, find).await?;
    Ok(page
        .docs
        .iter()
        .filter_map(|doc| doc.get("id").and_then(Id::from_value))
        .collect())
}
