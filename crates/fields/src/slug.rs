use std::sync::Arc;

use cargohold_contracts::{
    Document, DocumentExt, EntityConfig, Error, Field, FieldError, FieldHook, FieldHookArgs,
    FieldHookOutput, FieldKind, FieldOperation, Find, FlattenedField, Id, IntoFunction, Label,
    Locale, Req, Result, SanitizedCollection, SlugField, SlugifyArgs, Value, field, json,
};

use crate::js::is_truthy;

const DUPLICATED: &str = "_slugDuplicateFallbackFields";
const MAX_SUFFIX_ATTEMPTS: usize = 50;

pub fn slugify(text: &str) -> String {
    let kept = |letter: &char| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '-');
    text.trim()
        .replace(' ', "-")
        .chars()
        .filter(kept)
        .collect::<String>()
        .to_lowercase()
}

pub fn generate_slug() -> FieldHook {
    generate.into_function()
}

pub fn clear_duplicated_slug() -> FieldHook {
    (|args: FieldHookArgs| {
        if let (Some(name), EntityConfig::Collection(_)) = (args.field.name(), &args.entity) {
            let context = &args.req.context;
            let mut fields = context.get(DUPLICATED).unwrap_or_else(|| json!({}));
            fields[name] = true.into();
            context.set(DUPLICATED, fields);
        }
        FieldHookOutput::default()
    })
    .into_function()
}

fn is_duplicated(req: &Req, name: &str) -> bool {
    let Some(Value::Object(mut fields)) = req.context.get(DUPLICATED) else {
        return false;
    };
    let is_marked = fields.shift_remove(name).is_some();
    req.context.set(DUPLICATED, fields);
    is_marked
}

fn has_value(value: Option<&Value>) -> bool {
    value.is_some_and(|value| !value.is_null() && value != "")
}

fn slug_kind(field: &Field) -> Option<&SlugField> {
    match &field.kind {
        FieldKind::Slug(kind) => Some(kind),
        _ => None,
    }
}

fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

struct Slugs<'a> {
    req: &'a Req,
    collection: Option<&'a SanitizedCollection>,
    name: &'a str,
    kind: &'a SlugField,
    locale: Option<Locale>,
    override_access: bool,
    data: Arc<Document>,
}

impl Slugs<'_> {
    async fn slugify(&self, value: &Value) -> Result<Option<String>> {
        let slug = match &self.kind.slugify {
            Some(slugify) => {
                let args = SlugifyArgs {
                    req: self.req.clone(),
                    data: self.data.clone(),
                    value_to_slugify: Some(value.clone()),
                };
                slugify.call(args).await?
            }
            None => value.as_str().map(slugify),
        };
        Ok(slug.filter(|slug| !slug.is_empty()))
    }

    async fn is_taken(
        &self,
        collection: &SanitizedCollection,
        id: Option<&Id>,
        slug: &str,
        drafts: bool,
    ) -> Result<bool> {
        let req = self.req.with(|parts| {
            parts.transaction = None;
            if self.locale.is_some() {
                parts.locale = self.locale.clone();
            }
        });
        let find = Find::new(collection.slug.as_str())
            .depth(0)
            .disable_errors(true)
            .draft(drafts)
            .limit(2)
            .override_access(self.override_access)
            .pagination(false)
            .trash(collection.trash)
            .filter(field(self.name).equals(slug));
        let found = self.req.cms.operations.read.find(req, find).await?;
        Ok(found.docs.iter().any(|doc| doc.id().as_ref() != id))
    }

    async fn unique(
        &self,
        collection: &SanitizedCollection,
        id: Option<&Id>,
        slug: &str,
        start: usize,
    ) -> Result<String> {
        let drafts = has_drafts(collection);
        for index in start..=start + MAX_SUFFIX_ATTEMPTS {
            let candidate = match index {
                0 => slug.into(),
                index => format!("{slug}-{index}"),
            };
            let taken = self.is_taken(collection, id, &candidate, drafts).await?
                || (drafts
                    && id.is_none()
                    && self.is_taken(collection, id, &candidate, false).await?);
            if !taken {
                return Ok(candidate);
            }
        }
        Ok(format!("{slug}-{}", start + MAX_SUFFIX_ATTEMPTS))
    }

    async fn fallback(&self, collection: &SanitizedCollection, id: Option<&Id>) -> Result<String> {
        let label = collection.labels.as_ref().map(|labels| &labels.singular);
        let base = match label {
            Some(Label::Text(label)) => label,
            _ => &collection.slug,
        };
        let slug = self.slugify(&base.as_str().into()).await?;
        let slug = slug.as_ref().unwrap_or(&collection.slug);
        self.unique(collection, id, slug, 1).await
    }

    async fn generate(&self, args: &FieldHookArgs) -> Result<Option<Value>> {
        if let Some(collection) = self.collection
            && is_duplicated(self.req, self.name)
        {
            return Ok(Some(self.fallback(collection, None).await?.into()));
        }

        let original = args.original_doc.as_deref();
        let id = original.and_then(DocumentExt::id);
        let stored = original.and_then(|doc| doc.get(self.name));
        if let Some(value) = args.value.as_ref().filter(|value| has_value(Some(value)))
            && let Some(slug) = self.slugify(value).await?
        {
            if stored.is_some_and(|stored| *stored == slug) {
                return Ok(stored.cloned());
            }
            if let Some(collection) = self.collection
                && self
                    .is_taken(collection, id.as_ref(), &slug, has_drafts(collection))
                    .await?
            {
                let error = FieldError {
                    label: None,
                    locale: None,
                    message: self.req.t("error:valueMustBeUnique"),
                    path: self.name.into(),
                    table_name: None,
                };
                return Err(Error::validation(&self.req.i18n, None, None, vec![error]));
            }
            return Ok(Some(slug.into()));
        }

        let stored = stored.filter(|stored| has_value(Some(stored)));
        if args.operation != Some(FieldOperation::Create) && stored.is_some() {
            return Ok(stored.cloned());
        }
        let source = self.kind.use_as_slug.as_ref();
        let source = source.and_then(|name| self.data.get(name));
        if let Some(source) = source.filter(|source| is_truthy(Some(source)))
            && let Some(slug) = self.slugify(source).await?
        {
            let slug = match self.collection {
                Some(collection) => self.unique(collection, id.as_ref(), &slug, 0).await?,
                None => slug,
            };
            return Ok(Some(slug.into()));
        }
        match (stored, self.collection) {
            (Some(stored), _) => Ok(Some(stored.clone())),
            (None, Some(collection)) => Ok(Some(self.fallback(collection, None).await?.into())),
            (None, None) => Ok(None),
        }
    }
}

pub struct SuggestSlug<'a> {
    pub req: &'a Req,
    pub collection: Option<&'a SanitizedCollection>,
    pub field: Option<&'a FlattenedField>,
    pub id: Option<&'a Id>,
    pub locale: Option<&'a str>,
    pub data: Document,
}

impl SuggestSlug<'_> {
    pub async fn of(self, value: &Value) -> Result<Option<String>> {
        let field = self.field;
        let slug_field = field.and_then(|field| Some((field, field.name()?, slug_kind(field)?)));
        let Some((field, name, kind)) = slug_field else {
            let slug = value.as_str().map(slugify);
            return Ok(slug.filter(|slug| !slug.is_empty()));
        };
        let locale = self.locale.map(|locale| Locale::Code(locale.into()));
        let locale = locale.or_else(|| self.req.locale.clone());
        let slugs = Slugs {
            req: self.req,
            collection: self.collection,
            name,
            kind,
            locale: locale.filter(|_| field.localized),
            override_access: true,
            data: Arc::new(self.data),
        };
        let slug = slugs.slugify(value).await?;
        let Some(collection) = self.collection else {
            return Ok(slug);
        };
        let slug = match slug {
            Some(slug) => slugs.unique(collection, self.id, &slug, 0).await?,
            None => slugs.fallback(collection, self.id).await?,
        };
        Ok(Some(slug))
    }
}

async fn generate(args: FieldHookArgs) -> Result<FieldHookOutput> {
    let (Some(name), Some(kind)) = (args.field.name(), slug_kind(&args.field)) else {
        return Ok(FieldHookOutput::default());
    };
    let slugs = Slugs {
        req: &args.req,
        collection: match &args.entity {
            EntityConfig::Collection(collection) => Some(collection),
            EntityConfig::Global(_) => None,
        },
        name,
        kind,
        locale: args.req.locale.clone().filter(|_| args.field.localized),
        override_access: args.override_access,
        data: args.data.clone().unwrap_or_default(),
    };
    Ok(FieldHookOutput {
        value: slugs.generate(&args).await?,
        ..FieldHookOutput::default()
    })
}

pub async fn fill_empty_slugs(
    req: &Req,
    collection: &SanitizedCollection,
    data: &mut Document,
    override_access: bool,
) -> Result<()> {
    let localization = req.cms.config.localization.as_ref();
    let Some(localization) = localization.filter(|options| options.locales.len() > 1) else {
        return Ok(());
    };
    let fields = &collection.flattened_fields;
    let locales = localization.locales.iter().map(|locale| &locale.code);
    let complete: Vec<_> = locales
        .filter(|locale| !misses_translation(Some(data), fields, locale, true, false))
        .collect();
    for field in fields {
        let (Some(name), Some(kind)) = (field.name(), slug_kind(field)) else {
            continue;
        };
        if !field.localized {
            continue;
        }
        let source_name = kind.use_as_slug.as_deref();
        let source_field = fields.iter().find(|field| field.name() == source_name);
        let is_source_localized = source_field.is_some_and(|field| field.localized);
        let source = source_name.and_then(|name| data.get(name)).cloned();
        let mut slugs = match data.get(name) {
            Some(Value::Object(slugs)) => slugs.clone(),
            _ => Document::new(),
        };
        for locale in &complete {
            if has_value(slugs.get(*locale)) {
                continue;
            }
            let walk = Slugs {
                req,
                collection: Some(collection),
                name,
                kind,
                locale: Some(Locale::Code((*locale).clone())),
                override_access,
                data: Arc::new(data.clone()),
            };
            let source = match &source {
                Some(source) if is_source_localized => source.get(*locale),
                source => source.as_ref(),
            };
            let derived = match source.filter(|source| is_truthy(Some(source))) {
                Some(source) => walk.slugify(source).await?,
                None => None,
            };
            let slug = match derived {
                Some(slug) => walk.unique(collection, None, &slug, 0).await?,
                None => walk.fallback(collection, None).await?,
            };
            slugs.insert((*locale).clone(), slug.into());
        }
        data.insert(name.into(), slugs.into());
    }
    Ok(())
}

fn misses_translation(
    data: Option<&Document>,
    fields: &[FlattenedField],
    locale: &str,
    is_top_level: bool,
    is_localized: bool,
) -> bool {
    fields.iter().any(|field| {
        let is_seeded = is_top_level && matches!(field.kind, FieldKind::Slug(_));
        if is_seeded || field.virtual_field.is_some() || field.admin.condition.is_some() {
            return false;
        }
        let value = field.name().and_then(|name| data?.get(name));
        let value = match field.localized && !is_localized {
            true => value.and_then(|value| value.get(locale)),
            false => value,
        };
        let is_localized = is_localized || field.localized;
        match &field.kind {
            FieldKind::Group(_) | FieldKind::Tab(_) => misses_translation(
                value.and_then(Value::as_object),
                &field.fields,
                locale,
                false,
                is_localized,
            ),
            _ => is_localized && field.required && !has_value(value),
        }
    })
}
