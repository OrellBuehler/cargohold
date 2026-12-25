use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use cargohold_contracts::{
    BeforeChangeArgs, BeforeChangeFields, BeforeValidateArgs, BeforeValidateFields, BoxFuture,
    Document, EntityConfig, Error, FallbackLocale, Field, FieldError, FieldKind, FieldOperation,
    FilterLocalesArgs, GlobalBeforeValidateArgs, Id, Locale, Locales, Operation, Req,
    RequestOptions, Result, SanitizedConfig, ValidationResult, Value,
};
use http::StatusCode;

use crate::{
    fields::values::{find_block, merge, pick_locale},
    join_all, run_hooks,
};

const PASSES_AT_ONCE: usize = 3;

pub fn reject_write_in_validation(req: &Req) -> Result<()> {
    if req.operation == Some(Operation::Validate) {
        return Err(Error::internal(
            "Payload writes are not allowed during validation.",
        ));
    }
    Ok(())
}

pub fn flatten_locale(req: &Req, entity: &EntityConfig, doc: &Document) -> Document {
    let mut doc = doc.clone();
    if let Some(locale) = req.locale.as_ref().and_then(Locale::code) {
        pick_locale(&req.cms.config, entity.fields(), &mut doc, locale, false);
    }
    doc
}

fn document_operation(operation: FieldOperation) -> Operation {
    match operation {
        FieldOperation::Create => Operation::Create,
        FieldOperation::Read => Operation::Read,
        FieldOperation::Update => Operation::Update,
        FieldOperation::Validate => Operation::Validate,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Validated {
    pub errors: Vec<FieldError>,
    pub data: Document,
    pub with_locales: Document,
}

impl Validated {
    pub fn new(original_doc: &Document, data: &Document) -> Self {
        Self {
            data: merge(original_doc, data),
            ..Self::default()
        }
    }

    pub fn fail(mut self, req: &Req, error: Error) -> Result<Self> {
        let errors = error.data.as_ref().and_then(|data| data.get("errors"));
        let Some(errors) = errors.filter(|_| error.is("ValidationError")) else {
            return Err(error);
        };
        let Ok(mut errors) = serde_json::from_value::<Vec<FieldError>>(errors.clone()) else {
            return Err(error);
        };
        for error in &mut errors {
            error.locale = req.locale.as_ref().map(|locale| locale.as_str().into());
        }
        self.errors = errors;
        Ok(self)
    }
}

#[derive(Clone, Debug)]
pub struct ValidateDocument {
    pub entity: EntityConfig,
    pub id: Option<Id>,
    pub data: Document,
    pub original_doc: Arc<Document>,
    pub doc_with_locales: Arc<Document>,
    pub operation: FieldOperation,
    pub override_access: bool,
    pub skip_hooks: bool,
}

pub async fn validate_document(req: &Req, args: ValidateDocument) -> Result<Validated> {
    let mut validated = Validated::new(&args.original_doc, &args.data);
    match run(req, args, &mut validated).await {
        Ok(()) => Ok(validated),
        Err(error) => validated.fail(req, error),
    }
}

async fn run(req: &Req, args: ValidateDocument, validated: &mut Validated) -> Result<()> {
    let ValidateDocument {
        entity,
        id,
        mut data,
        original_doc,
        doc_with_locales,
        operation,
        override_access,
        skip_hooks,
    } = args;
    let fields = &req.cms.operations.fields;
    if !skip_hooks {
        data = fields
            .before_validate(
                req.clone(),
                BeforeValidateFields {
                    entity: entity.clone(),
                    id: id.clone(),
                    data,
                    doc: Some(original_doc.clone()),
                    doc_for_hooks: None,
                    draft: false,
                    operation,
                    override_access,
                },
            )
            .await?
            .data;
        validated.data = data.clone();
        data = run_document_hooks(
            req,
            &entity,
            data,
            &original_doc,
            operation,
            override_access,
        )
        .await?;
        validated.data = data.clone();
    }
    if let Some(id) = &id {
        data.insert("id".into(), id.clone().into());
    }
    let changed = fields
        .before_change(
            req.clone(),
            BeforeChangeFields {
                entity,
                id,
                data,
                doc: original_doc.clone(),
                doc_with_locales: doc_with_locales.clone(),
                draft: false,
                fields_to_validate: None,
                is_validation: true,
                operation,
                override_access,
                skip_hooks,
                skip_validation: false,
            },
        )
        .await?;
    validated.data = merge(&original_doc, changed.data_for_locale());
    validated.with_locales = merge(&doc_with_locales, &changed.data);
    Ok(())
}

async fn run_document_hooks(
    req: &Req,
    entity: &EntityConfig,
    data: Document,
    original_doc: &Arc<Document>,
    operation: FieldOperation,
    override_access: bool,
) -> Result<Document> {
    let operation = document_operation(operation);
    match entity {
        EntityConfig::Collection(collection) => {
            let hooks = &collection.hooks;
            let data = run_hooks(&hooks.before_validate, data, |data| BeforeValidateArgs {
                data,
                original_doc: Some(original_doc.clone()),
                operation,
                collection: collection.clone(),
                draft: false,
                req: req.clone(),
            })
            .await?;
            run_hooks(&hooks.before_change, data, |data| BeforeChangeArgs {
                data,
                original_doc: Some(original_doc.clone()),
                operation,
                collection: collection.clone(),
                draft: false,
                override_access,
                override_lock: false,
                req: req.clone(),
            })
            .await
        }
        EntityConfig::Global(global) => {
            let args = |data| GlobalBeforeValidateArgs {
                data,
                original_doc: Some(original_doc.clone()),
                operation,
                global: global.clone(),
                draft: false,
                override_access,
                override_lock: false,
                req: req.clone(),
            };
            let data = run_hooks(&global.hooks.before_validate, data, args).await?;
            run_hooks(&global.hooks.before_change, data, args).await
        }
    }
}

#[derive(Clone, Debug)]
pub struct ValidateLocales {
    pub entity: EntityConfig,
    pub data: Option<Document>,
    pub is_locale_keyed: bool,
    pub locales: Option<Locales>,
    pub operation: FieldOperation,
}

pub async fn validate_locales<'a>(
    req: &Req,
    args: ValidateLocales,
    pass: impl Fn(Req, Option<Document>) -> BoxFuture<'a, Result<Validated>>,
) -> Result<ValidationResult> {
    let base = isolated(req, req.locale.clone(), args.operation);
    let locales = resolve_locales(&base, args.locales).await?;
    let mut passes = locales.iter().map(|locale| {
        let req = isolated(&base, locale.clone(), args.operation);
        let data = args.data.as_ref().map(|data| match args.is_locale_keyed {
            true => flatten_locale(&req, &args.entity, data),
            false => data.clone(),
        });
        pass(req, data)
    });
    let at_once = match req.transaction {
        Some(_) => 1,
        None => PASSES_AT_ONCE,
    };
    let mut results = Vec::with_capacity(locales.len());
    while results.len() < locales.len() {
        results.extend(join_all(passes.by_ref().take(at_once)).await?);
    }

    let config = &req.cms.config;
    let mut errors = Vec::new();
    for (index, validated) in results.into_iter().enumerate() {
        let data = Value::Object(validated.data);
        for error in validated.errors {
            let path: Vec<_> = error.path.split('.').collect();
            let is_localized =
                is_localized(config, args.entity.fields(), Some(&data), &path, false);
            errors.push((index, is_localized.unwrap_or(true), error));
        }
    }
    let errors = if locales.len() > 1 {
        merge_shared_errors(errors, locales.len())
    } else {
        errors.into_iter().map(|(_, _, error)| error).collect()
    };
    Ok(ValidationResult {
        valid: errors.is_empty(),
        errors,
    })
}

fn isolated(req: &Req, locale: Option<Locale>, operation: FieldOperation) -> Req {
    let cms = &req.cms;
    let options = RequestOptions {
        req: Some(req.clone()),
        locale,
        fallback_locale: Some(FallbackLocale::Disabled),
        ..RequestOptions::default()
    };
    cms.request(options).with(|parts| {
        let context = parts.context.to_document();
        parts.context = Default::default();
        parts.context.extend(context);
        parts.data_loader = (cms.operations.data_loader)();
        parts.operation = Some(document_operation(operation));
    })
}

async fn resolve_locales(req: &Req, locales: Option<Locales>) -> Result<Vec<Option<Locale>>> {
    let invalid = |message: String| Error::api(message, StatusCode::BAD_REQUEST);
    let missing = || invalid("Validation requires a locale.".into());
    let locales = locales.map(|locales| locales.0);
    let is_all = |locales: &[Locale]| matches!(locales, [Locale::All]);
    let Some(localization) = &req.cms.config.localization else {
        return match locales {
            None => Ok(vec![None]),
            Some(locales) if is_all(&locales) => Ok(vec![None]),
            Some(_) => Err(missing()),
        };
    };
    let requested = locales.unwrap_or_else(|| req.locale.clone().into_iter().collect());

    let mut available = localization.locales.clone();
    if let Some(filter) = &localization.filter_available_locales {
        let args = FilterLocalesArgs {
            locales: available,
            req: req.clone(),
        };
        available = filter.call(args).await?;
    }
    if is_all(&requested) {
        if available.is_empty() {
            return Err(invalid("No validation locales are available.".into()));
        }
        let codes = available
            .into_iter()
            .map(|locale| Locale::Code(locale.code));
        return Ok(unique(codes));
    }
    if requested.is_empty() || requested.iter().any(|locale| locale.as_str().is_empty()) {
        return Err(missing());
    }
    for locale in &requested {
        let code = locale.as_str();
        let problem = if localization.locale(code).is_none() {
            "configured"
        } else if available.iter().all(|locale| locale.code != code) {
            "available"
        } else {
            continue;
        };
        return Err(invalid(format!(
            "Validation locale \"{code}\" is not {problem}."
        )));
    }
    Ok(unique(requested))
}

fn unique(locales: impl IntoIterator<Item = Locale>) -> Vec<Option<Locale>> {
    let mut seen = HashSet::new();
    let locales = locales.into_iter();
    locales
        .filter(|locale| seen.insert(locale.clone()))
        .map(Some)
        .collect()
}

fn merge_shared_errors(errors: Vec<(usize, bool, FieldError)>, locales: usize) -> Vec<FieldError> {
    let identity = |error: &FieldError| (error.path.clone(), error.message.clone());
    let mut failed: HashMap<_, HashSet<usize>> = HashMap::new();
    for (locale, is_localized, error) in &errors {
        if !is_localized {
            failed.entry(identity(error)).or_default().insert(*locale);
        }
    }
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for (_, is_localized, mut error) in errors {
        let identity = identity(&error);
        if !is_localized && failed[&identity].len() == locales {
            if !seen.insert(identity) {
                continue;
            }
            error.locale = None;
        }
        merged.push(error);
    }
    merged
}

fn is_localized(
    config: &SanitizedConfig,
    fields: &[Field],
    data: Option<&Value>,
    path: &[&str],
    is_inside: bool,
) -> Option<bool> {
    let Some((segment, rest)) = path.split_first() else {
        return Some(is_inside);
    };
    if let Some(Value::Array(rows)) = data
        && let Ok(index) = segment.parse::<usize>()
    {
        return is_localized(config, fields, rows.get(index), rest, is_inside);
    }
    for field in fields {
        let Some(name) = field.name().filter(|_| field.affects_data()) else {
            let nested = is_localized(config, field.fields(), data, path, is_inside);
            if nested.is_some() {
                return nested;
            }
            continue;
        };
        if name != *segment {
            continue;
        }
        let is_own = is_inside || field.localized;
        if rest.is_empty() {
            return Some(is_own);
        }
        let value = data.and_then(|data| data.get(name));
        let nested = match &field.kind {
            FieldKind::Blocks(blocks) => (|| {
                let row = value?.as_array()?.get(rest[0].parse::<usize>().ok()?)?;
                let block = find_block(config, &blocks.blocks, row.get("blockType")?)?;
                is_localized(config, &block.fields, Some(row), &rest[1..], is_own)
            })(),
            _ => is_localized(config, field.fields(), value, rest, is_own),
        };
        return Some(nested.unwrap_or(is_own));
    }
    None
}
