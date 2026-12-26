use cargohold_contracts::{
    Document as Data, Entity, Error, Id, IdType, Joins, Result, Select, Sort, Value, Where, db,
};
use mongodb::{
    bson::{Bson, Document, doc, oid::ObjectId},
    options::{FindOneAndUpdateOptions, FindOptions},
};

use crate::{
    access::Access,
    query::has_near,
    schema::{IdKind, Kind, Level, Model, Node},
    sort::{Order, Sorting},
    write::{invalid_id, new_document, update},
};

const JOBS: &str = "payload-jobs";

struct Many<'b> {
    slug: &'b str,
    data: Data,
    filter: &'b Where,
    locale: Option<&'b str>,
    sort: Option<&'b Sort>,
    limit: Option<i64>,
    returning: Option<Option<&'b Select>>,
}

fn stored_id(kind: IdKind, id: &Value) -> Result<Bson> {
    let cast = kind.cast(id).filter(|id| *id != Bson::Null);
    cast.ok_or_else(invalid_id)
}

fn version_data(
    autosave: bool,
    snapshot: bool,
    published_locale: Option<String>,
    created_at: String,
    updated_at: String,
    version: Data,
) -> Data {
    let mut data = Data::new();
    data.insert("autosave".into(), autosave.into());
    if !created_at.is_empty() {
        data.insert("createdAt".into(), created_at.into());
    }
    data.insert("latest".into(), true.into());
    if let Some(locale) = published_locale {
        data.insert("publishedLocale".into(), locale.into());
    }
    if snapshot {
        data.insert("snapshot".into(), true.into());
    }
    if !updated_at.is_empty() {
        data.insert("updatedAt".into(), updated_at.into());
    }
    data.insert("version".into(), version.into());
    data
}

impl Access<'_> {
    async fn add(
        &self,
        model: &Model,
        data: Data,
        id: Bson,
        returning: bool,
        entity: Entity<'_>,
    ) -> Result<(Document, Data)> {
        let stored = new_document(model, self.locales(), data, id)?;
        self.insert(model, &stored, entity).await?;
        let kept = if returning {
            stored.clone()
        } else {
            doc! { "_id": stored.get("_id").cloned() }
        };
        Ok((stored, self.read(model, kept)))
    }

    pub async fn create(&self, args: db::Create) -> Result<Data> {
        let model = self.storage.models.collection(&args.collection)?;
        let own_id = args.data.get("id").filter(|id| !id.is_null());
        let id = if model.id != IdKind::ObjectId {
            let given = args.custom_id.clone().map(Value::from);
            let id = own_id
                .cloned()
                .or(given)
                .ok_or_else(|| Error::internal("document must have an _id before saving"))?;
            stored_id(model.id, &id)?
        } else if let Some(id) = args.custom_id {
            stored_id(model.id, &id.into())?
        } else if let Some(id) = own_id.filter(|_| self.storage.behavior.allows_id_on_create) {
            stored_id(model.id, id)?
        } else {
            Bson::ObjectId(ObjectId::new())
        };
        let entity = Entity::Collection(&args.collection);
        let (_, document) = self
            .add(model, args.data, id, args.returning, entity)
            .await?;
        Ok(document)
    }

    async fn update_first_match(
        &self,
        model: &Model,
        query: Document,
        data: Data,
        is_upsert: bool,
        returning: Option<Option<&Select>>,
        entity: Entity<'_>,
    ) -> Result<Option<Data>> {
        let operations = update(model, self.locales(), data, is_upsert.then_some(&query))?;
        let projection = returning.and_then(|select| self.projection(model, select));
        let stored = match returning {
            Some(_) if operations.is_empty() => self.find_first(model, query, projection).await?,
            Some(_) => {
                let options = FindOneAndUpdateOptions::builder()
                    .projection(projection)
                    .upsert(is_upsert)
                    .build();
                self.change(model, &query, &operations, options, entity)
                    .await?
            }
            None if operations.is_empty() => None,
            None => {
                self.update_first(model, &query, &operations, is_upsert, entity)
                    .await?;
                None
            }
        };
        Ok(stored.map(|stored| self.read(model, stored)))
    }

    pub async fn update_one(&self, args: db::UpdateOne) -> Result<Option<Data>> {
        let model = self.storage.models.collection(&args.collection)?;
        let query = match &args.id {
            Some(id) => match model.id.of(id) {
                Some(id) => doc! { "_id": id },
                None => return Ok(None),
            },
            None => {
                let locale = args.locale.as_deref();
                self.filter(self.fields(model), locale, &args.filter)
                    .await?
            }
        };
        self.update_first_match(
            model,
            query,
            args.data,
            args.options.get("upsert") == Some(&Value::Bool(true)),
            args.returning.then_some(args.select.as_ref()),
            Entity::Collection(&args.collection),
        )
        .await
    }

    pub async fn upsert(&self, args: db::Upsert) -> Result<Data> {
        let args = db::UpdateOne {
            locale: args.locale,
            options: Data::from_iter([("upsert".to_string(), true.into())]),
            returning: args.returning,
            select: args.select,
            filter: args.filter,
            ..db::UpdateOne::new(args.collection, args.data)
        };
        Ok(self.update_one(args).await?.unwrap_or_default())
    }

    fn many_order(&self, model: &Model, args: &Many<'_>) -> Order {
        if has_near(args.filter) {
            return Order::default();
        }
        let sorting = Sorting {
            locale: args.locale,
            has_timestamps: true,
            is_version: false,
            is_shared: false,
        };
        let sort = self.default_sort(args.slug, args.sort);
        self.order(self.fields(model), sort, sorting)
    }

    async fn sorted_ids(
        &self,
        model: &Model,
        query: Document,
        order: Order,
        limit: Option<i64>,
    ) -> Result<Vec<Bson>> {
        let limit = limit.filter(|limit| *limit > 0);
        let found = if order.lookups.is_empty() {
            let mut options = FindOptions::default();
            options.limit = limit;
            options.projection = Some(doc! { "_id": 1 });
            options.sort = Some(order.keys).filter(|keys| !keys.is_empty());
            self.find(model, query, options).await?
        } else {
            let mut pipeline = vec![doc! { "$match": query }];
            pipeline.extend(order.lookups);
            pipeline.push(doc! { "$sort": order.keys });
            pipeline.extend(limit.map(|limit| doc! { "$limit": limit }));
            pipeline.push(doc! { "$project": { "_id": 1 } });
            self.aggregate(model, &pipeline, None).await?
        };
        let ids = found
            .into_iter()
            .filter_map(|mut found| found.remove("_id"));
        Ok(ids.collect())
    }

    async fn in_order(
        &self,
        model: &Model,
        filter: Document,
        ids: &[Bson],
        select: Option<&Select>,
    ) -> Result<Vec<Data>> {
        let mut options = FindOptions::default();
        options.projection = self.projection(model, select);
        let mut found = self.find(model, filter, options).await?;
        found.sort_by_key(|stored| {
            let id = stored.get("_id");
            ids.iter().position(|known| Some(known) == id)
        });
        let documents = found.into_iter().map(|stored| self.read(model, stored));
        Ok(documents.collect())
    }

    async fn update_matching(&self, args: Many<'_>) -> Result<Vec<Data>> {
        let model = self.storage.models.collection(args.slug)?;
        let entity = Entity::Collection(args.slug);
        let fields = self.fields(model);
        let query = self.filter(fields, args.locale, args.filter).await?;
        let order = self.many_order(model, &args);
        let operations = update(model, self.locales(), args.data, None)?;
        let has_limit = args.limit.is_some_and(|limit| limit > 0);
        if args.returning.is_none() && !has_limit {
            if !operations.is_empty() {
                self.update_all(model, &query, &operations, entity).await?;
            }
            return Ok(Vec::new());
        }
        let ids = self.sorted_ids(model, query, order, args.limit).await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let own = doc! { "_id": { "$in": &ids } };
        if !operations.is_empty() {
            self.update_all(model, &own, &operations, entity).await?;
        }
        match args.returning {
            Some(select) => self.in_order(model, own, &ids, select).await,
            None => Ok(Vec::new()),
        }
    }

    pub async fn update_many(&self, args: db::UpdateMany) -> Result<Option<Vec<Data>>> {
        let documents = self
            .update_matching(Many {
                slug: &args.collection,
                data: args.data,
                filter: &args.filter,
                locale: args.locale.as_deref(),
                sort: args.sort.as_ref(),
                limit: args.limit,
                returning: args.returning.then_some(args.select.as_ref()),
            })
            .await?;
        Ok(args.returning.then_some(documents))
    }

    pub async fn update_jobs(&self, args: db::UpdateJobs) -> Result<Option<Vec<Data>>> {
        let model = self.storage.models.collection(JOBS)?;
        let entity = Entity::Collection(JOBS);
        let mut data = args.data;
        let has_log = match data.get("log") {
            Some(Value::Array(entries)) => !entries.is_empty(),
            Some(Value::Object(log)) => log.contains_key("$push"),
            _ => false,
        };
        if !has_log {
            data.shift_remove("log");
        }
        let returned = |documents: Vec<Data>| Ok(args.returning.then_some(documents));
        if let Some(id) = &args.id {
            let Some(id) = model.id.of(id) else {
                return returned(Vec::new());
            };
            let returning = args.returning.then_some(None);
            let query = doc! { "_id": id };
            let changed = self
                .update_first_match(model, query, data, false, returning, entity)
                .await?;
            return returned(changed.into_iter().collect());
        }
        let token = data.get("processingToken").and_then(Value::as_str);
        let token = token.map(ToString::to_string);
        let many = Many {
            slug: JOBS,
            data,
            filter: &args.filter,
            locale: None,
            sort: args.sort.as_ref(),
            limit: args.limit,
            returning: args.returning.then_some(None),
        };
        let query = self.filter(self.fields(model), None, &args.filter).await?;
        let order = self.many_order(model, &many);
        if args.limit == Some(1) && order.lookups.is_empty() {
            let operations = update(model, self.locales(), many.data, None)?;
            let options = FindOneAndUpdateOptions::builder()
                .projection((!args.returning).then(|| doc! { "_id": 1 }))
                .sort(order.keys)
                .build();
            let changed = self
                .change(model, &query, &operations, options, entity)
                .await?;
            let changed = changed.map(|stored| self.read(model, stored));
            return returned(changed.into_iter().collect());
        }
        let has_limit = args.limit.is_some_and(|limit| limit > 1);
        let Some(token) = token.filter(|_| has_limit) else {
            return returned(self.update_matching(many).await?);
        };
        let operations = update(model, self.locales(), many.data, None)?;
        let ids = self
            .sorted_ids(model, query.clone(), order, args.limit)
            .await?;
        if ids.is_empty() {
            return returned(Vec::new());
        }
        let own = doc! { "_id": { "$in": &ids } };
        let claim = doc! { "$and": [query, own.clone()] };
        self.update_all(model, &claim, &operations, entity).await?;
        if !args.returning {
            return Ok(None);
        }
        let mut claimed = own;
        claimed.insert("processingToken", token);
        returned(self.in_order(model, claimed, &ids, None).await?)
    }

    pub async fn delete_one(&self, args: db::DeleteOne) -> Result<Option<Data>> {
        let model = self.storage.models.collection(&args.collection)?;
        let query = self.filter(self.fields(model), None, &args.filter).await?;
        if !args.returning {
            self.remove_first(model, &query).await?;
            return Ok(None);
        }
        let projection = self.projection(model, args.select.as_ref());
        let removed = self.remove(model, &query, projection.as_ref()).await?;
        Ok(removed.map(|stored| self.read(model, stored)))
    }

    pub async fn delete_matching(
        &self,
        model: &Model,
        filter: &Where,
        locale: Option<&str>,
    ) -> Result<()> {
        let query = self.filter(self.fields(model), locale, filter).await?;
        self.remove_all(model, &query).await
    }

    pub async fn create_version(&self, args: db::CreateVersion) -> Result<Data> {
        let slug = args.collection_slug.as_str();
        let model = self.storage.models.collection_versions(slug)?;
        let entity = Entity::Collection(slug);
        let mut data = version_data(
            args.autosave,
            args.snapshot,
            args.published_locale,
            args.created_at,
            args.updated_at,
            args.version_data,
        );
        data.insert("parent".into(), args.parent.into());
        let id = Bson::ObjectId(ObjectId::new());
        let (stored, document) = self.add(model, data, id, args.returning, entity).await?;
        let part = |name: &str| stored.get(name).cloned().unwrap_or(Bson::Null);
        let older = doc! {
            "_id": { "$ne": part("_id") },
            "parent": part("parent"),
            "latest": true,
            "updatedAt": { "$lt": part("updatedAt") },
        };
        let unset = doc! { "$unset": { "latest": 1 } };
        self.update_all(model, &older, &unset, entity).await?;
        Ok(document)
    }

    pub async fn create_global_version(&self, args: db::CreateGlobalVersion) -> Result<Data> {
        let slug = args.global_slug.as_str();
        let model = self.storage.models.global_versions(slug)?;
        let entity = Entity::Global(slug);
        let data = version_data(
            args.autosave,
            args.snapshot,
            args.published_locale,
            args.created_at,
            args.updated_at,
            args.version_data,
        );
        let id = Bson::ObjectId(ObjectId::new());
        let (stored, document) = self.add(model, data, id, args.returning, entity).await?;
        let own = stored.get("_id").cloned().unwrap_or(Bson::Null);
        let older = doc! { "_id": { "$ne": own }, "latest": true };
        let unset = doc! { "$unset": { "latest": 1 } };
        self.update_all(model, &older, &unset, entity).await?;
        Ok(document)
    }

    #[allow(clippy::too_many_arguments)]
    async fn update_version_of(
        &self,
        model: &Model,
        entity: Entity<'_>,
        id: Option<Id>,
        filter: &Where,
        locale: Option<&str>,
        data: Data,
        returning: Option<Option<&Select>>,
    ) -> Result<Option<Data>> {
        let mut query = self.filter(self.fields(model), locale, filter).await?;
        if let Some(id) = id {
            let Some(id) = model.id.of(&id) else {
                return Ok(None);
            };
            let own = doc! { "_id": id };
            query = if query.is_empty() {
                own
            } else {
                doc! { "$and": [own, query] }
            };
        }
        self.update_first_match(model, query, data, false, returning, entity)
            .await
    }

    pub async fn update_version(&self, args: db::UpdateVersion) -> Result<Option<Data>> {
        self.update_version_of(
            self.storage.models.collection_versions(&args.collection)?,
            Entity::Collection(&args.collection),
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
        args: db::UpdateGlobalVersion,
    ) -> Result<Option<Data>> {
        self.update_version_of(
            self.storage.models.global_versions(&args.global)?,
            Entity::Global(&args.global),
            args.id,
            &args.filter,
            args.locale.as_deref(),
            args.version_data,
            args.returning.then_some(args.select.as_ref()),
        )
        .await
    }

    pub async fn create_global(&self, args: db::CreateGlobal) -> Result<Data> {
        let model = self.storage.models.global(&args.slug)?;
        let id = Bson::ObjectId(ObjectId::new());
        let entity = Entity::Global(&args.slug);
        let (_, document) = self
            .add(model, args.data, id, args.returning, entity)
            .await?;
        Ok(document)
    }

    pub async fn update_global(&self, args: db::UpdateGlobal) -> Result<Data> {
        let model = self.storage.models.global(&args.slug)?;
        let query = doc! { "globalType": &args.slug };
        let returning = Some(args.select.as_ref());
        let entity = Entity::Global(&args.slug);
        let data = args.data.clone();
        let updated = self
            .update_first_match(model, query, data, false, returning, entity)
            .await?;
        match updated {
            Some(document) => Ok(document),
            None => {
                let args = db::CreateGlobal {
                    returning: args.returning,
                    ..db::CreateGlobal::new(args.slug, args.data)
                };
                self.create_global(args).await
            }
        }
    }

    pub async fn copy(&self, args: db::Copy) -> Result<Data> {
        let model = self.storage.models.collection(&args.collection)?;
        let collection = self.config().collection(&args.collection);
        let custom_id = collection.and_then(|collection| collection.custom_id_type);
        let own_id = args.data.get("id").and_then(Id::from_value);
        if let Some(kind) = custom_id {
            let (name, is_valid) = match kind {
                IdType::Number => ("number", matches!(own_id, Some(Id::Number(_)))),
                IdType::Text => ("text", matches!(own_id, Some(Id::Text(_)))),
            };
            if !is_valid {
                return Err(Error::internal(format!(
                    "Database copy for collection \"{}\" requires data.id to match its custom {name} ID type",
                    args.collection
                )));
            }
        }
        let source = db::FindOne {
            joins: Some(Joins::Disabled),
            filter: args.filter,
            ..db::FindOne::new(args.collection.clone())
        };
        let Some(mut document) = self.find_one(source).await? else {
            return Err(Error::not_found(self.i18n));
        };
        document.shift_remove("id");
        document.extend(args.data);
        renew_rows(&model.level, &mut document);
        self.create(db::Create {
            custom_id: own_id.filter(|_| custom_id.is_some()),
            ..db::Create::new(args.collection, document)
        })
        .await
    }

    pub async fn batch(&self, args: db::Batch) -> Vec<db::BatchResult> {
        let mut results = Vec::with_capacity(args.operations.len());
        let mut has_stopped = false;
        for operation in args.operations {
            if has_stopped {
                results.push(db::BatchResult::Unattempted);
                continue;
            }
            let (returning, document) = match operation {
                db::BatchOperation::Create(args) => {
                    (args.returning, self.create(args).await.map(Some))
                }
                db::BatchOperation::DeleteOne(args) => {
                    let returning = args.returning;
                    let args = db::DeleteOne {
                        returning: true,
                        ..args
                    };
                    (returning, self.delete_one(args).await)
                }
                db::BatchOperation::UpdateOne(args) => {
                    let returning = args.returning;
                    let args = db::UpdateOne {
                        returning: true,
                        ..args
                    };
                    (returning, self.update_one(args).await)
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

fn renew_rows(level: &Level, data: &mut Data) {
    for (name, node) in &level.nodes {
        if let Some(value) = data.get_mut(name) {
            renew_node(node, value);
        }
    }
}

fn renew_node(node: &Node, value: &mut Value) {
    match value {
        Value::Object(locales) if node.is_localized => {
            for value in locales.values_mut() {
                renew_items(&node.kind, value);
            }
        }
        value => renew_items(&node.kind, value),
    }
}

fn renew_items(kind: &Kind, value: &mut Value) {
    match (kind, value) {
        (Kind::Group(level), Value::Object(group)) => renew_rows(level, group),
        (Kind::Rows(level), Value::Array(rows)) => {
            for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                row.insert("id".into(), ObjectId::new().to_hex().into());
                renew_rows(level, row);
            }
        }
        (Kind::Blocks(levels), Value::Array(rows)) => {
            for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                row.insert("id".into(), ObjectId::new().to_hex().into());
                let slug = row.get("blockType").and_then(Value::as_str);
                if let Some(level) = slug.and_then(|slug| levels.get(slug)) {
                    renew_rows(&level.clone(), row);
                }
            }
        }
        _ => {}
    }
}
