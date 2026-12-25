use std::collections::{HashMap, HashSet};

use cargohold_contracts::{
    ActivityDocs, BoxFuture, Document, Error, Find, GetActivityWidgetDocs, Id, Label, Req, Result,
    Select, Value, document, field, json,
};
use cargohold_hooks::join_all;
use tracing::error;

use crate::{component::panel, join::both, preferences, thumbnail, url, version_status};

const PAGE_SIZE: i64 = 8;

struct Reference {
    slug: String,
    id: Id,
    viewed_at: Option<Value>,
}

type Key = (String, String);

impl Reference {
    fn key(&self) -> Key {
        (self.slug.clone(), self.id.to_string())
    }
}

fn references(preference: Option<&Value>) -> Vec<Reference> {
    let items = preference.and_then(|value| value.get("items")?.as_array());
    let mut known = HashSet::new();
    let references = items.into_iter().flatten().filter_map(|item| {
        Some(Reference {
            slug: item.get("collectionSlug")?.as_str()?.into(),
            id: Id::from_value(item.get("id")?)?,
            viewed_at: item.get("viewedAt").cloned(),
        })
    });
    references
        .filter(|reference| known.insert(reference.key()))
        .collect()
}

fn by_collection<'a>(
    references: impl IntoIterator<Item = &'a Reference>,
) -> Vec<(&'a str, Vec<Id>)> {
    let mut groups: Vec<(&str, Vec<Id>)> = Vec::new();
    for reference in references {
        match groups.iter_mut().find(|(slug, _)| *slug == reference.slug) {
            Some((_, ids)) => ids.push(reference.id.clone()),
            None => groups.push((&reference.slug, vec![reference.id.clone()])),
        }
    }
    groups
}

fn find(slug: &str, ids: &[Id], depth: i64) -> Find {
    Find::new(slug)
        .depth(depth)
        .disable_errors(true)
        .draft(true)
        .limit(ids.len() as i64)
        .pagination(false)
        .sort("id")
        .filter(field("id").is_in(json!(ids)))
}

fn key_of(slug: &str, doc: &Document) -> Option<Key> {
    let id = Id::from_value(doc.get("id")?)?;
    Some((slug.into(), id.to_string()))
}

async fn available(req: &Req, references: &[Reference]) -> Result<HashSet<Key>> {
    let queries = by_collection(references).into_iter().map(|(slug, ids)| {
        Box::pin(async move {
            let find = find(slug, &ids, 0).select(Select::include(["id"]));
            let found = req.cms.operations.read.find(req.clone(), find).await?;
            let keys = found.docs.iter().filter_map(|doc| key_of(slug, doc));
            Ok(keys.collect::<Vec<_>>())
        }) as BoxFuture<'_, _>
    });
    Ok(join_all(queries).await?.into_iter().flatten().collect())
}

fn item(req: &Req, slug: &str, doc: &Document) -> Option<Document> {
    let collection = req.cms.config.collection(slug)?;
    let admin = &collection.admin;
    let id = Id::from_value(doc.get("id")?)?;
    let title_path = admin.use_as_title.as_deref().unwrap_or("id");
    let mut names = title_path.split('.');
    let title = doc.get(names.next()?);
    let title = names.fold(title, |value, name| value?.get(name));
    let title = title
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty());
    let status = ["_displayStatus", "_status"].into_iter();
    let status = status
        .filter_map(|key| doc.get(key)?.as_str())
        .find(|status| !status.is_empty());
    let status_label = match status {
        Some(status @ ("draft" | "changed" | "published")) => {
            Some(req.t(&format!("version:{status}")))
        }
        _ => None,
    };
    let labels = collection.labels.as_ref();
    let mut item = document! {
        "id": id,
        "collectionSlug": slug,
        "href": url::admin(
            &req.cms.config,
            &format!("/collections/{slug}/{}", url::encode(&id.to_string())),
        ),
        "isChanged": status == Some("changed"),
        "isDraft": status == Some("draft"),
        "title": title.map_or_else(|| id.to_string(), str::to_owned),
        "typeLabel": labels.and_then(|labels| labels.plural.resolve(&req.i18n)),
    };
    let updated = doc.get("updatedAt").cloned();
    let optional = [
        ("dateTime", updated.clone()),
        ("statusLabel", status_label.map(Value::from)),
        (
            "thumbnailURL",
            thumbnail::url(doc, admin.use_as_thumbnail.as_deref()).map(Value::from),
        ),
        ("updatedAt", updated),
    ];
    for (key, value) in optional {
        if let Some(value) = value.filter(|value| !value.is_null()) {
            item.insert(key.into(), value);
        }
    }
    Some(item)
}

async fn load(req: &Req, references: &[Reference]) -> Result<HashMap<Key, Document>> {
    let queries = by_collection(references).into_iter().map(|(slug, ids)| {
        Box::pin(async move {
            let collection = req.cms.collection(slug)?;
            let admin = &collection.admin;
            let mut select = document! { "id": true, "_status": true, "updatedAt": true };
            let title = admin.use_as_title.as_deref().unwrap_or("id");
            let title = title.split('.').next().unwrap_or(title);
            let has_width = collection.upload.is_enabled().then_some("width");
            let names = [Some(title), admin.use_as_thumbnail.as_deref(), has_width];
            for name in names.into_iter().flatten() {
                select.insert(name.into(), true.into());
            }
            let mut find = find(slug, &ids, 1).select(thumbnail::select(collection, select));
            find.populate = thumbnail::populate(req, collection);
            let mut found = req.cms.operations.read.find(req.clone(), find).await?;
            version_status::add(req, collection, &mut found.docs).await;
            let items = found.docs.iter().filter_map(|doc| {
                let item = item(req, slug, doc)?;
                Some((key_of(slug, doc)?, item))
            });
            Ok(items.collect::<Vec<_>>())
        }) as BoxFuture<'_, _>
    });
    Ok(join_all(queries).await?.into_iter().flatten().collect())
}

pub(crate) async fn docs(req: &Req, args: GetActivityWidgetDocs) -> Result<ActivityDocs> {
    if !(1..=100).contains(&args.limit) || args.page < 1 {
        return Err(Error::internal("Invalid dashboard page"));
    }
    let is_pinned = match args.kind.as_str() {
        "pinned" => true,
        "recents" => false,
        _ => return Err(Error::internal("Invalid activity document type")),
    };
    let key = if is_pinned {
        preferences::PINNED
    } else {
        preferences::RECENTLY_VIEWED
    };
    let stored = preferences::get(req, key).await?;
    let mut references = references(stored.as_ref());
    references.retain(|reference| {
        let collection = req.cms.config.collection(&reference.slug);
        let is_excluded = !is_pinned && args.excluded_collections.contains(&reference.slug);
        !is_excluded
            && collection
                .is_some_and(|collection| !matches!(collection.admin.group, Some(Label::Hidden)))
    });
    let available = available(req, &references).await?;
    references.retain(|reference| available.contains(&reference.key()));
    let total = references.len() as i64;
    let places = total + i64::from(is_pinned && args.should_include_pin_placeholder);
    let last_page = (places + args.limit - 1).div_euclid(args.limit).max(1);
    let page = args.page.min(last_page);
    let skipped = usize::try_from((page - 1) * args.limit).unwrap_or(usize::MAX);
    let shown = usize::try_from(args.limit).unwrap_or_default();
    let references: Vec<_> = references.into_iter().skip(skipped).take(shown).collect();
    let mut documents = load(req, &references).await?;
    let items = references.iter().filter_map(|reference| {
        let mut item = documents.remove(&reference.key())?;
        if !is_pinned {
            item.shift_remove("dateTime");
            if let Some(viewed_at) = &reference.viewed_at {
                item.insert("dateTime".into(), viewed_at.clone());
                item.insert("viewedAt".into(), viewed_at.clone());
            }
        }
        Some(item)
    });
    Ok(ActivityDocs {
        items: items.collect(),
        page,
        total_docs: total,
    })
}

pub(crate) async fn widget(req: &Req, data: &Document) -> cargohold_contracts::Element {
    let excluded = data.get("excludedCollections").and_then(Value::as_array);
    let excluded: Option<Vec<String>> = excluded.map(|slugs| {
        let slugs = slugs.iter().filter_map(Value::as_str);
        slugs.map(str::to_owned).collect()
    });
    let page = |kind: &'static str| {
        let args = GetActivityWidgetDocs {
            excluded_collections: excluded.clone().unwrap_or_default(),
            limit: PAGE_SIZE,
            page: 1,
            should_include_pin_placeholder: false,
            kind: kind.into(),
        };
        async move {
            match docs(req, args).await {
                Ok(docs) => Some(docs),
                Err(error) => {
                    error!("Failed to load {kind} dashboard documents: {error}");
                    None
                }
            }
        }
    };
    let (pinned, recents) = both(page("pinned"), page("recents")).await;
    let mut pages = Document::new();
    for (kind, page) in [("pinned", pinned), ("recents", recents)] {
        if let Some(page) = page {
            pages.insert(kind.into(), json!(page));
        }
    }
    let mut widget = panel("ActivityWidget").prop("initialPages", pages);
    if let Some(excluded) = excluded {
        widget = widget.prop("excludedCollections", json!(excluded));
    }
    widget
}
