use std::collections::HashSet;

use cargohold_contracts::{
    DistinctPage, Document as Data, FieldKind, Page, PageInfo, Relation, Result, Select, Sort,
    TotalDocs, Value, Where, db, field,
};
use mongodb::{
    bson::{Bson, Document, doc},
    options::FindOptions,
};

use crate::{
    access::Access,
    joins::{JoinArgs, JoinPlan},
    query::has_near,
    read::document,
    schema::{Model, Source},
    select::projection,
    sort::{Order, Sorting},
    values::from_bson,
};

const RELATED: &str = "__related";

pub(crate) struct Search<'b> {
    pub model: &'b Model,
    pub filter: &'b Where,
    pub locale: Option<&'b str>,
    pub sort: Option<&'b Sort>,
    pub select: Option<&'b Select>,
    pub joins: Option<JoinArgs<'b>>,
    pub has_timestamps: bool,
    pub limit: i64,
    pub page: Option<i64>,
    pub skip: i64,
    pub pagination: bool,
}

impl<'b> Search<'b> {
    pub fn new(model: &'b Model, filter: &'b Where) -> Self {
        Self {
            model,
            filter,
            locale: None,
            sort: None,
            select: None,
            joins: None,
            has_timestamps: true,
            limit: 0,
            page: None,
            skip: 0,
            pagination: false,
        }
    }
}

struct Paged {
    skip: i64,
    limit: i64,
}

pub(crate) fn unwrapped(mut version: Data) -> Data {
    let parent = version.shift_remove("parent").unwrap_or_default();
    let mut document = match version.shift_remove("version") {
        Some(Value::Object(document)) => document,
        _ => Data::new(),
    };
    document.shift_remove("id");
    document.insert("id".into(), parent);
    document
}

impl<'a> Access<'a> {
    pub fn read(&self, model: &Model, stored: Document) -> Data {
        let storage = self.storage;
        document(
            model,
            &storage.models,
            storage.behavior.allows_additional_keys,
            stored,
        )
    }

    pub fn projection(&self, model: &Model, select: Option<&Select>) -> Option<Document> {
        projection(self.config(), &model.fields, select)
    }

    pub fn default_sort<'b>(&'b self, slug: &str, sort: Option<&'b Sort>) -> Option<&'b Sort> {
        sort.filter(|sort| !sort.is_empty())
            .or_else(|| self.config().collection(slug)?.default_sort.as_ref())
    }

    async fn fetch(
        &self,
        search: &Search<'_>,
        filter: Document,
        order: Order,
        plans: &[JoinPlan<'_>],
        paged: Paged,
    ) -> Result<Vec<Document>> {
        let Paged { skip, limit } = paged;
        let projection = self.projection(search.model, search.select);
        let collation = self.collation(search.locale);
        if plans.is_empty() && order.lookups.is_empty() {
            let mut options = FindOptions::default();
            options.collation = collation;
            options.limit = (limit > 0).then_some(limit);
            options.projection = projection;
            options.skip = u64::try_from(skip).ok().filter(|skip| *skip > 0);
            options.sort = Some(order.keys).filter(|keys| !keys.is_empty());
            return self.find(search.model, filter, options).await;
        }
        let aliases: HashSet<&str> = order
            .lookups
            .iter()
            .filter_map(|stage| stage.get_document("$lookup").ok()?.get_str("as").ok())
            .map(|alias| alias.split('.').next().unwrap_or(alias))
            .collect();
        let hidden: Document = aliases
            .into_iter()
            .map(|name| (name.to_string(), 0.into()))
            .collect();
        let mut pipeline = vec![doc! { "$match": filter }];
        pipeline.extend(order.lookups);
        if !order.keys.is_empty() {
            pipeline.push(doc! { "$sort": order.keys });
        }
        if skip > 0 {
            pipeline.push(doc! { "$skip": skip });
        }
        if limit > 0 {
            pipeline.push(doc! { "$limit": limit });
        }
        match projection {
            Some(projection) => pipeline.push(doc! { "$project": projection }),
            None if !hidden.is_empty() => pipeline.push(doc! { "$project": hidden }),
            None => {}
        }
        let is_version = search.joins.is_some_and(|joins| joins.is_version);
        let local = if is_version { "parent" } else { "_id" };
        for (index, plan) in plans.iter().enumerate() {
            pipeline.extend(plan.stages(index, local));
        }
        self.aggregate(search.model, &pipeline, collation).await
    }

    async fn finish(
        &self,
        search: &Search<'_>,
        plans: &[JoinPlan<'_>],
        is_aggregated: bool,
        mut stored: Document,
    ) -> Result<Data> {
        let is_version = search.joins.is_some_and(|joins| joins.is_version);
        let mut found = Vec::with_capacity(plans.len());
        for (index, plan) in plans.iter().enumerate() {
            if is_aggregated {
                found.push(plan.take(index, &mut stored));
                continue;
            }
            let id = stored.get(if is_version { "parent" } else { "_id" });
            let id = id.cloned().unwrap_or(Bson::Null);
            found.push(self.resolve_join(plan, &id).await?);
        }
        let mut data = self.read(search.model, stored);
        if is_version {
            data = unwrapped(data);
        }
        for (plan, found) in plans.iter().zip(found) {
            plan.attach(&mut data, found);
        }
        Ok(data)
    }

    async fn total(
        &self,
        model: &Model,
        filter: &Document,
        is_near: bool,
        locale: Option<&str>,
    ) -> Result<i64> {
        if is_near {
            let mut options = FindOptions::default();
            options.projection = Some(doc! { "_id": 1 });
            let found = self.find(model, filter.clone(), options).await?;
            return Ok(found.len() as i64);
        }
        self.count(model, filter, self.collation(locale)).await
    }

    pub async fn search(&self, search: Search<'_>) -> Result<Page> {
        let is_near = has_near(search.filter);
        let fields = self.fields(search.model);
        let order = if is_near {
            Order::default()
        } else {
            let sorting = Sorting {
                locale: search.locale,
                has_timestamps: search.has_timestamps,
                is_version: search.model.source != Source::Collection,
                is_shared: false,
            };
            self.order(fields, search.sort, sorting)
        };
        let filter = self.filter(fields, search.locale, search.filter).await?;
        let limit = search.limit.max(0);
        let page = search.page.unwrap_or(1).max(1);
        let paged = Paged {
            skip: (page - 1) * limit + search.skip,
            limit,
        };
        let plans = match search.joins {
            Some(joins) => {
                let projection = self.projection(search.model, search.select);
                self.joins(joins, projection.as_ref()).await?
            }
            None => Vec::new(),
        };
        let is_joined = !plans.is_empty() && !self.storage.behavior.joins_by_queries && !is_near;
        let is_aggregated = is_joined || !order.lookups.is_empty();
        let is_counted = search.pagination && limit > 0;
        let own_plans = if is_joined { plans.as_slice() } else { &[] };
        let documents = self.fetch(&search, filter.clone(), order, own_plans, paged);
        let count = async {
            if is_counted {
                let total = self.total(search.model, &filter, is_near, search.locale);
                return total.await.map(Some);
            }
            Ok(None)
        };
        let (documents, total) = tokio::try_join!(documents, count)?;
        let mut docs = Vec::with_capacity(documents.len());
        for stored in documents {
            docs.push(self.finish(&search, &plans, is_joined, stored).await?);
        }
        let found = docs.len() as i64;
        let info = match total {
            Some(total) => {
                let pages = (total + limit - 1) / limit;
                let pages = if is_aggregated { pages } else { pages.max(1) };
                PageInfo {
                    has_next_page: pages > page,
                    has_prev_page: page > 1,
                    limit,
                    next_page: (pages > page).then_some(page + 1),
                    page,
                    paging_counter: (page - 1) * limit + 1,
                    prev_page: (page > 1).then_some(page - 1),
                    total_docs: total,
                    total_pages: pages,
                }
            }
            None if is_aggregated => PageInfo {
                page,
                ..PageInfo::unpaged(found, limit, 1)
            },
            None => PageInfo::unpaged(found, found, 1),
        };
        Ok(Page { docs, info })
    }

    pub async fn find_documents(&self, args: db::Find) -> Result<Page> {
        let config = self.config().collection(&args.collection);
        self.search(Search {
            locale: args.locale.as_deref(),
            sort: self.default_sort(&args.collection, args.sort.as_ref()),
            select: args.select.as_ref(),
            joins: config.map(|collection| JoinArgs {
                collection,
                joins: args.joins.as_ref(),
                locale: args.locale.as_deref(),
                reads_drafts: args.drafts_enabled,
                is_version: false,
            }),
            has_timestamps: config.is_some_and(|collection| collection.timestamps),
            limit: args.limit.unwrap_or_default(),
            page: args.page,
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(
                self.storage.models.collection(&args.collection)?,
                &args.filter,
            )
        })
        .await
    }

    pub async fn find_one(&self, args: db::FindOne) -> Result<Option<Data>> {
        let model = self.storage.models.collection(&args.collection)?;
        let config = self.config().collection(&args.collection);
        let mut page = self
            .search(Search {
                locale: args.locale.as_deref(),
                select: args.select.as_ref(),
                joins: config.map(|collection| JoinArgs {
                    collection,
                    joins: args.joins.as_ref(),
                    locale: args.locale.as_deref(),
                    reads_drafts: args.drafts_enabled,
                    is_version: false,
                }),
                limit: 1,
                ..Search::new(model, &args.filter)
            })
            .await?;
        Ok(page.docs.pop())
    }

    pub async fn query_drafts(&self, args: db::Find) -> Result<Page> {
        let filter = field("latest").equals(true).and(args.filter);
        let config = self.config().collection(&args.collection);
        self.search(Search {
            locale: args.locale.as_deref(),
            sort: args.sort.as_ref(),
            select: args.select.as_ref(),
            joins: config.map(|collection| JoinArgs {
                collection,
                joins: args.joins.as_ref(),
                locale: args.locale.as_deref(),
                reads_drafts: true,
                is_version: true,
            }),
            limit: args.limit.unwrap_or_default(),
            page: args.page,
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(
                self.storage.models.collection_versions(&args.collection)?,
                &filter,
            )
        })
        .await
    }

    pub async fn find_versions(&self, args: db::Find) -> Result<Page> {
        let sort = Sort::from("-updatedAt");
        self.search(Search {
            locale: args.locale.as_deref(),
            sort: args
                .sort
                .as_ref()
                .filter(|sort| !sort.is_empty())
                .or(Some(&sort)),
            select: args.select.as_ref(),
            limit: args.limit.unwrap_or_default(),
            page: args.page,
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(
                self.storage.models.collection_versions(&args.collection)?,
                &args.filter,
            )
        })
        .await
    }

    pub async fn find_global_versions(&self, args: db::FindGlobalVersions) -> Result<Page> {
        let sort = Sort::from("-updatedAt");
        self.search(Search {
            locale: args.locale.as_deref(),
            sort: args
                .sort
                .as_ref()
                .filter(|sort| !sort.is_empty())
                .or(Some(&sort)),
            select: args.select.as_ref(),
            limit: args.limit.unwrap_or_default(),
            page: args.page,
            skip: args.skip.unwrap_or_default(),
            pagination: args.pagination,
            ..Search::new(
                self.storage.models.global_versions(&args.global)?,
                &args.filter,
            )
        })
        .await
    }

    pub async fn find_global(&self, args: db::FindGlobal) -> Result<Option<Data>> {
        let model = self.storage.models.global(&args.slug)?;
        let mut filter = doc! { "globalType": &args.slug };
        let own = self.filter(self.fields(model), args.locale.as_deref(), &args.filter);
        let own = own.await?;
        if !own.is_empty() {
            filter = doc! { "$and": [filter, own] };
        }
        let projection = self.projection(model, args.select.as_ref());
        let stored = self.find_first(model, filter, projection).await?;
        Ok(stored.map(|stored| self.read(model, stored)))
    }

    pub async fn count_matching(
        &self,
        model: &Model,
        filter: &Where,
        locale: Option<&str>,
    ) -> Result<TotalDocs> {
        let query = self.filter(self.fields(model), locale, filter).await?;
        let total = self.total(model, &query, has_near(filter), locale).await?;
        Ok(TotalDocs { total_docs: total })
    }

    pub async fn find_distinct(&self, args: db::FindDistinct) -> Result<DistinctPage> {
        let model = self.storage.models.collection(&args.collection)?;
        let locale = args.locale.as_deref();
        let fields = self.fields(model);
        let own_sort = Sort(vec![args.field.clone()]);
        let sort = args.sort.as_ref().filter(|sort| !sort.is_empty());
        let sorting = Sorting {
            locale,
            has_timestamps: true,
            is_version: false,
            is_shared: false,
        };
        let order = self.order(fields, Some(sort.unwrap_or(&own_sort)), sorting);
        let filter = self.filter(fields, locale, &args.filter).await?;

        let mut stages = vec![doc! { "$match": filter }];
        let mut level = &model.fields;
        let mut path = String::new();
        let mut own_path = String::new();
        let mut lists: Vec<String> = Vec::new();
        let segments: Vec<&str> = args.field.split('.').collect();
        for (index, segment) in segments.iter().enumerate() {
            let found = level.iter().find(|field| field.name() == Some(segment));
            own_path = if own_path.is_empty() {
                (*segment).into()
            } else {
                format!("{own_path}.{segment}")
            };
            let is_root = path.is_empty() || path == RELATED;
            let is_id = is_root && *segment == "id";
            path = join(&path, if is_id { "_id" } else { segment });
            let Some(found) = found else {
                continue;
            };
            if found.localized && self.config().localization.is_some() {
                path = format!("{path}.{}", self.localized("<locale>", locale));
            }
            if matches!(found.kind, FieldKind::Array(_)) || found.has_many() {
                lists.push(path.clone());
                stages.push(unwind(&path));
            }
            if !found.fields.is_empty() {
                level = &found.fields;
                continue;
            }
            let rest = &segments[index + 1..];
            let Some(Relation::One(slug)) = found.relation_to() else {
                continue;
            };
            if rest.is_empty() || rest == ["id"] {
                break;
            }
            let related = self.storage.models.collection(slug)?;
            let mut pipeline = vec![doc! { "$match": {
                "$expr": { "$eq": ["$_id", "$$related"] },
            } }];
            let access = args.related_access.as_ref();
            if let Some(access) = access.and_then(|access| access.get(&own_path)) {
                let access = self.filter(self.fields(related), locale, access).await?;
                pipeline.push(doc! { "$match": access });
            }
            stages.push(doc! { "$lookup": {
                "as": RELATED,
                "from": &related.collection,
                "let": { "related": format!("${path}") },
                "pipeline": pipeline,
            } });
            stages.push(doc! { "$unwind": format!("${RELATED}") });
            path = RELATED.into();
            level = &related.fields;
        }
        let first = order.keys.iter().next();
        let (sort_path, direction) = first
            .map_or((path.as_str(), Bson::Int32(1)), |(path, way)| {
                (path.as_str(), way.clone())
            });
        let is_own = sort.is_none_or(|sort| {
            let first = sort.keys().next();
            first.is_some_and(|key| key.path == args.field)
        });
        let mut group = doc! { "_id": format!("${path}") };
        if !is_own {
            let largest = doc! { "$max": format!("${sort_path}") };
            group.insert("sort", largest);
            stages.splice(1..1, order.lookups.clone());
        }
        stages.push(doc! { "$group": group });
        let mut counting = stages.clone();
        counting.push(doc! { "$count": "result" });
        stages.push(doc! { "$sort": if is_own {
            doc! { "_id": direction }
        } else {
            doc! { "sort": direction, "_id": 1 }
        } });
        let limit = args.limit.unwrap_or_default().max(0);
        let page = args.page.unwrap_or(1).max(1);
        if limit > 0 {
            stages.push(doc! { "$skip": (page - 1) * limit });
            stages.push(doc! { "$limit": limit });
        }
        let values = async { self.aggregate(model, &stages, None).await };
        let count = async {
            if limit == 0 {
                return Ok(None);
            }
            let found = self.aggregate(model, &counting, None).await?;
            Ok(Some(crate::joins::total(&found)))
        };
        let (values, total) = tokio::try_join!(values, count)?;
        let values: Vec<Data> = values
            .into_iter()
            .map(|mut found| {
                let value = found.remove("_id").map_or(Value::Null, from_bson);
                Data::from_iter([(args.field.clone(), value)])
            })
            .collect();
        let info = match total {
            Some(total) => PageInfo {
                total_pages: (total + limit - 1) / limit,
                paging_counter: (page - 1) * limit + 1,
                ..PageInfo::new(total, limit, page)
            },
            None => PageInfo::unpaged(values.len() as i64, 0, 1),
        };
        Ok(DistinctPage { info, values })
    }
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.into()
    } else {
        format!("{path}.{name}")
    }
}

fn unwind(path: &str) -> Document {
    doc! { "$unwind": { "path": format!("${path}"), "preserveNullAndEmptyArrays": true } }
}
