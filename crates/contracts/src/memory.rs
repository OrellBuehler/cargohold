use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_trait::async_trait;

use crate::{
    Clause, Database, DatabaseAdapter, DistinctPage, Document, DocumentExt, Error, Id, IdType,
    KvAdapter, KvStore, Operator, Page, PageInfo, Result, SanitizedConfig, Sort, TotalDocs, Value,
    Where,
    db::{
        Count, CountGlobalVersions, Create, CreateGlobal, CreateGlobalVersion, CreateVersion,
        DbContext, DeleteGlobalVersions, DeleteMany, DeleteOne, DeleteVersions, DropDatabase, Find,
        FindDistinct, FindGlobal, FindGlobalVersions, FindOne, PushSchema, PushedSchema, Reset,
        UpdateGlobal, UpdateGlobalVersion, UpdateJobs, UpdateMany, UpdateOne, UpdateVersion,
        Upsert,
    },
    document, field, now_iso,
};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Memory;

#[async_trait]
impl DatabaseAdapter for Memory {
    fn name(&self) -> &str {
        "memory"
    }

    fn default_id_type(&self) -> IdType {
        IdType::Number
    }

    fn allow_id_on_create(&self) -> bool {
        false
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        Ok(Arc::new(MemoryDatabase {
            config,
            tables: Mutex::default(),
        }))
    }
}

#[derive(Clone, Debug, Default)]
struct Table {
    last_id: i64,
    docs: Vec<Document>,
}

pub struct MemoryDatabase {
    config: Arc<SanitizedConfig>,
    tables: Mutex<HashMap<String, Table>>,
}

struct Search<'a> {
    table: String,
    filter: &'a Where,
    locale: Option<&'a str>,
    sort: Option<&'a Sort>,
    limit: Option<i64>,
    page: Option<i64>,
    pagination: bool,
    skip: Option<i64>,
}

impl MemoryDatabase {
    fn timestamps(&self, collection: &str) -> bool {
        self.config
            .collection(collection)
            .is_none_or(|collection| collection.timestamps)
    }

    fn insert(&self, table: String, id: Option<Id>, mut doc: Document, stamp: bool) -> Document {
        let mut tables = lock(&self.tables);
        let table = tables.entry(table).or_default();
        let id = id.unwrap_or_else(|| {
            table.last_id += 1;
            Id::Number(table.last_id)
        });
        if let Id::Number(number) = id {
            table.last_id = table.last_id.max(number);
        }
        doc.shift_remove("id");
        doc.shift_insert(0, "id".into(), id.into());
        if stamp {
            let now = now_iso();
            for key in ["updatedAt", "createdAt"] {
                if doc.get(key).is_none_or(Value::is_null) {
                    doc.insert(key.into(), now.clone().into());
                }
            }
        }
        table.docs.push(doc.clone());
        doc
    }

    fn select(&self, table: &str, filter: &Where, locale: Option<&str>) -> Result<Vec<Document>> {
        let tables = lock(&self.tables);
        let mut found = Vec::new();
        for doc in tables.get(table).map_or(&[][..], |table| &table.docs) {
            if matches(filter, doc, locale)? {
                found.push(doc.clone());
            }
        }
        Ok(found)
    }

    fn page(&self, search: &Search<'_>) -> Result<Page> {
        let mut docs = self.select(&search.table, search.filter, search.locale)?;
        sort_docs(&mut docs, search.sort, search.locale);
        let total = docs.len();
        let limit = usize::try_from(search.limit.unwrap_or(0)).unwrap_or(0);
        let page = search.page.unwrap_or(1).max(1);
        let skip = search.skip.and_then(|skip| usize::try_from(skip).ok());
        let start = skip.unwrap_or_else(|| usize::try_from(page - 1).unwrap_or(0) * limit);
        let docs: Vec<_> = docs
            .into_iter()
            .skip(start)
            .take(if limit > 0 { limit } else { usize::MAX })
            .collect();
        let limit = search.limit.unwrap_or(0);
        let info = if search.pagination && limit > 0 {
            PageInfo::new(count(total), limit, page)
        } else {
            PageInfo::unpaged(count(docs.len()), limit, page)
        };
        Ok(Page { docs, info })
    }

    fn change(
        &self,
        table: &str,
        filter: &Where,
        locale: Option<&str>,
        limit: usize,
        data: &Document,
        stamp: bool,
    ) -> Result<Vec<Document>> {
        let mut tables = lock(&self.tables);
        let mut changed = Vec::new();
        for doc in tables.get_mut(table).into_iter().flat_map(|t| &mut t.docs) {
            if changed.len() == limit {
                break;
            }
            if !matches(filter, doc, locale)? {
                continue;
            }
            let kept: Vec<_> = ["id", "updatedAt"]
                .into_iter()
                .filter(|key| *key == "id" || data.get(*key).is_some_and(Value::is_null))
                .filter_map(|key| Some((key.to_owned(), doc.get(key)?.clone())))
                .collect();
            merge(doc, data);
            doc.extend(kept);
            if stamp && !data.contains_key("updatedAt") {
                doc.insert("updatedAt".into(), now_iso().into());
            }
            changed.push(doc.clone());
        }
        Ok(changed)
    }

    fn remove(&self, table: &str, filter: &Where, limit: usize) -> Result<Vec<Document>> {
        let mut tables = lock(&self.tables);
        let Some(table) = tables.get_mut(table) else {
            return Ok(Vec::new());
        };
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        for doc in std::mem::take(&mut table.docs) {
            if removed.len() < limit && matches(filter, &doc, None)? {
                removed.push(doc);
            } else {
                kept.push(doc);
            }
        }
        table.docs = kept;
        Ok(removed)
    }

    fn save_version(&self, table: String, version: VersionRow) -> Document {
        let latest_of = |doc: &Document| doc.get("parent") == version.parent.as_ref();
        for doc in lock(&self.tables)
            .get_mut(&table)
            .into_iter()
            .flat_map(|table| &mut table.docs)
            .filter(|doc| latest_of(doc))
        {
            doc.insert("latest".into(), Value::Null);
        }
        let mut doc = document! {
            "version": version.data,
            "createdAt": version.created_at,
            "updatedAt": version.updated_at,
            "latest": true,
        };
        if let Some(parent) = version.parent {
            doc.insert("parent".into(), parent);
        }
        if version.autosave {
            doc.insert("autosave".into(), true.into());
        }
        if version.snapshot {
            doc.insert("snapshot".into(), true.into());
        }
        if let Some(locale) = version.published_locale {
            doc.insert("publishedLocale".into(), locale.into());
        }
        self.insert(table, None, doc, false)
    }
}

struct VersionRow {
    parent: Option<Value>,
    data: Document,
    created_at: String,
    updated_at: String,
    autosave: bool,
    snapshot: bool,
    published_locale: Option<String>,
}

fn versions_of(slug: &str) -> String {
    format!("_{slug}_v")
}

fn with_type(slug: &str, mut doc: Document) -> Document {
    doc.insert("globalType".into(), slug.into());
    doc
}

fn global(slug: &str) -> String {
    format!("global:{slug}")
}

fn by_id(id: Option<&Id>, filter: &Where) -> Where {
    match id {
        Some(id) => crate::field("id").equals(id.clone()),
        None => filter.clone(),
    }
}

fn count(items: usize) -> i64 {
    i64::try_from(items).unwrap_or(i64::MAX)
}

fn first<T>(items: Vec<T>) -> Option<T> {
    items.into_iter().next()
}

#[async_trait]
impl Database for MemoryDatabase {
    fn name(&self) -> &str {
        "memory"
    }

    fn default_id_type(&self) -> IdType {
        IdType::Number
    }

    async fn create(&self, _ctx: &DbContext, args: Create) -> Result<Document> {
        let stamp = self.timestamps(&args.collection);
        let id = args.custom_id.or_else(|| {
            self.config
                .collection(&args.collection)?
                .custom_id_type
                .and(Id::from_value(args.data.get("id")?))
        });
        Ok(self.insert(args.collection, id, args.data, stamp))
    }

    async fn find(&self, _ctx: &DbContext, args: Find) -> Result<Page> {
        self.page(&Search {
            filter: &args.filter,
            locale: args.locale.as_deref(),
            sort: args.sort.as_ref(),
            limit: args.limit,
            page: args.page,
            pagination: args.pagination,
            skip: args.skip,
            table: args.collection,
        })
    }

    async fn find_one(&self, _ctx: &DbContext, args: FindOne) -> Result<Option<Document>> {
        self.select(&args.collection, &args.filter, args.locale.as_deref())
            .map(first)
    }

    async fn find_distinct(&self, _ctx: &DbContext, args: FindDistinct) -> Result<DistinctPage> {
        let locale = args.locale.as_deref();
        let mut docs = self.select(&args.collection, &args.filter, locale)?;
        let sort = args.sort.unwrap_or_else(|| args.field.as_str().into());
        sort_docs(&mut docs, Some(&sort), locale);
        let mut values: Vec<Document> = Vec::new();
        for doc in &docs {
            for value in values_at(doc, &args.field, locale) {
                let value = document! { args.field.clone(): value };
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        let total = count(values.len());
        let limit = args.limit.unwrap_or(0);
        let page = args.page.unwrap_or(1).max(1);
        let Ok(size @ 1..) = usize::try_from(limit) else {
            return Ok(DistinctPage {
                values,
                info: PageInfo::unpaged(total, limit, 1),
            });
        };
        Ok(DistinctPage {
            values: values
                .into_iter()
                .skip(usize::try_from(page - 1).unwrap_or(0) * size)
                .take(size)
                .collect(),
            info: PageInfo::new(total, limit, page),
        })
    }

    async fn find_document_locks(&self, ctx: &DbContext, args: Find) -> Result<Page> {
        self.find(ctx, args).await
    }

    async fn query_drafts(&self, _ctx: &DbContext, args: Find) -> Result<Page> {
        let filter = args.filter.and(crate::field("latest").equals(true));
        let page = self.page(&Search {
            table: versions_of(&args.collection),
            filter: &filter,
            locale: args.locale.as_deref(),
            sort: args.sort.as_ref(),
            limit: args.limit,
            page: args.page,
            pagination: args.pagination,
            skip: args.skip,
        })?;
        Ok(Page {
            docs: page
                .docs
                .into_iter()
                .map(|mut version| {
                    let mut doc = match version.shift_remove("version") {
                        Some(Value::Object(doc)) => doc,
                        _ => Document::new(),
                    };
                    doc.shift_remove("id");
                    doc.extend(version.shift_remove("parent").map(|id| ("id".into(), id)));
                    doc
                })
                .collect(),
            info: page.info,
        })
    }

    async fn count(&self, _ctx: &DbContext, args: Count) -> Result<TotalDocs> {
        let docs = self.select(&args.collection, &args.filter, args.locale.as_deref())?;
        Ok(TotalDocs {
            total_docs: count(docs.len()),
        })
    }

    async fn update_one(&self, _ctx: &DbContext, args: UpdateOne) -> Result<Option<Document>> {
        self.change(
            &args.collection,
            &by_id(args.id.as_ref(), &args.filter),
            args.locale.as_deref(),
            1,
            &args.data,
            self.timestamps(&args.collection),
        )
        .map(first)
    }

    async fn update_many(
        &self,
        _ctx: &DbContext,
        args: UpdateMany,
    ) -> Result<Option<Vec<Document>>> {
        self.change(
            &args.collection,
            &args.filter,
            args.locale.as_deref(),
            match args.limit {
                Some(limit @ 1..) => usize::try_from(limit).unwrap_or(usize::MAX),
                _ => usize::MAX,
            },
            &args.data,
            self.timestamps(&args.collection),
        )
        .map(|docs| args.returning.then_some(docs))
    }

    async fn update_jobs(
        &self,
        _ctx: &DbContext,
        args: UpdateJobs,
    ) -> Result<Option<Vec<Document>>> {
        const JOBS: &str = "payload-jobs";
        let limit = match (&args.id, args.limit) {
            (Some(_), _) => 1,
            (None, Some(limit @ 1..)) => usize::try_from(limit).unwrap_or(usize::MAX),
            _ => usize::MAX,
        };
        let filter = match args.id {
            Some(id) => field("id").equals(id),
            None => args.filter,
        };
        let mut found = self.select(JOBS, &filter, None)?;
        sort_docs(&mut found, args.sort.as_ref(), None);
        let mut updated = Vec::new();
        for job in found.iter().take(limit).filter_map(DocumentExt::id) {
            let filter = field("id").equals(job).and(filter.clone());
            updated.extend(self.change(JOBS, &filter, None, 1, &args.data, true)?);
        }
        Ok(args.returning.then_some(updated))
    }

    async fn upsert(&self, ctx: &DbContext, args: Upsert) -> Result<Document> {
        let update = UpdateOne::new(args.collection.clone(), args.data.clone()).filter(args.filter);
        match self.update_one(ctx, update).await? {
            Some(doc) => Ok(doc),
            None => {
                self.create(ctx, Create::new(args.collection, args.data))
                    .await
            }
        }
    }

    async fn delete_one(&self, _ctx: &DbContext, args: DeleteOne) -> Result<Option<Document>> {
        self.remove(&args.collection, &args.filter, 1).map(first)
    }

    async fn delete_many(&self, _ctx: &DbContext, args: DeleteMany) -> Result<()> {
        self.remove(&args.collection, &args.filter, usize::MAX)?;
        Ok(())
    }

    async fn create_version(&self, _ctx: &DbContext, args: CreateVersion) -> Result<Document> {
        Ok(self.save_version(
            versions_of(&args.collection_slug),
            VersionRow {
                parent: Some(args.parent.into()),
                data: args.version_data,
                created_at: args.created_at,
                updated_at: args.updated_at,
                autosave: args.autosave,
                snapshot: args.snapshot,
                published_locale: args.published_locale,
            },
        ))
    }

    async fn find_versions(&self, ctx: &DbContext, mut args: Find) -> Result<Page> {
        args.collection = versions_of(&args.collection);
        self.find(ctx, args).await
    }

    async fn count_versions(&self, ctx: &DbContext, mut args: Count) -> Result<TotalDocs> {
        args.collection = versions_of(&args.collection);
        self.count(ctx, args).await
    }

    async fn update_version(
        &self,
        _ctx: &DbContext,
        args: UpdateVersion,
    ) -> Result<Option<Document>> {
        self.change(
            &versions_of(&args.collection),
            &by_id(args.id.as_ref(), &args.filter),
            args.locale.as_deref(),
            1,
            &args.version_data,
            false,
        )
        .map(first)
    }

    async fn delete_versions(&self, _ctx: &DbContext, args: DeleteVersions) -> Result<()> {
        self.remove(&versions_of(&args.collection), &args.filter, usize::MAX)?;
        Ok(())
    }

    async fn find_global(&self, _ctx: &DbContext, args: FindGlobal) -> Result<Option<Document>> {
        let found = self.select(&global(&args.slug), &args.filter, args.locale.as_deref())?;
        Ok(first(found).map(|doc| with_type(&args.slug, doc)))
    }

    async fn create_global(&self, _ctx: &DbContext, args: CreateGlobal) -> Result<Document> {
        let created = self.insert(global(&args.slug), None, args.data, true);
        Ok(with_type(&args.slug, created))
    }

    async fn update_global(&self, _ctx: &DbContext, args: UpdateGlobal) -> Result<Document> {
        let table = global(&args.slug);
        let changed = self.change(&table, &Where::default(), None, 1, &args.data, true)?;
        let updated = first(changed).unwrap_or_else(|| self.insert(table, None, args.data, true));
        Ok(with_type(&args.slug, updated))
    }

    async fn create_global_version(
        &self,
        _ctx: &DbContext,
        args: CreateGlobalVersion,
    ) -> Result<Document> {
        Ok(self.save_version(
            versions_of(&global(&args.global_slug)),
            VersionRow {
                parent: None,
                data: args.version_data,
                created_at: args.created_at,
                updated_at: args.updated_at,
                autosave: args.autosave,
                snapshot: args.snapshot,
                published_locale: args.published_locale,
            },
        ))
    }

    async fn find_global_versions(
        &self,
        _ctx: &DbContext,
        args: FindGlobalVersions,
    ) -> Result<Page> {
        self.page(&Search {
            table: versions_of(&global(&args.global)),
            filter: &args.filter,
            locale: args.locale.as_deref(),
            sort: args.sort.as_ref(),
            limit: args.limit,
            page: args.page,
            pagination: args.pagination,
            skip: args.skip,
        })
    }

    async fn count_global_versions(
        &self,
        ctx: &DbContext,
        args: CountGlobalVersions,
    ) -> Result<TotalDocs> {
        let table = versions_of(&global(&args.global));
        self.count(ctx, Count::new(table).filter(args.filter)).await
    }

    async fn update_global_version(
        &self,
        _ctx: &DbContext,
        args: UpdateGlobalVersion,
    ) -> Result<Option<Document>> {
        self.change(
            &versions_of(&global(&args.global)),
            &by_id(args.id.as_ref(), &args.filter),
            args.locale.as_deref(),
            1,
            &args.version_data,
            false,
        )
        .map(first)
    }

    async fn delete_global_versions(
        &self,
        _ctx: &DbContext,
        args: DeleteGlobalVersions,
    ) -> Result<()> {
        let table = versions_of(&global(&args.global_slug));
        self.remove(&table, &args.filter, usize::MAX)?;
        Ok(())
    }

    async fn reset(&self, _ctx: &DbContext, _args: Reset) -> Result<()> {
        lock(&self.tables).clear();
        Ok(())
    }

    async fn drop_database(&self, _ctx: &DbContext, _args: DropDatabase) -> Result<()> {
        lock(&self.tables).clear();
        Ok(())
    }

    async fn push_schema(&self, _ctx: &DbContext, _args: PushSchema) -> Result<PushedSchema> {
        Ok(PushedSchema::default())
    }
}

fn merge(doc: &mut Document, data: &Document) {
    for (key, value) in data {
        if let Some(step) = value.get("$inc").and_then(Value::as_i64) {
            let number = doc.get(key).and_then(Value::as_i64).unwrap_or(0);
            doc.insert(key.clone(), (number + step).into());
            continue;
        }
        if let Some(pushed) = value.get("$push") {
            let mut items = match doc.shift_remove(key) {
                Some(Value::Array(items)) => items,
                _ => Vec::new(),
            };
            match pushed {
                Value::Array(pushed) => items.extend(pushed.clone()),
                pushed => items.push(pushed.clone()),
            }
            doc.insert(key.clone(), items.into());
            continue;
        }
        match (doc.get_mut(key), value) {
            (Some(Value::Object(old)), Value::Object(new)) => merge(old, new),
            _ => {
                doc.insert(key.clone(), value.clone());
            }
        }
    }
}

fn values_at<'a>(doc: &'a Document, path: &str, locale: Option<&str>) -> Vec<&'a Value> {
    let mut segments = path.split('.');
    let mut values: Vec<&Value> = segments
        .next()
        .and_then(|name| doc.get(name))
        .into_iter()
        .collect();
    let localized = |value: &'a Value| {
        locale
            .and_then(|locale| value.as_object()?.get(locale))
            .unwrap_or(value)
    };
    let flatten = |values: Vec<&'a Value>| -> Vec<&'a Value> {
        values
            .into_iter()
            .flat_map(|value| match localized(value) {
                Value::Array(items) => items.iter().collect(),
                value => vec![value],
            })
            .collect()
    };
    values = flatten(values);
    for segment in segments {
        values = flatten(
            values
                .into_iter()
                .filter_map(|value| value.as_object()?.get(segment))
                .collect(),
        );
    }
    values
}

fn sort_docs(docs: &mut [Document], sort: Option<&Sort>, locale: Option<&str>) {
    let default = Sort(vec!["-createdAt".into(), "-id".into()]);
    let sort = sort.filter(|sort| !sort.is_empty()).unwrap_or(&default);
    docs.sort_by(|a, b| {
        sort.keys()
            .map(|key| {
                let value = |doc| first(values_at(doc, key.path, locale)).unwrap_or(&Value::Null);
                let order = compare(value(a), value(b)).unwrap_or(Ordering::Equal);
                if key.descending {
                    order.reverse()
                } else {
                    order
                }
            })
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    });
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Null, Value::Null) => Some(Ordering::Equal),
        (Value::Null, _) => Some(Ordering::Less),
        (_, Value::Null) => Some(Ordering::Greater),
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
        _ => number(a)?.partial_cmp(&number(b)?),
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Bool(a), Value::String(b)) | (Value::String(b), Value::Bool(a)) => {
            *b == a.to_string()
        }
        (Value::Number(_), Value::Number(_) | Value::String(_))
        | (Value::String(_), Value::Number(_)) => compare(a, b) == Some(Ordering::Equal),
        _ => a == b,
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.to_lowercase(),
        value => value.to_string(),
    }
}

fn list(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        Value::String(items) => items.split(',').map(|item| item.trim().into()).collect(),
        value => vec![value.clone()],
    }
}

fn matches(filter: &Where, doc: &Document, locale: Option<&str>) -> Result<bool> {
    for clause in &filter.0 {
        let matched = match clause {
            Clause::And(filters) => {
                let mut all = true;
                for filter in filters {
                    all = all && matches(filter, doc, locale)?;
                }
                all
            }
            Clause::Or(filters) => {
                let mut any = filters.is_empty();
                for filter in filters {
                    any = any || matches(filter, doc, locale)?;
                }
                any
            }
            Clause::Field(condition) => {
                let values = values_at(doc, &condition.path, locale);
                let mut all = true;
                for (operator, expected) in &condition.operators {
                    all = all && holds(*operator, &values, expected)?;
                }
                all
            }
            Clause::Invalid(_) => true,
        };
        if !matched {
            return Ok(false);
        }
    }
    Ok(true)
}

fn holds(operator: Operator, values: &[&Value], expected: &Value) -> Result<bool> {
    let any = |test: &dyn Fn(&Value) -> bool| values.iter().any(|value| test(value));
    let equals = |expected: &Value| {
        any(&|value| same(value, expected)) || (expected.is_null() && values.is_empty())
    };
    let ordered = |allowed: &[Ordering]| {
        any(&|value| {
            !value.is_null()
                && compare(value, expected).is_some_and(|order| allowed.contains(&order))
        })
    };
    let like = || {
        any(&|value| {
            let value = text(value);
            text(expected)
                .split_whitespace()
                .all(|word| value.contains(word))
        })
    };
    Ok(match operator {
        Operator::Equals => equals(expected),
        Operator::NotEquals => !equals(expected),
        Operator::In => list(expected).iter().any(equals),
        Operator::NotIn => !list(expected).iter().any(equals),
        Operator::All => list(expected).iter().all(equals),
        Operator::Exists => {
            any(&|value| !value.is_null()) == !matches!(text(expected).as_str(), "false" | "null")
        }
        Operator::GreaterThan => ordered(&[Ordering::Greater]),
        Operator::GreaterThanEqual => ordered(&[Ordering::Greater, Ordering::Equal]),
        Operator::LessThan => ordered(&[Ordering::Less]),
        Operator::LessThanEqual => ordered(&[Ordering::Less, Ordering::Equal]),
        Operator::Contains => any(&|value| text(value).contains(&text(expected))),
        Operator::Like => like(),
        Operator::NotLike => !like(),
        Operator::Near | Operator::Within | Operator::Intersects => {
            return Err(Error::not_implemented(&format!(
                "operator {operator} in the memory database"
            )));
        }
    })
}

#[derive(Debug, Default)]
pub struct MemoryKv(Mutex<BTreeMap<String, Value>>);

#[async_trait]
impl KvAdapter for Memory {
    fn name(&self) -> &str {
        "memory"
    }

    async fn connect(&self, _db: Arc<dyn Database>) -> Result<Arc<dyn KvStore>> {
        Ok(Arc::new(MemoryKv::default()))
    }
}

#[async_trait]
impl KvStore for MemoryKv {
    async fn get(&self, key: &str) -> Result<Option<Value>> {
        Ok(lock(&self.0).get(key).cloned())
    }

    async fn set(&self, key: &str, value: Value) -> Result<()> {
        lock(&self.0).insert(key.into(), value);
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        lock(&self.0).remove(key);
        Ok(())
    }

    async fn keys(&self) -> Result<Vec<String>> {
        Ok(lock(&self.0).keys().cloned().collect())
    }

    async fn clear(&self) -> Result<()> {
        lock(&self.0).clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Collection, Config, SanitizedCollection, json};

    async fn database() -> Arc<dyn Database> {
        let config = Config::new("secret", Memory);
        let posts = SanitizedCollection::from(Collection::new("posts"));
        let config = SanitizedConfig {
            settings: config.settings,
            collections: vec![Arc::new(posts)],
            globals: Vec::new(),
            blocks: Vec::new(),
        };
        DatabaseAdapter::connect(&Memory, Arc::new(config))
            .await
            .unwrap()
    }

    #[test]
    fn a_job_is_claimed_once_and_its_log_grows() {
        crate::run(async {
            let db = database().await;
            let ctx = DbContext::default();
            for title in ["a", "b", "c"] {
                let job = Create::new("payload-jobs", document! { "title": title });
                db.create(&ctx, job).await.unwrap();
            }
            let claim = |token: &str| {
                UpdateJobs::new(document! { "processingToken": token })
                    .filter(field("processingToken").exists(false))
                    .limit(2)
                    .sort("title")
            };
            let titles = |jobs: Option<Vec<Document>>| -> Vec<_> {
                let jobs = jobs.unwrap().into_iter();
                jobs.map(|mut job| job.remove("title").unwrap()).collect()
            };
            assert_eq!(
                titles(db.update_jobs(&ctx, claim("1")).await.unwrap()),
                ["a", "b"]
            );
            assert_eq!(
                titles(db.update_jobs(&ctx, claim("2")).await.unwrap()),
                ["c"]
            );
            for entry in [1, 2] {
                let push = UpdateJobs::new(document! { "log": { "$push": entry } }).id(1);
                let jobs = db.update_jobs(&ctx, push).await.unwrap().unwrap();
                assert_eq!(jobs[0]["log"].as_array().unwrap().len(), entry);
            }
        });
    }

    #[test]
    fn documents_are_stored_found_changed_and_removed() {
        crate::run(async {
            let db = database().await;
            let ctx = DbContext::default();
            for number in 1..=3 {
                let data = document! {
                    "title": format!("Post {number}"),
                    "tags": [{ "name": number }],
                    "group": { "a": 1, "b": 1 },
                };
                let doc = db.create(&ctx, Create::new("posts", data)).await.unwrap();
                assert_eq!(doc["id"], json!(number));
                assert!(doc["createdAt"].is_string());
            }

            let find = |filter: Where| Find::new("posts").filter(filter).sort("-id").limit(2);
            let page = db.find(&ctx, find(Where::default())).await.unwrap();
            assert_eq!(page.docs[0]["id"], 3);
            assert_eq!((page.info.total_docs, page.info.total_pages), (3, 2));
            assert_eq!(page.info.next_page, Some(2));

            for (filter, expected) in [
                (field("title").like("post 2"), 1),
                (field("tags.name").greater_than("1"), 2),
                (field("tags.name").is_in(json!([1, 3])), 2),
                (field("missing").equals(Value::Null), 3),
                (field("title").exists(false), 0),
                (field("id").equals(1).or(field("id").equals(2)), 2),
                (field("id").equals(1).and(field("id").equals(2)), 0),
            ] {
                let page = db.find(&ctx, find(filter)).await.unwrap();
                assert_eq!(page.info.total_docs, expected);
            }

            let update = UpdateOne::new("posts", document! { "group": { "b": 2 } }).id(2);
            let doc = db.update_one(&ctx, update).await.unwrap().unwrap();
            assert_eq!(doc["group"], json!({ "a": 1, "b": 2 }));

            let data = document! { "updatedAt": "2020-01-01T00:00:00.000Z", "logins": 1 };
            let update = UpdateOne::new("posts", data).id(2);
            db.update_one(&ctx, update).await.unwrap();
            let data = document! { "updatedAt": null, "logins": { "$inc": 1 } };
            let update = UpdateOne::new("posts", data).id(2);
            let doc = db.update_one(&ctx, update).await.unwrap().unwrap();
            assert_eq!(doc["updatedAt"], "2020-01-01T00:00:00.000Z");
            assert_eq!(doc["logins"], 2);

            let delete = DeleteMany::new("posts").filter(field("id").not_equals(2));
            db.delete_many(&ctx, delete).await.unwrap();
            let count = db.count(&ctx, Count::new("posts")).await.unwrap();
            assert_eq!(count.total_docs, 1);
        });
    }
}
