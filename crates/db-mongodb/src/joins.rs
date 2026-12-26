use std::{cmp::Ordering, collections::HashSet, sync::Arc};

use cargohold_contracts::{
    Document as Data, Error, FieldKind, Joins, Relation, Result, SanitizedCollection,
    SanitizedJoin, Value, json,
};
use cargohold_query::field_by_path;
use mongodb::bson::{Bson, Document, doc};

use crate::{access::Access, query::Fields, schema::Model, sort::Sorting, values::from_bson};

const DEFAULT_LIMIT: i64 = 10;

#[derive(Debug)]
struct Target<'b> {
    model: &'b Model,
    foreign: String,
    matching: Vec<Document>,
}

#[derive(Debug)]
struct Place<'b> {
    path: String,
    locale: Option<&'b str>,
    group: Option<Translated>,
}

#[derive(Debug)]
struct Translated {
    group: String,
    locale: String,
    name: String,
}

#[derive(Debug)]
pub(crate) struct JoinPlan<'b> {
    place: Place<'b>,
    targets: Vec<Target<'b>>,
    ordered: Vec<Document>,
    keys: Document,
    limit: i64,
    page: i64,
    is_counted: bool,
    is_polymorphic: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct JoinArgs<'b> {
    pub collection: &'b SanitizedCollection,
    pub joins: Option<&'b Joins>,
    pub locale: Option<&'b str>,
    pub reads_drafts: bool,
    pub is_version: bool,
}

type Found = (Vec<Document>, i64);

fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

fn temporary(kind: &str, join: usize, target: usize) -> String {
    format!("__{kind}_{join}_{target}")
}

impl JoinPlan<'_> {
    fn end(&self) -> i64 {
        self.page.max(1) * self.limit
    }

    fn found(&self, target: &Target<'_>) -> Vec<Document> {
        let mut stages = target.matching.clone();
        stages.extend(self.ordered.clone());
        if self.limit > 0 {
            stages.push(doc! { "$limit": self.end() + 1 });
        }
        let mut kept = doc! { "_id": 1 };
        if self.is_polymorphic {
            kept.extend(self.keys.keys().map(|key| (key.clone(), 1.into())));
        }
        stages.push(doc! { "$project": kept });
        stages
    }

    pub fn stages(&self, index: usize, local: &str) -> Vec<Document> {
        let mut stages = Vec::new();
        for (target_index, target) in self.targets.iter().enumerate() {
            let lookup = |name: &str, pipeline: Vec<Document>| {
                doc! { "$lookup": {
                    "as": temporary(name, index, target_index),
                    "foreignField": &target.foreign,
                    "from": &target.model.collection,
                    "localField": local,
                    "pipeline": pipeline,
                } }
            };
            stages.push(lookup("join", self.found(target)));
            if self.is_counted {
                let mut pipeline = target.matching.clone();
                pipeline.push(doc! { "$count": "result" });
                stages.push(lookup("total", pipeline));
            }
        }
        stages
    }

    pub fn take(&self, index: usize, document: &mut Document) -> Vec<Found> {
        let mut take =
            |name: &str, target: usize| match document.remove(temporary(name, index, target)) {
                Some(Bson::Array(found)) => {
                    let found = found.into_iter().filter_map(|found| match found {
                        Bson::Document(found) => Some(found),
                        _ => None,
                    });
                    found.collect()
                }
                _ => Vec::new(),
            };
        let targets = 0..self.targets.len();
        targets
            .map(|target| (take("join", target), total(&take("total", target))))
            .collect()
    }

    pub fn attach(&self, data: &mut Data, found: Vec<Found>) {
        let count: i64 = found.iter().map(|(_, count)| count).sum();
        let mut documents: Vec<(&str, Document)> = Vec::new();
        for (target, (found, _)) in self.targets.iter().zip(found) {
            let slug = target.model.slug.as_str();
            documents.extend(found.into_iter().map(|document| (slug, document)));
        }
        if self.targets.len() > 1 {
            documents.sort_by(|(a_slug, a), (b_slug, b)| {
                let by_keys = self.keys.iter().map(|(path, direction)| {
                    let ascending = *direction != Bson::Int32(-1);
                    let (a, b) = match path.as_str() {
                        "relationTo" => (Bson::from(*a_slug), Bson::from(*b_slug)),
                        path => (
                            sort_value(a, path, ascending),
                            sort_value(b, path, ascending),
                        ),
                    };
                    let order = compare(&a, &b);
                    if ascending { order } else { order.reverse() }
                });
                let decided = by_keys.into_iter().find(|order| order.is_ne());
                decided.unwrap_or_else(|| a_slug.cmp(b_slug))
            });
        }
        let has_next_page = self.limit > 0 && documents.len() as i64 > self.end();
        let start = usize::try_from(self.end() - self.limit).unwrap_or(0);
        let length = match usize::try_from(self.limit) {
            Ok(limit) if limit > 0 => limit,
            _ => usize::MAX,
        };
        let documents = documents.into_iter().skip(start).take(length);
        let documents: Vec<Value> = documents
            .map(|(slug, mut document)| {
                let id = document.remove("_id").map_or(Value::Null, from_bson);
                if self.is_polymorphic {
                    json!({ "relationTo": slug, "value": id })
                } else {
                    id
                }
            })
            .collect();
        let mut joined = json!({ "docs": documents, "hasNextPage": has_next_page });
        if self.is_counted {
            joined["totalDocs"] = count.into();
        }
        for path in self.place.paths(data) {
            insert(data, &path, joined.clone());
        }
    }
}

impl Place<'_> {
    fn paths(&self, data: &Data) -> Vec<String> {
        let own = vec![self.path.clone()];
        let Some(Translated {
            group,
            locale,
            name,
        }) = &self.group
        else {
            return own;
        };
        let mut names = group.split('.');
        let first = names.next().and_then(|name| data.get(name));
        let Some(Value::Object(translations)) = names.fold(first, |found, name| found?.get(name))
        else {
            return own;
        };
        if translations.get(locale).is_some_and(Value::is_object) {
            return own;
        }
        let filled = translations.iter().filter(|(_, value)| value.is_object());
        let paths: Vec<String> = filled
            .map(|(locale, _)| format!("{group}.{locale}.{name}"))
            .collect();
        if paths.is_empty() { own } else { paths }
    }
}

fn insert(data: &mut Data, path: &str, value: Value) {
    let Some((name, rest)) = path.split_once('.') else {
        data.insert(path.into(), value);
        return;
    };
    let nested = data.entry(name).or_insert(Value::Null);
    if !nested.is_object() {
        *nested = Value::Object(Data::new());
    }
    if let Value::Object(nested) = nested {
        insert(nested, rest, value);
    }
}

pub(crate) fn total(found: &[Document]) -> i64 {
    match found.first().and_then(|found| found.get("result")) {
        Some(Bson::Int32(count)) => (*count).into(),
        Some(Bson::Int64(count)) => *count,
        _ => 0,
    }
}

fn values_at<'a>(value: &'a Bson, path: &str, found: &mut Vec<&'a Bson>) {
    match (value, path.split_once('.')) {
        (Bson::Array(items), _) => {
            for item in items {
                values_at(item, path, found);
            }
        }
        (value, _) if path.is_empty() => found.push(value),
        (Bson::Document(document), parts) => {
            let (name, rest) = parts.unwrap_or((path, ""));
            if let Some(value) = document.get(name) {
                values_at(value, rest, found);
            }
        }
        _ => {}
    }
}

fn sort_value(document: &Document, path: &str, ascending: bool) -> Bson {
    let (name, rest) = path.split_once('.').unwrap_or((path, ""));
    let mut found = Vec::new();
    if let Some(value) = document.get(name) {
        values_at(value, rest, &mut found);
    }
    let found = found.into_iter();
    let value = if ascending {
        found.min_by(|a, b| compare(a, b))
    } else {
        found.max_by(|a, b| compare(a, b))
    };
    value.cloned().unwrap_or(Bson::Null)
}

fn compare(a: &Bson, b: &Bson) -> Ordering {
    let rank = |value: &Bson| match value {
        Bson::Null | Bson::Undefined => 0,
        Bson::Double(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Decimal128(_) => 1,
        Bson::String(_) | Bson::Symbol(_) => 2,
        Bson::Document(_) => 3,
        Bson::Array(_) => 4,
        Bson::ObjectId(_) => 5,
        Bson::Boolean(_) => 6,
        Bson::DateTime(_) => 7,
        _ => 8,
    };
    let number = |value: &Bson| match value {
        Bson::Double(value) => *value,
        Bson::Int32(value) => f64::from(*value),
        Bson::Int64(value) => *value as f64,
        _ => f64::NAN,
    };
    match (a, b) {
        (Bson::String(a), Bson::String(b)) => a.cmp(b),
        (Bson::ObjectId(a), Bson::ObjectId(b)) => a.bytes().cmp(&b.bytes()),
        (Bson::Boolean(a), Bson::Boolean(b)) => a.cmp(b),
        (Bson::DateTime(a), Bson::DateTime(b)) => a.cmp(b),
        (a, b) if rank(a) == 1 && rank(b) == 1 => number(a).total_cmp(&number(b)),
        (a, b) => rank(a).cmp(&rank(b)),
    }
}

impl<'a> Access<'a> {
    pub async fn joins<'b>(
        &'b self,
        args: JoinArgs<'b>,
        projection: Option<&Document>,
    ) -> Result<Vec<JoinPlan<'b>>> {
        let requested = match args.joins {
            Some(Joins::Disabled) => return Ok(Vec::new()),
            Some(Joins::Paths(paths)) => Some(paths),
            None => None,
        };
        let single = args.collection.joins.values().flatten();
        let mut plans = Vec::new();
        for join in args.collection.polymorphic_joins.iter().chain(single) {
            let query = match requested.and_then(|paths| paths.get(&join.join_path)) {
                Some(None) => continue,
                Some(Some(query)) => query.clone(),
                None => Default::default(),
            };
            let version = if args.is_version { "version." } else { "" };
            let as_path = format!("{version}{}", join.join_path);
            if let Some(projection) = projection
                && !projection.keys().any(|path| {
                    let rest = as_path.strip_prefix(path.as_str());
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
                })
            {
                continue;
            }
            for place in self.join_places(&args, join) {
                plans.push(self.join(&args, join, place, &query).await?);
            }
        }
        Ok(plans)
    }

    fn join_places<'b>(&'b self, args: &JoinArgs<'b>, join: &SanitizedJoin) -> Vec<Place<'b>> {
        let config = self.config();
        let default = config.localization.as_ref();
        let default = default.map(|localization| localization.default_locale.as_str());
        let locale = args.locale.filter(|locale| !matches!(*locale, "all" | "*"));
        let fields = &args.collection.flattened_fields;
        let found = field_by_path(config, fields, &join.join_path, false);
        match (found, default) {
            (Some(found), Some(default)) if found.has_localized => {
                let locales: Vec<&str> = match args.locale {
                    Some("all" | "*") => self.locales().iter().map(String::as_str).collect(),
                    _ => vec![locale.unwrap_or(default)],
                };
                let group = found.localized_path.split_once(".<locale>.");
                let group = group.filter(|_| locales.len() == 1);
                let place = |locale: &'b str| Place {
                    path: found.localized_path.replace("<locale>", locale),
                    locale: Some(locale),
                    group: group.map(|(group, name)| Translated {
                        group: group.into(),
                        locale: locale.into(),
                        name: name.into(),
                    }),
                };
                locales.into_iter().map(place).collect()
            }
            _ => vec![Place {
                path: join.join_path.clone(),
                locale: locale.or(default),
                group: None,
            }],
        }
    }

    async fn join<'b>(
        &'b self,
        args: &JoinArgs<'b>,
        join: &SanitizedJoin,
        place: Place<'b>,
        query: &cargohold_contracts::Join,
    ) -> Result<JoinPlan<'b>> {
        let FieldKind::Join(field) = &join.field.kind else {
            return Err(Error::internal("Relationship field was not found"));
        };
        let locale = place.locale;
        let is_polymorphic = matches!(field.collection, Relation::Many(_));
        let mut collections = Vec::new();
        for slug in field.collection.collections() {
            let found = self.config().collection(slug).ok_or_else(|| {
                Error::internal(format!("Collection config for {slug} was not found"))
            })?;
            collections.push(found);
        }
        let mut names = HashSet::new();
        let all = collections
            .iter()
            .flat_map(|collection| &collection.flattened_fields);
        let all = all.filter(|field| field.name().is_none_or(|name| names.insert(name)));
        let all: Vec<_> = all.cloned().collect();
        let fallback = match collections.as_slice() {
            [only] if !is_polymorphic => &only.default_sort,
            _ => &args.collection.default_sort,
        };
        let given = query.sort.as_ref().filter(|sort| !sort.is_empty());
        let sort = given.or(field.default_sort.as_ref()).or(fallback.as_ref());
        let sorting = Sorting {
            locale,
            has_timestamps: true,
            is_version: false,
            is_join: !self.storage.behavior.joins_by_queries,
        };
        let shared = Fields {
            list: &all,
            id: crate::schema::IdKind::ObjectId,
            collection: None,
            is_shared: true,
        };
        let order = self.order(shared, sort, sorting);
        let mut keys = order.keys;
        if is_polymorphic {
            keys.insert("relationTo", 1);
        }
        if !keys.contains_key("_id") {
            keys.insert("_id", 1);
        }
        let mut ordered = order.lookups;
        ordered.push(doc! { "$sort": keys.clone() });
        let mut targets = Vec::with_capacity(collections.len());
        for collection in collections {
            let models = &self.storage.models;
            let own = models.collection(&collection.slug)?;
            let reads_draft = (args.reads_drafts || args.is_version) && has_drafts(collection);
            let model: &Arc<Model> = if reads_draft {
                models.collection_versions(&collection.slug)?
            } else {
                own
            };
            let mut matching = Vec::new();
            if reads_draft {
                matching.push(doc! { "$match": { "latest": true } });
                matching.push(doc! { "$replaceRoot": {
                    "newRoot": { "$mergeObjects": ["$version", { "_id": "$parent" }] },
                } });
            }
            let on = field_by_path(self.config(), &own.fields, &field.on, false)
                .ok_or_else(|| Error::internal("Relationship field was not found"))?;
            let mut foreign = self.localized(&on.localized_path, locale);
            let relation = on.field.relation_to();
            if relation.is_some_and(Relation::is_polymorphic) {
                let to = format!("{foreign}.relationTo");
                matching.push(doc! { "$match": { to: &args.collection.slug } });
                foreign.push_str(".value");
            }
            if is_polymorphic {
                let slug = doc! { "$literal": &collection.slug };
                matching.push(doc! { "$addFields": { "relationTo": slug } });
            }
            let fields = Fields {
                list: &own.fields,
                id: own.id,
                collection: None,
                is_shared: is_polymorphic,
            };
            if let Some(filter) = &query.filter {
                let filter = self.filter(fields, locale, filter).await?;
                if !filter.is_empty() {
                    matching.push(doc! { "$match": filter });
                }
            }
            if reads_draft {
                foreign = format!("version.{foreign}");
            }
            targets.push(Target {
                model,
                foreign,
                matching,
            });
        }
        Ok(JoinPlan {
            place,
            targets,
            ordered,
            keys,
            limit: query
                .limit
                .or(field.default_limit)
                .unwrap_or(DEFAULT_LIMIT)
                .max(0),
            page: query.page.unwrap_or(1).max(1),
            is_counted: query.count,
            is_polymorphic,
        })
    }

    pub async fn resolve_join(&self, plan: &JoinPlan<'_>, id: &Bson) -> Result<Vec<Found>> {
        let mut found = Vec::with_capacity(plan.targets.len());
        for target in &plan.targets {
            let own = doc! { "$match": { &target.foreign: id } };
            let mut pipeline = vec![own.clone()];
            pipeline.extend(plan.found(target));
            let documents = self.aggregate(target.model, &pipeline, None).await?;
            let mut count = 0;
            if plan.is_counted {
                let mut pipeline = vec![own];
                pipeline.extend(target.matching.clone());
                pipeline.push(doc! { "$count": "result" });
                count = total(&self.aggregate(target.model, &pipeline, None).await?);
            }
            found.push((documents, count));
        }
        Ok(found)
    }
}
