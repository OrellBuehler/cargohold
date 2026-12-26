use cargohold_contracts::{
    Document, Drafts, Error, Field, FilterLocalesArgs, Locale, LocaleConfig, Req, Result, Value,
};
use cargohold_fields::{MergeLocales, has_shared_change};
use http::StatusCode;

const DRAFT: &str = "draft";
const PUBLISHED: &str = "published";

#[derive(Clone, Copy, Debug, Default)]
pub struct StatusRequest {
    pub draft: bool,
    pub publish_all: Option<bool>,
    pub unpublish_all: bool,
}

impl StatusRequest {
    pub fn new(draft: bool, publish_all: Option<bool>, unpublish_all: bool) -> Self {
        Self {
            draft,
            publish_all,
            unpublish_all,
        }
    }

    pub fn check(self) -> Result<()> {
        if self.publish_all == Some(true) && self.unpublish_all {
            return Err(Error::api(
                "publishAllLocales and unpublishAllLocales cannot both be true.",
                StatusCode::BAD_REQUEST,
            ));
        }
        Ok(())
    }

    pub fn publishes_all(self, drafts: Option<&Drafts>, locale: Option<&Locale>) -> bool {
        let is_for_one = localizes_status(drafts) && locale != Some(&Locale::All);
        !self.draft && self.publish_all.unwrap_or(!is_for_one)
    }

    pub fn status(
        self,
        req: &Req,
        drafts: Option<&Drafts>,
        locale: Option<&Locale>,
    ) -> Option<&'static str> {
        if !has_status_by_locale(req, drafts) {
            return None;
        }
        if self.unpublish_all {
            return Some(DRAFT);
        }
        self.publishes_all(drafts, locale).then_some(PUBLISHED)
    }

    pub fn validates_all(
        self,
        req: &Req,
        drafts: Option<&Drafts>,
        locale: Option<&Locale>,
        applies_to_all: bool,
    ) -> bool {
        req.cms.config.localization.is_some()
            && drafts.is_some()
            && self.publishes_all(drafts, locale)
            && !self.unpublish_all
            && (!localizes_status(drafts) || applies_to_all)
    }
}

pub fn localizes_status(drafts: Option<&Drafts>) -> bool {
    drafts.is_some_and(|drafts| drafts.localize_status)
}

pub fn has_status_by_locale(req: &Req, drafts: Option<&Drafts>) -> bool {
    req.cms.config.localization.is_some() && localizes_status(drafts)
}

pub(crate) fn set_status_by_locale(req: &Req, drafts: Option<&Drafts>, doc: &mut Document) {
    if let Some(localization) = &req.cms.config.localization
        && localizes_status(drafts)
        && let Some(status) = doc.get("_status").filter(|status| status.is_string())
    {
        let locales = localization.locales.iter();
        let statuses = locales.map(|locale| (locale.code.clone(), status.clone()));
        let statuses: Document = statuses.collect();
        doc.insert("_status".into(), statuses.into());
    }
}

#[derive(Clone, Debug)]
pub struct StatusIntent {
    previous: Option<Value>,
    status: &'static str,
}

impl StatusIntent {
    pub fn set(data: &mut Document, status: Option<&'static str>) -> Option<Self> {
        let status = status?;
        Some(Self {
            previous: data.insert("_status".into(), status.into()),
            status,
        })
    }

    pub fn reconcile(
        intent: Option<Self>,
        data: &mut Document,
        status: Option<&'static str>,
    ) -> Option<&'static str> {
        let has = |data: &Document, status: &str| {
            data.get("_status").and_then(Value::as_str) == Some(status)
        };
        if let Some(intent) = intent
            && Some(intent.status) != status
            && has(data, intent.status)
        {
            match intent.previous {
                Some(previous) => data.insert("_status".into(), previous),
                None => data.shift_remove("_status"),
            };
        }
        status.filter(|status| has(data, status))
    }
}

pub fn with_status_of(doc: &Document, doc_with_locales: &Document) -> Option<Document> {
    let status = doc_with_locales.get("_status")?;
    status.is_object().then(|| {
        let mut doc = doc.clone();
        doc.insert("_status".into(), status.clone());
        doc
    })
}

fn set_statuses(existing: Option<&Value>, locales: &[String], status: &Value) -> Value {
    let mut statuses = existing
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for locale in locales {
        statuses.insert(locale.clone(), status.clone());
    }
    statuses.into()
}

pub async fn available_locales(req: &Req) -> Result<Vec<String>> {
    let Some(localization) = &req.cms.config.localization else {
        return Ok(Vec::new());
    };
    let codes = |locales: Vec<LocaleConfig>| locales.into_iter().map(|locale| locale.code);
    let locales = localization.locales.clone();
    let locales = match &localization.filter_available_locales {
        Some(filter) => {
            let req = req.clone();
            filter.call(FilterLocalesArgs { locales, req }).await?
        }
        None => locales,
    };
    Ok(codes(locales).collect())
}

pub struct LocalizedStatus<'a> {
    pub req: &'a Req,
    pub fields: &'a [Field],
    pub stored: &'a Document,
    pub is_draft: bool,
    pub applies_to_all: bool,
    pub is_allowed: bool,
    pub unpublish_all: bool,
}

impl LocalizedStatus<'_> {
    pub async fn resolve(&self, result: &Document) -> Result<Option<Value>> {
        let status = result.get("_status");
        let config = &self.req.cms.config;
        let Some(localization) = &config.localization else {
            return Ok(status.cloned());
        };
        let given = status.filter(|status| status.is_string());
        let updates_draft = self.is_draft && self.is_allowed;
        let is_all = self.req.locale == Some(Locale::All);
        let all: Vec<_> = localization
            .locales
            .iter()
            .map(|locale| locale.code.clone())
            .collect();
        let available = match self.applies_to_all || is_all && (given.is_some() || updates_draft) {
            true => available_locales(self.req).await?,
            false => all.clone(),
        };
        let existing = self.stored.get("_status");
        if self.applies_to_all {
            let existing = if given.is_some() { existing } else { status };
            let status = if self.unpublish_all { DRAFT } else { PUBLISHED };
            return Ok(Some(set_statuses(existing, &available, &status.into())));
        }

        let requested = match &self.req.locale {
            Some(Locale::Code(locale)) => vec![locale.clone()],
            _ => available,
        };
        let resolved = match given {
            Some(status) => Some(set_statuses(existing, &requested, status)),
            None => status.cloned(),
        };
        if !updates_draft {
            return Ok(resolved);
        }
        let merge = MergeLocales {
            config,
            kept: None,
            updated: &all,
        };
        let new = merge.merge(self.fields, result, self.stored);
        let status = DRAFT.into();
        Ok(Some(
            match has_shared_change(config, self.fields, self.stored, &new) {
                true => set_statuses(resolved.as_ref(), &all, &status),
                false => set_statuses(existing, &requested, &status),
            },
        ))
    }
}

pub fn published_in_locale(
    req: &Req,
    fields: &[Field],
    current: &Document,
    new: &Document,
    locale: &str,
) -> Document {
    let statuses = |doc: &Document| {
        let status = doc.get("_status").and_then(Value::as_object);
        status.cloned().unwrap_or_default()
    };
    let mut merged_status = statuses(current);
    let given = statuses(new).shift_remove(locale);
    let status = [given.as_ref(), merged_status.get(locale)]
        .into_iter()
        .flatten()
        .find(|status| !status.is_null())
        .cloned()
        .unwrap_or_else(|| DRAFT.into());
    let is_published = |status: &Value| status == PUBLISHED;
    let published: Vec<_> = merged_status
        .iter()
        .filter(|(_, status)| is_published(status))
        .map(|(locale, _)| locale.clone())
        .collect();
    let merge = MergeLocales {
        config: &req.cms.config,
        kept: is_published(&status).then_some(&published),
        updated: &[locale.into()],
    };
    let mut merged = merge.merge(fields, new, current);
    merged_status.insert(locale.into(), status);
    merged.insert("_status".into(), merged_status.into());
    merged
}
