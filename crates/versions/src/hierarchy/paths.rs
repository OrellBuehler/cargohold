use std::{borrow::Cow, collections::HashSet};

use cargohold_contracts::{
    BeforeOperationArgs, Context, Document, DocumentExt, EntityConfig, Error, FallbackLocale,
    Function, Hook, Id, Load, Locale, OperationArgs, ReadHookArgs, Req, SanitizedCollection,
    Select, Value,
};
use cargohold_fields::slugify;

use super::{Names, id_of, title_field};
use crate::latest::has_drafts;

const REQUESTED: &str = "computeHierarchyPaths";
const REQUESTED_BY_SELECT: &str = "computeHierarchyPathsViaSelect";
const ADDED: &str = "hierarchyAutoSelectedFields";
const IS_ANCESTOR: &str = "isHierarchyAncestor";

pub fn select_paths() -> Hook<BeforeOperationArgs, Option<OperationArgs>> {
    Function::new(|args: BeforeOperationArgs| {
        let context = args.req.context.clone();
        let mut operation = args.args;
        let select = match &mut operation {
            OperationArgs::Find(find) => find.select.as_mut(),
            OperationArgs::FindById(find) => find.select.as_mut(),
            _ => None,
        };
        let EntityConfig::Collection(collection) = &args.entity else {
            return Ok(None);
        };
        let (Some(Select(select)), Some(names)) = (select, Names::of(collection)) else {
            return Ok(None);
        };
        let is_selected =
            |select: &Document, name: &str| select.get(name) == Some(&Value::Bool(true));
        if !is_selected(select, names.slug_path) && !is_selected(select, names.title_path) {
            return Ok(None);
        }
        let needed = [Some(names.parent), Some(names.title), names.slug];
        let mut added: Vec<Value> = Vec::new();
        for name in needed.into_iter().flatten() {
            if name != "id" && !is_selected(select, name) {
                select.insert(name.into(), true.into());
                added.push(name.into());
            }
        }
        if !added.is_empty() {
            context.set(ADDED, added);
        }
        context.set(REQUESTED_BY_SELECT, true);
        Ok::<_, Error>(Some(operation))
    })
}

pub fn add_paths() -> Hook<ReadHookArgs> {
    Function::new(|args: ReadHookArgs| async move {
        let collection = &args.collection;
        let Some(names) = Names::of(collection).filter(|names| is_requested(&args.req, names))
        else {
            return Ok(None);
        };
        let hierarchy = Paths {
            req: &args.req,
            collection,
            names: &names,
        };
        let mut doc = args.doc;
        let (slug, title) = hierarchy.of(&doc).await;
        doc.insert(names.slug_path.into(), slug);
        doc.insert(names.title_path.into(), title);
        if let Some(Value::Array(added)) = args.req.context.get(ADDED) {
            for name in added.iter().filter_map(Value::as_str) {
                doc.shift_remove(name);
            }
        }
        Ok::<_, Error>(Some(doc))
    })
}

fn is_requested(req: &Req, names: &Names<'_>) -> bool {
    let is_set = |key| req.context.get(key) == Some(true.into());
    if is_set("isDeleting") || is_set(IS_ANCESTOR) {
        return false;
    }
    let is_path = |name: &str| name == names.slug_path || name == names.title_path;
    is_set(REQUESTED)
        || is_set(REQUESTED_BY_SELECT)
        || req.query.text(REQUESTED) == Some("true")
        || match req.query.get("select") {
            Some(Value::String(select)) => select.split(',').any(|name| is_path(name.trim())),
            Some(Value::Array(select)) => select.iter().filter_map(Value::as_str).any(is_path),
            _ => false,
        }
}

pub(super) struct Paths<'a> {
    pub req: &'a Req,
    pub collection: &'a SanitizedCollection,
    pub names: &'a Names<'a>,
}

impl Paths<'_> {
    async fn of(&self, doc: &Document) -> (Value, Value) {
        let ancestors = self.ancestors(doc).await;
        let title = title_field(&self.collection.fields, self.names.title);
        let is_localized = title.is_some_and(|title| title.localized);
        let config = &self.req.cms.config;
        match (&self.req.locale, &config.localization) {
            (Some(Locale::All), Some(localization)) if is_localized => {
                let mut slugs = Document::new();
                let mut titles = Document::new();
                for locale in &localization.locales {
                    let locale = locale.code.as_str();
                    if let Some((slug, title)) = self.join(&ancestors, doc, locale) {
                        slugs.insert(locale.into(), slug.into());
                        titles.insert(locale.into(), title.into());
                    }
                }
                (slugs.into(), titles.into())
            }
            (locale, _) => {
                let locale = locale.as_ref().map_or("en", Locale::as_str);
                let (slug, title) = self.join(&ancestors, doc, locale).unwrap_or_default();
                (slug.into(), title.into())
            }
        }
    }

    async fn ancestors(&self, doc: &Document) -> Vec<Document> {
        let context = Context::default();
        context.extend(self.req.context.to_document());
        context.set(IS_ANCESTOR, true);
        let req = self.req.with(|req| req.context = context);

        let names = [
            Some(self.names.parent),
            Some(self.names.title),
            self.names.slug,
            has_drafts(self.collection).then_some("_status"),
        ];
        let select = Select::include(names.into_iter().flatten());
        let mut is_draft = is_draft(doc);
        let mut seen = HashSet::new();
        let mut ancestors = Vec::new();
        let mut next = id_of(doc.get(self.names.parent));
        while let Some(id) = next.filter(|id| seen.insert(id.to_string())) {
            let load = Load {
                depth: Some(0),
                draft: is_draft,
                override_access: true,
                select: Some(select.clone()),
                ..Load::new(self.collection.slug.as_str(), id)
            };
            let Ok(Some(ancestor)) = req.data_loader.load(&req, load).await else {
                break;
            };
            if ancestor.get("deletedAt").is_some_and(|at| !at.is_null()) {
                break;
            }
            is_draft = self::is_draft(&ancestor);
            next = id_of(ancestor.get(self.names.parent));
            ancestors.push(ancestor);
        }
        ancestors
    }

    fn join(
        &self,
        ancestors: &[Document],
        doc: &Document,
        locale: &str,
    ) -> Option<(String, String)> {
        let (slug, title) = self.segment(doc, locale)?;
        let mut slugs = vec![slug];
        let mut titles = vec![title];
        for (slug, title) in ancestors.iter().filter_map(|doc| self.segment(doc, locale)) {
            slugs.push(slug);
            titles.push(title);
        }
        slugs.reverse();
        titles.reverse();
        Some((slugs.join("/"), titles.join("/")))
    }

    pub fn title(&self, doc: &Document, locale: &str) -> Option<String> {
        let title = match doc.get(self.names.title) {
            Some(Value::Object(titles)) => {
                let title = self.localized(titles, locale);
                if title.is_none() && self.req.locale == Some(Locale::All) {
                    return None;
                }
                title
            }
            title => title.and_then(text),
        };
        Some(title.map_or_else(|| fallback_title(doc), Cow::into_owned))
    }

    fn segment(&self, doc: &Document, locale: &str) -> Option<(String, String)> {
        let title = self.title(doc, locale)?;
        let own = match self.names.slug.and_then(|name| doc.get(name)) {
            Some(Value::Object(slugs)) => self.localized(slugs, locale),
            slug => slug.and_then(text),
        };
        let slug = own.map_or_else(|| self.slugify(&title), Cow::into_owned);
        Some((slug, title))
    }

    fn localized<'v>(&self, values: &'v Document, locale: &str) -> Option<Cow<'v, str>> {
        let fallback = self.req.fallback_locale.as_ref();
        let fallback = fallback.map_or(&[][..], FallbackLocale::codes);
        std::iter::once(locale)
            .chain(fallback.iter().map(String::as_str))
            .find_map(|locale| values.get(locale).and_then(text))
    }

    fn slugify(&self, title: &str) -> String {
        let hierarchy = self.collection.hierarchy.get();
        match hierarchy.and_then(|hierarchy| hierarchy.slugify.as_ref()) {
            Some(slugify) => slugify.call(title.into()),
            None => slugify(title),
        }
    }
}

fn is_draft(doc: &Document) -> bool {
    match doc.get("_status") {
        Some(Value::Object(by_locale)) => by_locale.values().all(|status| status == "draft"),
        status => status.is_some_and(|status| status == "draft"),
    }
}

fn text(value: &Value) -> Option<Cow<'_, str>> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.into()),
        Value::Number(number) => Some(number.to_string().into()),
        _ => None,
    }
}

fn fallback_title(doc: &Document) -> String {
    doc.id()
        .map_or_else(|| "untitled".into(), |id: Id| id.to_string())
}
