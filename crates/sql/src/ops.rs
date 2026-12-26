use std::cell::Cell;

use async_trait::async_trait;
use cargohold_contracts::{
    DistinctPage, Document, Entity as Owner, Error, Id, Joins, Page, PageInfo, Result, Select,
    Sort, TotalDocs, Value, Where, db, field, json, now_iso,
};

use crate::{
    layout::{Entity, Node, NodeKind, Rows},
    query::{At, Builder, Filter, Limits, segments},
    read::{Plan, Reading, convert, returned},
    sql::{Sql, value_text},
    sqlite::new_uuid,
    store::{Batch, Connection, Context, Failure, Store},
    upsert::Save,
    write::{Mode, is_main_row_only, is_single_row_update, writes},
};

pub(crate) struct Search<'a> {
    pub entity: &'a Entity,
    pub reading: Reading<'a>,
    pub filter: &'a Where,
    pub sort: Option<&'a Sort>,
    pub limit: i64,
    pub page: i64,
    pub skip: i64,
    pub pagination: bool,
}

impl<'a> Search<'a> {
    fn new(entity: &'a Entity, filter: &'a Where, reading: Reading<'a>) -> Self {
        Self {
            entity,
            reading,
            filter,
            sort: None,
            limit: 0,
            page: 1,
            skip: 0,
            pagination: false,
        }
    }
}

struct Nested<'c>(&'c dyn Connection);

#[async_trait]
impl Connection for Nested<'_> {
    fn in_transaction(&self) -> bool {
        true
    }

    async fn run(&self, statements: Vec<Sql>) -> Result<Vec<Vec<Value>>, Failure> {
        self.0.run(statements).await
    }
}

fn versions_order(sort: Option<&Sort>) -> Sort {
    let mut sort = sort.cloned().unwrap_or_default();
    for path in ["createdAt", "updatedAt"] {
        if !sort.keys().any(|key| key.path == path) {
            sort.0.push(format!("-{path}"));
        }
    }
    sort
}

fn by_id(id: &Id) -> Where {
    field("id").equals(Value::from(id.clone()))
}

fn number(rows: &[Value]) -> i64 {
    rows.first().and_then(Value::as_i64).unwrap_or_default()
}

fn with_id(id: &Value) -> Document {
    Document::from_iter([("id".to_string(), id.clone())])
}

impl Store {
    pub(crate) fn matching(
        &self,
        entity: &Entity,
        filter: &Where,
        sort: Option<Option<&Sort>>,
        locale: Option<&str>,
    ) -> Result<Filter> {
        let aliases = Cell::new(0);
        let mut builder = Builder::new(self, &aliases);
        let at = At::new(entity, "doc", locale);
        let condition = builder.filter(&at, filter)?;
        let order = match sort {
            Some(sort) => builder.order(&at, sort.filter(|sort| !sort.is_empty())),
            None => Vec::new(),
        };
        Ok(builder.finish(&at, condition, order))
    }

    fn condition(
        &self,
        entity: &Entity,
        filter: &Where,
        locale: Option<&str>,
    ) -> Result<Option<Sql>> {
        let filter = self.matching(entity, filter, None, locale)?;
        if !filter.has_joins() {
            return Ok(filter.condition);
        }
        let mut sql = Sql::from("doc.\"id\" in (select doc.\"id\"");
        sql.append(filter.source()).push(")");
        Ok(Some(sql))
    }

    fn one_match(&self, entity: &Entity, filter: &Where, locale: Option<&str>) -> Result<Sql> {
        let filter = self.matching(entity, filter, None, locale)?;
        let mut sql = Sql::from("(select doc.\"id\"");
        sql.append(filter.source());
        sql.push(" limit 1")
            .either(" for no key update of doc", "")
            .push(")");
        Ok(sql)
    }

    fn default_sort<'a>(&'a self, slug: &str, sort: Option<&'a Sort>) -> Option<&'a Sort> {
        sort.or_else(|| self.config.collection(slug)?.default_sort.as_ref())
    }

    pub(crate) async fn search(&self, ctx: Context<'_>, search: Search<'_>) -> Result<Page> {
        let Search { entity, .. } = search;
        let locale = search.reading.locale;
        let filter = self.matching(entity, search.filter, Some(search.sort), locale)?;
        let plan = Plan::new(self, entity, search.reading)?;
        let limits = Limits {
            limit: (search.limit > 0).then_some(search.limit),
            offset: ((search.page - 1) * search.limit).max(0) + search.skip,
        };
        let mut statements = vec![filter.documents(plan.expression(), &limits)];
        let has_joins = filter.reads_other_tables();
        let is_counted = search.pagination && (search.limit > 0 || search.limit < 0 && !has_joins);
        if is_counted {
            statements.push(filter.count());
        }
        let mut results = ctx.connection.run(statements).await?.into_iter();
        let rows = results.next().unwrap_or_default();
        if rows.is_empty() && has_joins {
            return Ok(Page {
                docs: Vec::new(),
                info: PageInfo::empty(search.limit),
            });
        }
        let docs: Vec<_> = rows.into_iter().map(|row| plan.document(row)).collect();
        let found = docs.len() as i64;
        let info = match results.next().map(|rows| number(&rows)) {
            Some(total) if total > 0 && search.limit < 0 => {
                let total_pages = total / search.limit;
                let has_next_page = total_pages > search.page;
                PageInfo {
                    has_next_page,
                    next_page: has_next_page.then_some(search.page + 1),
                    total_pages,
                    ..PageInfo::new(total, search.limit, search.page)
                }
            }
            Some(total) if total > 0 => PageInfo::new(total, search.limit, search.page),
            _ => PageInfo::unpaged(found, search.limit, search.page),
        };
        Ok(Page { docs, info })
    }

    async fn total(
        &self,
        ctx: Context<'_>,
        entity: &Entity,
        filter: &Where,
        locale: Option<&str>,
    ) -> Result<TotalDocs> {
        let filter = self.matching(entity, filter, None, locale)?;
        let rows = ctx.connection.run(vec![filter.count()]).await?;
        Ok(TotalDocs {
            total_docs: rows.first().map_or(0, |rows| number(rows)),
        })
    }

    pub async fn find(&self, ctx: Context<'_>, args: db::Find) -> Result<Page> {
        let reading = Reading {
            joins: args.joins.as_ref(),
            locale: args.locale.as_deref(),
            drafts: args.drafts_enabled,
            ..Reading::new(args.select.as_ref())
        };
        let entity = self.collection(&args.collection)?;
        let search = Search {
            sort: self.default_sort(&args.collection, args.sort.as_ref()),
            limit: args.limit.unwrap_or_default(),
            page: args.page.unwrap_or(1),
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(entity, &args.filter, reading)
        };
        self.search(ctx, search).await
    }

    pub async fn find_one(&self, ctx: Context<'_>, args: db::FindOne) -> Result<Option<Document>> {
        let reading = Reading {
            joins: args.joins.as_ref(),
            locale: args.locale.as_deref(),
            drafts: args.drafts_enabled,
            ..Reading::new(args.select.as_ref())
        };
        let search = Search {
            limit: 1,
            ..Search::new(self.collection(&args.collection)?, &args.filter, reading)
        };
        Ok(self.search(ctx, search).await?.docs.pop())
    }

    pub async fn query_drafts(&self, ctx: Context<'_>, args: db::Find) -> Result<Page> {
        let filter = Where::all_of([field("latest").equals(true), args.filter]);
        let reading = Reading {
            joins: args.joins.as_ref(),
            locale: args.locale.as_deref(),
            versions: true,
            ..Reading::new(args.select.as_ref())
        };
        let entity = self.collection_versions(&args.collection)?;
        let search = Search {
            sort: args.sort.as_ref(),
            limit: args.limit.unwrap_or_default(),
            page: args.page.unwrap_or(1),
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(entity, &filter, reading)
        };
        let page = self.search(ctx, search).await?;
        Ok(page.map(|mut version| {
            let mut document = Document::new();
            let parent = version.shift_remove("parent");
            document.insert("id".into(), parent.unwrap_or_default());
            if let Some(Value::Object(version)) = version.shift_remove("version") {
                document.extend(version);
            }
            document
        }))
    }

    pub async fn find_versions(&self, ctx: Context<'_>, args: db::Find) -> Result<Page> {
        let reading = Reading {
            locale: args.locale.as_deref(),
            ..Reading::new(args.select.as_ref())
        };
        let entity = self.collection_versions(&args.collection)?;
        let sort = versions_order(self.default_sort(&args.collection, args.sort.as_ref()));
        let search = Search {
            sort: Some(&sort),
            limit: args.limit.unwrap_or_default(),
            page: args.page.unwrap_or(1),
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(entity, &args.filter, reading)
        };
        self.search(ctx, search).await
    }

    pub async fn find_global_versions(
        &self,
        ctx: Context<'_>,
        args: db::FindGlobalVersions,
    ) -> Result<Page> {
        let reading = Reading {
            locale: args.locale.as_deref(),
            ..Reading::new(args.select.as_ref())
        };
        let sort = versions_order(args.sort.as_ref());
        let search = Search {
            sort: Some(&sort),
            limit: args.limit.unwrap_or_default(),
            page: args.page.unwrap_or(1),
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(self.global_versions(&args.global)?, &args.filter, reading)
        };
        self.search(ctx, search).await
    }

    pub async fn count(&self, ctx: Context<'_>, args: db::Count) -> Result<TotalDocs> {
        let entity = self.collection(&args.collection)?;
        self.total(ctx, entity, &args.filter, args.locale.as_deref())
            .await
    }

    pub async fn count_versions(&self, ctx: Context<'_>, args: db::Count) -> Result<TotalDocs> {
        let entity = self.collection_versions(&args.collection)?;
        self.total(ctx, entity, &args.filter, args.locale.as_deref())
            .await
    }

    pub async fn count_global_versions(
        &self,
        ctx: Context<'_>,
        args: db::CountGlobalVersions,
    ) -> Result<TotalDocs> {
        let entity = self.global_versions(&args.global)?;
        self.total(ctx, entity, &args.filter, args.locale.as_deref())
            .await
    }

    pub async fn find_distinct(
        &self,
        ctx: Context<'_>,
        args: db::FindDistinct,
    ) -> Result<DistinctPage> {
        let entity = self.collection(&args.collection)?;
        let (filter, target, own_order, descending) = {
            let aliases = Cell::new(0);
            let mut builder = Builder::new(self, &aliases);
            let at = At::new(entity, "doc", args.locale.as_deref());
            let condition = builder.filter(&at, &args.filter)?;
            let (target, _) = builder.resolve(&at, &segments(&args.field), &Value::Null)?;
            let field_sort = Sort(vec![args.field.clone()]);
            let sort = args.sort.as_ref().filter(|sort| !sort.is_empty());
            let mut order = builder.order(&at, Some(sort.unwrap_or(&field_sort)));
            order.pop();
            let own_order = order.is_empty()
                || sort.is_none_or(|sort| {
                    let keys: Vec<_> = sort.keys().map(|key| key.path).collect();
                    keys == [args.field.as_str()]
                });
            let descending = sort.is_some_and(|sort| sort.keys().any(|key| key.descending));
            (
                builder.finish(&at, condition, order),
                target,
                own_order,
                descending,
            )
        };
        let value = target.value();
        let mut sql = Sql::from("select ");
        sql.array()
            .append(target.output())
            .push(")")
            .append(filter.source());
        sql.push(" group by ").append(value.clone());
        sql.append(if own_order {
            let mut order = Sql::from(" order by ");
            order.append(value.clone());
            order.push(if descending { " desc" } else { "" });
            order
        } else {
            filter.largest_first()
        });
        let limit = args.limit.unwrap_or_default().max(0);
        let page = args.page.unwrap_or(1).max(1);
        sql.append(
            Limits {
                limit: (limit > 0).then_some(limit),
                offset: (page - 1) * limit,
            }
            .sql(),
        );
        let mut statements = vec![sql];
        if limit > 0 {
            let mut count = Sql::from("select count(*)");
            count
                .either("::int8::text::json", "")
                .push(" from (select 1")
                .append(filter.source())
                .push(" group by ")
                .append(value);
            count.push(") groups");
            statements.push(count);
        }
        let mut results = ctx.connection.run(statements).await?.into_iter();
        let rows = results.next().unwrap_or_default().into_iter();
        let values: Vec<_> = rows
            .map(|mut row| {
                let value = target.read(row[0].take());
                Document::from_iter([(args.field.clone(), value)])
            })
            .collect();
        let info = match results.next() {
            Some(total) => {
                let total = number(&total);
                PageInfo {
                    total_pages: (total + limit - 1) / limit,
                    paging_counter: (page - 1) * limit + 1,
                    ..PageInfo::new(total, limit, page)
                }
            }
            None => PageInfo::unpaged(values.len() as i64, 0, 1),
        };
        Ok(DistinctPage { info, values })
    }

    pub async fn create(&self, ctx: Context<'_>, args: db::Create) -> Result<Document> {
        let entity = self.collection(&args.collection)?;
        let owner = Owner::Collection(&args.collection);
        let save = Save {
            custom_id: args.custom_id,
            returning: args.returning,
            select: args.select.as_ref(),
            ..Save::new(entity, owner, args.data)
        };
        self.insert_one(ctx, save).await
    }

    async fn insert_one(&self, ctx: Context<'_>, save: Save<'_>) -> Result<Document> {
        let saved = self.save(ctx, save).await?;
        let saved =
            saved.ok_or_else(|| Error::internal("The database did not return the new row."))?;
        Ok(saved.document.unwrap_or_else(|| with_id(&saved.id)))
    }

    pub async fn update_one(
        &self,
        ctx: Context<'_>,
        args: db::UpdateOne,
    ) -> Result<Option<Document>> {
        let is = |name: &str| args.options.get(name) == Some(&Value::Bool(true));
        let (is_atomic, is_upsert) = (is("atomic"), is("upsert"));
        let entity = self.collection(&args.collection)?;
        let owner = Owner::Collection(&args.collection);
        let matching = match &args.id {
            Some(_) => None,
            None => {
                let locale = args.locale.as_deref();
                if is_atomic {
                    let filter = self.matching(entity, &args.filter, None, locale)?;
                    if filter.has_joins() {
                        return Err(Error::internal(
                            "Atomic where updates do not support predicates that require joins",
                        ));
                    }
                    if !is_main_row_only(&entity.rows.fields, &args.data) {
                        return Err(Error::internal(
                            "Atomic where updates only support fields stored on the main table",
                        ));
                    }
                }
                Some(self.one_match(entity, &args.filter, locale)?)
            }
        };
        let data = is_upsert.then(|| args.data.clone());
        let save = Save {
            id: args.id.map(Value::from),
            matching,
            restoring: args.is_restoring_version,
            returning: args.returning,
            select: args.select.as_ref().filter(|_| !is_atomic),
            ..Save::new(entity, owner, args.data)
        };
        let mut saved = self.save(ctx, save).await?;
        if saved.is_none()
            && let Some(data) = data
        {
            let save = Save {
                returning: args.returning,
                select: args.select.as_ref(),
                ..Save::new(entity, owner, data)
            };
            saved = self.save(ctx, save).await?;
        }
        Ok(saved.and_then(|saved| saved.document))
    }

    pub async fn upsert(&self, ctx: Context<'_>, args: db::Upsert) -> Result<Document> {
        let options = Document::from_iter([("upsert".to_string(), true.into())]);
        let returning = args.returning;
        let args = db::UpdateOne {
            joins: args.joins,
            locale: args.locale,
            options,
            returning,
            select: args.select,
            filter: args.filter,
            ..db::UpdateOne::new(args.collection, args.data)
        };
        Ok(self.update_one(ctx, args).await?.unwrap_or_default())
    }

    async fn in_transaction<T, F>(&self, ctx: Context<'_>, work: F) -> Result<T>
    where
        F: AsyncFnOnce(Context<'_>) -> Result<T>,
    {
        if ctx.connection.in_transaction() {
            return work(ctx).await;
        }
        ctx.connection.run(vec!["begin".into()]).await?;
        let nested = Nested(ctx.connection);
        let result = work(Context {
            connection: &nested,
            i18n: ctx.i18n,
        });
        match result.await {
            Ok(value) => {
                ctx.connection.run(vec!["commit".into()]).await?;
                Ok(value)
            }
            Err(error) => {
                let _ = ctx.connection.run(vec!["rollback".into()]).await;
                Err(error)
            }
        }
    }

    async fn update_all(
        &self,
        ctx: Context<'_>,
        slug: &str,
        ids: Vec<Value>,
        mut data: impl FnMut(usize) -> Document + Send,
        returning: Option<Option<&Select>>,
    ) -> Result<Vec<Document>> {
        let entity = self.collection(slug)?;
        let owner = Owner::Collection(slug);
        let mut documents = Vec::with_capacity(ids.len());
        for (index, id) in ids.into_iter().enumerate() {
            let save = Save {
                id: Some(id),
                returning: returning.is_some(),
                select: returning.flatten(),
                ..Save::new(entity, owner, data(index))
            };
            let saved = self.save(ctx, save).await?;
            documents.extend(saved.and_then(|saved| saved.document));
        }
        Ok(documents)
    }

    async fn update_rows(
        &self,
        ctx: Context<'_>,
        slug: &str,
        ids: &[Value],
        data: Document,
        returning: Option<Option<&Select>>,
        guard: Option<Sql>,
    ) -> Result<Vec<Document>> {
        let entity = self.collection(slug)?;
        let mode = Mode {
            atomic: true,
            ..Mode::default()
        };
        let mut writes = writes(&entity.rows, data, mode)?;
        let row = std::mem::take(&mut writes.main.row);
        let plan = Plan::new(self, entity, Reading::new(returning.flatten()))?;
        let table = self
            .schema
            .table(&entity.rows.table)
            .ok_or_else(|| Error::internal(format!("There is no table for {slug}.")))?;
        let mut sql = Sql::from(if row.is_empty() { "select " } else { "" });
        let id_kind = entity.rows.id_kind(&self.schema);
        let output = match returning {
            Some(_) if !self.is_sqlite() => plan.expression(),
            _ => {
                let mut id = Sql::default();
                id.either("doc.", "").push("\"id\"");
                returned(&[(id_kind, id)])
            }
        };
        if row.is_empty() {
            sql.append(output.clone());
        }
        sql.append(Self::update(table, Some(&row)));
        sql.push(" where doc.\"id\"")
            .is_any(ids.iter().map(value_text));
        if let Some(guard) = guard {
            sql.push(" and ").append(guard);
        }
        if !row.is_empty() {
            sql.push(" returning ").append(output);
        }
        let mut batch = self.new_batch(ctx);
        let updated = async {
            if returning.is_none() || !self.is_sqlite() {
                return batch.finish(Some(sql)).await;
            }
            batch.begin();
            let updated = batch.fetch(vec![sql]).await?.into_iter().flatten();
            let updated: Vec<_> = updated
                .map(|mut row| value_text(&convert(id_kind, row[0].take())))
                .collect();
            let mut select = Sql::from("select ");
            select.append(plan.expression()).push(" from ");
            select.table(&table.name).push(" as doc where doc.\"id\"");
            select.is_any(updated);
            batch.finish(Some(select)).await
        };
        let rows = match updated.await {
            Ok(rows) => rows,
            Err(failure) => {
                batch.abort().await;
                let owner = Owner::Collection(slug);
                return Err(self.explain(ctx, entity, owner, None, failure));
            }
        };
        let documents = rows.into_iter().map(|mut row| match returning {
            Some(_) => plan.document(row),
            None => with_id(&convert(id_kind, row[0].take())),
        });
        let mut documents: Vec<_> = documents.collect();
        let position = |document: &Document| {
            let id = document.get("id");
            ids.iter().position(|known| Some(known) == id)
        };
        documents.sort_by_cached_key(position);
        Ok(documents)
    }

    async fn matching_ids(
        &self,
        ctx: Context<'_>,
        entity: &Entity,
        filter: &Where,
        sort: Option<&Sort>,
        limit: Option<i64>,
        locale: Option<&str>,
    ) -> Result<Vec<Value>> {
        let filter = self.matching(entity, filter, Some(sort), locale)?;
        let id_kind = entity.rows.id_kind(&self.schema);
        let id = returned(&[(id_kind, "doc.\"id\"".into())]);
        let limits = Limits {
            limit: limit.filter(|&limit| limit > 0),
            offset: 0,
        };
        let statement = filter.documents(id, &limits);
        let rows = ctx.connection.run(vec![statement]).await?;
        let rows = rows.into_iter().flatten();
        Ok(rows
            .map(|mut row| convert(id_kind, row[0].take()))
            .collect())
    }

    pub async fn update_many(
        &self,
        ctx: Context<'_>,
        args: db::UpdateMany,
    ) -> Result<Option<Vec<Document>>> {
        let entity = self.collection(&args.collection)?;
        let slug = args.collection.as_str();
        let returning = args.returning.then_some(args.select.as_ref());
        let documents = self
            .in_transaction(ctx, async |ctx| {
                let ids = self
                    .matching_ids(
                        ctx,
                        entity,
                        &args.filter,
                        self.default_sort(slug, args.sort.as_ref()),
                        args.limit,
                        args.locale.as_deref(),
                    )
                    .await?;
                if ids.is_empty() {
                    return Ok(Vec::new());
                }
                if is_single_row_update(&entity.rows.fields, &args.data) {
                    return self
                        .update_rows(ctx, slug, &ids, args.data.clone(), returning, None)
                        .await;
                }
                self.update_all(ctx, slug, ids, |_| args.data.clone(), returning)
                    .await
            })
            .await?;
        Ok(args.returning.then_some(documents))
    }

    pub async fn update_jobs(
        &self,
        ctx: Context<'_>,
        args: db::UpdateJobs,
    ) -> Result<Option<Vec<Document>>> {
        const JOBS: &str = "payload-jobs";
        let entity = self.collection(JOBS)?;
        let mut data = args.data;
        let has_log = match data.get("log") {
            Some(Value::Array(entries)) => !entries.is_empty(),
            Some(Value::Object(log)) => log.contains_key("$push"),
            _ => false,
        };
        if !has_log {
            data.shift_remove("log");
        }
        let returning = args.returning.then_some(None);
        let is_simple = is_main_row_only(&entity.rows.fields, &data);
        let is_single_row = is_single_row_update(&entity.rows.fields, &data);
        if is_single_row && let Some(id) = args.id {
            let ids = [Value::from(id)];
            let documents = self
                .update_rows(ctx, JOBS, &ids, data, returning, None)
                .await?;
            return Ok(args.returning.then_some(documents));
        }
        let filter = args.id.as_ref().map(by_id).unwrap_or(args.filter);
        let search = Search {
            sort: self.default_sort(JOBS, args.sort.as_ref()),
            limit: match args.id {
                Some(_) => 1,
                None => args.limit.unwrap_or_default(),
            },
            ..Search::new(entity, &filter, Reading::new(None))
        };
        let jobs = self.search(ctx, search).await?.docs;
        if jobs.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let ids: Vec<_> = jobs.iter().map(|job| job["id"].clone()).collect();
        let claims = ["processingToken", "processingUntil"];
        let is_claim = claims
            .iter()
            .all(|key| data.get(*key).is_some_and(Value::is_string))
            && data
                .keys()
                .all(|key| claims.contains(&key.as_str()) || key == "updatedAt");
        if is_claim {
            let mut guard = Sql::from("(doc.\"processing_until\" is null");
            guard.push(" or doc.\"processing_until\" <= ");
            guard.bind(Some(now_iso())).push(")");
            if let Some(condition) = self.condition(entity, &filter, None)? {
                guard.push(" and (").append(condition).push(")");
            }
            let claimed = self
                .update_rows(ctx, JOBS, &ids, data.clone(), None, Some(guard))
                .await?;
            if !args.returning {
                return Ok(None);
            }
            let is_claimed = |job: &Document| {
                let id = job.get("id");
                claimed.iter().any(|claimed| claimed.get("id") == id)
            };
            let jobs = jobs.into_iter().filter(is_claimed).map(|mut job| {
                job.extend(data.clone());
                job
            });
            return Ok(Some(jobs.collect()));
        }
        let documents = if is_single_row {
            self.update_rows(ctx, JOBS, &ids, data, returning, None)
                .await?
        } else {
            self.in_transaction(ctx, async |ctx| {
                let merged = |index: usize| {
                    if is_simple {
                        return data.clone();
                    }
                    let mut job = jobs[index].clone();
                    job.extend(data.clone());
                    job
                };
                self.update_all(ctx, JOBS, ids, merged, returning).await
            })
            .await?
        };
        Ok(args.returning.then_some(documents))
    }

    pub async fn delete_one(
        &self,
        ctx: Context<'_>,
        args: db::DeleteOne,
    ) -> Result<Option<Document>> {
        let entity = self.collection(&args.collection)?;
        let plan = Plan::new(self, entity, Reading::new(args.select.as_ref()))?;
        if self.is_sqlite() {
            let mut batch = self.new_batch(ctx);
            let deleted = self.read_and_delete(&mut batch, entity, &plan, &args.filter);
            let document = match deleted.await {
                Ok(document) => document,
                Err(failure) => {
                    batch.abort().await;
                    return Err(failure.into());
                }
            };
            return Ok(document.filter(|_| args.returning));
        }
        let mut sql = Sql::from("delete from ");
        sql.table(&entity.rows.table)
            .push(" as doc where doc.\"id\" = ");
        sql.append(self.one_match(entity, &args.filter, None)?);
        sql.push(" returning ").append(plan.expression());
        let rows = ctx.connection.run(vec![sql]).await?;
        let document = rows.into_iter().flatten().next();
        Ok(document
            .filter(|_| args.returning)
            .map(|row| plan.document(row)))
    }

    async fn read_and_delete(
        &self,
        batch: &mut Batch<'_>,
        entity: &Entity,
        plan: &Plan<'_>,
        filter: &Where,
    ) -> Result<Option<Document>, Failure> {
        batch.begin();
        let mut select = Sql::from("select ");
        select.append(plan.expression()).push(" from ");
        select
            .table(&entity.rows.table)
            .push(" as doc where doc.\"id\" = ")
            .append(self.one_match(entity, filter, None)?);
        let rows = batch.fetch(vec![select]).await?;
        let document = rows.into_iter().flatten().next();
        let document = document.map(|row| plan.document(row));
        if let Some(document) = &document {
            let mut sql = Sql::from("delete from ");
            sql.table(&entity.rows.table).push(" where \"id\" = ");
            sql.bind(value_text(&document["id"]));
            batch.add(sql);
        }
        batch.finish(None).await?;
        Ok(document)
    }

    async fn delete_matching(
        &self,
        ctx: Context<'_>,
        entity: &Entity,
        filter: &Where,
        locale: Option<&str>,
    ) -> Result<()> {
        let mut sql = Sql::from("delete from ");
        sql.table(&entity.rows.table).push(" as doc");
        if let Some(condition) = self.condition(entity, filter, locale)? {
            sql.push(" where ").append(condition);
        }
        ctx.connection.run(vec![sql]).await?;
        Ok(())
    }

    pub async fn delete_many(&self, ctx: Context<'_>, args: db::DeleteMany) -> Result<()> {
        let entity = self.collection(&args.collection)?;
        self.delete_matching(ctx, entity, &args.filter, None).await
    }

    pub async fn delete_versions(&self, ctx: Context<'_>, args: db::DeleteVersions) -> Result<()> {
        let entity = self.collection_versions(&args.collection)?;
        self.delete_matching(ctx, entity, &args.filter, args.locale.as_deref())
            .await
    }

    pub async fn delete_global_versions(
        &self,
        ctx: Context<'_>,
        args: db::DeleteGlobalVersions,
    ) -> Result<()> {
        let entity = self.global_versions(&args.global_slug)?;
        self.delete_matching(ctx, entity, &args.filter, args.locale.as_deref())
            .await
    }

    pub async fn create_version(
        &self,
        ctx: Context<'_>,
        args: db::CreateVersion,
    ) -> Result<Document> {
        let slug = args.collection_slug.as_str();
        let entity = self.collection_versions(slug)?;
        let mut version = args.version_data;
        version.shift_remove("id");
        let parent = Value::from(args.parent);
        let updated_at = match args.updated_at {
            time if time.is_empty() => now_iso(),
            time => time,
        };
        let has_drafts = self.has_drafts(slug);
        let mut before = Vec::new();
        if has_drafts {
            let mut sql = Sql::from("update ");
            sql.table(&entity.rows.table);
            sql.push(" set \"latest\" = false where \"latest\" is distinct from false");
            sql.push(" and \"parent_id\" = ").bind(value_text(&parent));
            sql.push(" and \"updated_at\" < ")
                .bind(Some(updated_at.clone()));
            before.push(sql);
        }
        let select = args.select.map(|mut select| {
            if has_drafts {
                select.0.insert("updatedAt".into(), true.into());
            }
            select
        });
        let data = Shared {
            autosave: args.autosave,
            created_at: args.created_at,
            published_locale: args.published_locale,
            snapshot: args.snapshot,
            updated_at,
        };
        let mut data = data.document(version);
        data.insert("parent".into(), parent);
        let save = Save {
            before,
            is_version: true,
            returning: args.returning,
            select: select.as_ref(),
            ..Save::new(entity, Owner::Collection(slug), data)
        };
        self.insert_one(ctx, save).await
    }

    pub async fn create_global_version(
        &self,
        ctx: Context<'_>,
        args: db::CreateGlobalVersion,
    ) -> Result<Document> {
        let slug = args.global_slug.as_str();
        let entity = self.global_versions(slug)?;
        let global = self.config.global(slug);
        let mut before = Vec::new();
        if global.is_some_and(|global| crate::versions::global_drafts(global).is_some()) {
            let mut sql = Sql::from("update ");
            sql.table(&entity.rows.table);
            sql.push(" set \"latest\" = false where \"latest\" is distinct from false");
            before.push(sql);
        }
        let data = Shared {
            autosave: args.autosave,
            created_at: args.created_at,
            published_locale: args.published_locale,
            snapshot: args.snapshot,
            updated_at: args.updated_at,
        };
        let save = Save {
            before,
            is_version: true,
            returning: args.returning,
            select: args.select.as_ref(),
            ..Save::new(
                entity,
                Owner::Global(slug),
                data.document(args.version_data),
            )
        };
        self.insert_one(ctx, save).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn change_version(
        &self,
        ctx: Context<'_>,
        entity: &Entity,
        owner: Owner<'_>,
        id: Option<Id>,
        filter: &Where,
        locale: Option<&str>,
        data: Document,
        returning: Option<Option<&Select>>,
    ) -> Result<Option<Document>> {
        let mut own_filter = None;
        let matching = match &id {
            Some(_) if filter.is_empty() => None,
            Some(_) => {
                let filter = self.matching(entity, filter, None, locale)?;
                own_filter = if filter.has_joins() {
                    let mut sql = Sql::from("doc.\"id\" in (select doc.\"id\"");
                    sql.append(filter.source()).push(")");
                    Some(sql)
                } else {
                    filter.condition
                };
                None
            }
            None => Some(self.one_match(entity, filter, locale)?),
        };
        let save = Save {
            id: id.map(Value::from),
            matching,
            filter: own_filter,
            is_version: true,
            returning: returning.is_some(),
            select: returning.flatten(),
            ..Save::new(entity, owner, data)
        };
        let saved = self.save(ctx, save).await?;
        Ok(saved.and_then(|saved| saved.document))
    }

    pub async fn update_version(
        &self,
        ctx: Context<'_>,
        args: db::UpdateVersion,
    ) -> Result<Option<Document>> {
        self.change_version(
            ctx,
            self.collection_versions(&args.collection)?,
            Owner::Collection(&args.collection),
            args.id,
            &args.filter,
            args.locale.as_deref(),
            args.version_data,
            args.returning.then_some(args.select.as_ref()),
        )
        .await
    }

    pub async fn update_global_version(
        &self,
        ctx: Context<'_>,
        args: db::UpdateGlobalVersion,
    ) -> Result<Option<Document>> {
        self.change_version(
            ctx,
            self.global_versions(&args.global)?,
            Owner::Global(&args.global),
            args.id,
            &args.filter,
            args.locale.as_deref(),
            args.version_data,
            args.returning.then_some(args.select.as_ref()),
        )
        .await
    }

    pub async fn find_global(
        &self,
        ctx: Context<'_>,
        args: db::FindGlobal,
    ) -> Result<Option<Document>> {
        let reading = Reading {
            locale: args.locale.as_deref(),
            ..Reading::new(args.select.as_ref())
        };
        let search = Search {
            limit: 1,
            ..Search::new(self.global(&args.slug)?, &args.filter, reading)
        };
        let document = self.search(ctx, search).await?.docs.pop();
        Ok(Some(document.map_or_else(Document::new, |mut document| {
            document.insert("globalType".into(), args.slug.into());
            document
        })))
    }

    pub async fn create_global(
        &self,
        ctx: Context<'_>,
        args: db::CreateGlobal,
    ) -> Result<Document> {
        let mut data = args.data;
        data.insert("createdAt".into(), now_iso().into());
        self.save_global(ctx, &args.slug, data, args.returning.then_some(None), None)
            .await
            .map(Option::unwrap_or_default)
    }

    async fn save_global(
        &self,
        ctx: Context<'_>,
        slug: &str,
        data: Document,
        returning: Option<Option<&Select>>,
        existing: Option<bool>,
    ) -> Result<Option<Document>> {
        let entity = self.global(slug)?;
        let matching = existing
            .map(|_| self.one_match(entity, &Where::default(), None))
            .transpose()?;
        let is_update = matching.is_some();
        let save = Save {
            matching,
            restoring: existing == Some(true),
            returning: returning.is_some(),
            select: returning.flatten(),
            ..Save::new(entity, Owner::Global(slug), data)
        };
        let Some(saved) = self.save(ctx, save).await? else {
            return if is_update {
                Ok(None)
            } else {
                Err(Error::internal("The database did not return the new row."))
            };
        };
        let mut document = saved.document.unwrap_or_default();
        document.insert("globalType".into(), slug.into());
        Ok(Some(document))
    }

    pub async fn update_global(
        &self,
        ctx: Context<'_>,
        args: db::UpdateGlobal,
    ) -> Result<Document> {
        let returning = args.returning.then_some(args.select.as_ref());
        let restoring = Some(args.is_restoring_version);
        let updated = self
            .save_global(ctx, &args.slug, args.data.clone(), returning, restoring)
            .await?;
        match updated {
            Some(document) => Ok(document),
            None => self
                .save_global(ctx, &args.slug, args.data, returning, None)
                .await
                .map(Option::unwrap_or_default),
        }
    }

    pub async fn copy(&self, ctx: Context<'_>, args: db::Copy) -> Result<Document> {
        let entity = self.collection(&args.collection)?;
        let collection = self.config.collection(&args.collection);
        let custom_id = collection.and_then(|collection| collection.custom_id_type);
        let own_id = args.data.get("id").and_then(Id::from_value);
        if let Some(kind) = custom_id {
            let is_valid = matches!(
                (kind, &own_id),
                (db::IdType::Number, Some(Id::Number(_))) | (db::IdType::Text, Some(Id::Text(_)))
            );
            if !is_valid {
                let kind = json!(kind).as_str().unwrap_or_default().to_string();
                return Err(Error::internal(format!(
                    "Database copy for collection \"{}\" requires data.id to match its custom {kind} ID type",
                    args.collection
                )));
            }
        }
        let filter = db::FindOne {
            joins: Some(Joins::Disabled),
            filter: args.filter,
            ..db::FindOne::new(args.collection.clone())
        };
        let Some(mut document) = self.find_one(ctx, filter).await? else {
            return Err(Error::not_found(ctx.i18n));
        };
        document.shift_remove("id");
        document.extend(args.data);
        renew_rows(&entity.rows, &mut document)?;
        let create = db::Create {
            custom_id: own_id.filter(|_| custom_id.is_some()),
            ..db::Create::new(args.collection, document)
        };
        self.create(ctx, create).await
    }

    pub async fn batch(&self, ctx: Context<'_>, args: db::Batch) -> Vec<db::BatchResult> {
        let mut results = Vec::with_capacity(args.operations.len());
        let mut has_stopped = false;
        for operation in args.operations {
            if has_stopped {
                results.push(db::BatchResult::Unattempted);
                continue;
            }
            let (returning, document) = match operation {
                db::BatchOperation::Create(args) => {
                    let returning = args.returning;
                    let args = db::Create {
                        returning: true,
                        ..args
                    };
                    (returning, self.create(ctx, args).await.map(Some))
                }
                db::BatchOperation::DeleteOne(args) => {
                    let returning = args.returning;
                    let args = db::DeleteOne {
                        returning: true,
                        ..args
                    };
                    (returning, self.delete_one(ctx, args).await)
                }
                db::BatchOperation::UpdateOne(args) => {
                    let returning = args.returning;
                    let args = db::UpdateOne {
                        returning: true,
                        ..args
                    };
                    (returning, self.update_one(ctx, args).await)
                }
            };
            results.push(match document {
                Ok(Some(document)) => match document.get("id").and_then(Id::from_value) {
                    Some(id) => db::BatchResult::Succeeded {
                        id,
                        document: returning.then_some(document),
                    },
                    None => db::BatchResult::NoMatch,
                },
                Ok(None) => db::BatchResult::NoMatch,
                Err(error) => {
                    has_stopped = !args.should_continue_on_error;
                    db::BatchResult::Failed(error)
                }
            });
        }
        results
    }
}

struct Shared {
    autosave: bool,
    created_at: String,
    published_locale: Option<String>,
    snapshot: bool,
    updated_at: String,
}

impl Shared {
    fn document(self, version: Document) -> Document {
        let mut data = Document::new();
        data.insert("autosave".into(), self.autosave.into());
        if !self.created_at.is_empty() {
            data.insert("createdAt".into(), self.created_at.into());
        }
        data.insert("latest".into(), true.into());
        data.insert("publishedLocale".into(), self.published_locale.into());
        data.insert("snapshot".into(), self.snapshot.into());
        if !self.updated_at.is_empty() {
            data.insert("updatedAt".into(), self.updated_at.into());
        }
        data.insert("version".into(), version.into());
        data
    }
}

fn renew_rows(rows: &Rows, document: &mut Document) -> Result<()> {
    for Node {
        name,
        is_localized,
        kind,
        ..
    } in &rows.fields
    {
        renew_node(kind, *is_localized, document.get_mut(name))?;
    }
    Ok(())
}

fn renew_node(kind: &NodeKind, is_localized: bool, value: Option<&mut Value>) -> Result<()> {
    let Some(value) = value else {
        return Ok(());
    };
    if is_localized {
        if let Value::Object(locales) = value {
            for value in locales.values_mut() {
                renew_node(kind, false, Some(value))?;
            }
        }
        return Ok(());
    }
    match (kind, value) {
        (NodeKind::Group(nodes), Value::Object(group)) => {
            for node in nodes {
                renew_node(&node.kind, node.is_localized, group.get_mut(&node.name))?;
            }
        }
        (NodeKind::Array(rows), Value::Array(values)) => {
            for value in values {
                if let Value::Object(row) = value {
                    row.insert("id".into(), new_uuid(false)?.into());
                    renew_rows(rows, row)?;
                }
            }
        }
        (NodeKind::Blocks(blocks), Value::Array(values)) => {
            for value in values {
                if let Value::Object(row) = value {
                    row.insert("id".into(), new_uuid(false)?.into());
                    let slug = row.get("blockType").and_then(Value::as_str);
                    let block = blocks.iter().find(|block| slug == Some(&block.slug));
                    if let Some(block) = block {
                        renew_rows(&block.rows, row)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}
