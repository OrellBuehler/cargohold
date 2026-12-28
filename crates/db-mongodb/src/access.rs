use std::sync::Arc;

use cargohold_contracts::{
    Entity, Error, FieldError, I18n, Result, SanitizedConfig, statement_span,
};
use mongodb::{
    ClientSession, Collection,
    bson::{Bson, Document, doc},
    error::ErrorKind,
    options::{Collation, FindOneAndUpdateOptions, FindOptions, Hint, ReturnDocument},
};
use tokio::sync::Mutex;
use tracing::{Instrument, field::display};

use crate::schema::{Model, Models};

pub(crate) type Session = Arc<Mutex<ClientSession>>;

#[derive(Clone, Debug, Default)]
pub(crate) struct Behavior {
    pub allows_additional_keys: bool,
    pub allows_id_on_create: bool,
    pub collation: Option<Collation>,
    pub disables_fallback_sort: bool,
    pub disables_index_hints: bool,
    pub joins_by_queries: bool,
    pub clears_instead_of_drop: bool,
}

#[derive(Debug)]
pub(crate) struct Storage {
    pub database: mongodb::Database,
    pub config: Arc<SanitizedConfig>,
    pub models: Models,
    pub behavior: Behavior,
}

#[derive(Clone)]
pub(crate) struct Access<'a> {
    pub storage: &'a Storage,
    pub session: Option<Session>,
    pub i18n: &'a I18n,
}

trait Optional: Sized {
    fn optional<V>(self, value: Option<V>, set: impl FnOnce(Self, V) -> Self) -> Self {
        match value {
            Some(value) => set(self, value),
            None => self,
        }
    }
}

impl<T> Optional for T {}

macro_rules! run {
    ($access:ident, $operation:expr, $target:expr, $action:expr) => {
        spanned($operation, $target, async {
            match &$access.session {
                Some(session) => {
                    let mut session = session.lock().await;
                    $action.session(&mut *session).await
                }
                None => $action.await,
            }
        })
        .await
    };
}

macro_rules! collect {
    ($access:ident, $operation:expr, $target:expr, $action:expr) => {
        spanned($operation, $target, async {
            let mut documents = Vec::new();
            match &$access.session {
                Some(session) => {
                    let mut session = session.lock().await;
                    let mut cursor = $action.session(&mut *session).await?;
                    while cursor.advance(&mut session).await? {
                        documents.push(Document::try_from(cursor.current())?);
                    }
                }
                None => {
                    let mut cursor = $action.await?;
                    while cursor.advance().await? {
                        documents.push(Document::try_from(cursor.current())?);
                    }
                }
            }
            mongodb::error::Result::Ok(documents)
        })
        .await
    };
}

async fn spanned<T>(
    operation: &str,
    target: Option<&str>,
    work: impl Future<Output = mongodb::error::Result<T>>,
) -> mongodb::error::Result<T> {
    let span = statement_span("mongodb", None, || (operation, target));
    let result = work.instrument(span.clone()).await;
    result.inspect_err(|error| {
        span.record("error.type", "MongoError");
        span.record("otel.status_code", "ERROR");
        span.record("otel.status_description", display(error));
    })
}

impl<'a> Access<'a> {
    pub fn config(&self) -> &'a SanitizedConfig {
        &self.storage.config
    }

    pub fn locales(&self) -> &'a [String] {
        &self.storage.models.locales
    }

    fn collection(&self, model: &Model) -> Collection<Document> {
        self.storage.database.collection(&model.collection)
    }

    pub fn collation(&self, locale: Option<&str>) -> Option<Collation> {
        let collation = self.storage.behavior.collation.as_ref()?;
        let localization = self.config().localization.as_ref();
        let default = localization.map_or("en", |localization| &localization.default_locale);
        let locale = locale.filter(|locale| !matches!(*locale, "all" | "*"));
        let mut collation = collation.clone();
        collation.locale = locale.unwrap_or(default).into();
        Some(collation)
    }

    pub async fn find(
        &self,
        model: &Model,
        filter: Document,
        options: FindOptions,
    ) -> Result<Vec<Document>> {
        let collection = self.collection(model);
        collect!(
            self,
            "find",
            Some(&model.collection),
            collection
                .find(filter.clone())
                .with_options(options.clone())
        )
        .map_err(Error::from)
    }

    pub async fn find_first(
        &self,
        model: &Model,
        filter: Document,
        projection: Option<Document>,
    ) -> Result<Option<Document>> {
        let collection = self.collection(model);
        Ok(run!(
            self,
            "find",
            Some(&model.collection),
            collection
                .find_one(filter.clone())
                .optional(projection.clone(), |find, projection| find
                    .projection(projection))
        )?)
    }

    pub async fn aggregate(
        &self,
        model: &Model,
        pipeline: &[Document],
        collation: Option<Collation>,
    ) -> Result<Vec<Document>> {
        let collection = self.collection(model);
        collect!(
            self,
            "aggregate",
            Some(&model.collection),
            collection
                .aggregate(pipeline.to_vec())
                .optional(collation.clone(), |aggregate, collation| aggregate
                    .collation(collation))
        )
        .map_err(Error::from)
    }

    pub async fn distinct(&self, model: &Model, path: &str, filter: Document) -> Result<Vec<Bson>> {
        let collection = self.collection(model);
        Ok(run!(
            self,
            "distinct",
            Some(&model.collection),
            collection.distinct(path, filter.clone())
        )?)
    }

    pub async fn count(
        &self,
        model: &Model,
        filter: &Document,
        collation: Option<Collation>,
    ) -> Result<i64> {
        let collection = self.collection(model);
        let total = if filter.is_empty() && self.session.is_none() {
            collection.estimated_document_count().await?
        } else {
            let hint = (filter.is_empty() && !self.storage.behavior.disables_index_hints)
                .then(|| Hint::Keys(doc! { "_id": 1 }));
            run!(
                self,
                "count",
                Some(&model.collection),
                collection
                    .count_documents(filter.clone())
                    .optional(hint.clone(), |count, hint| count.hint(hint))
                    .optional(collation.clone(), |count, collation| count
                        .collation(collation))
            )?
        };
        Ok(i64::try_from(total).unwrap_or(i64::MAX))
    }

    pub async fn insert(
        &self,
        model: &Model,
        document: &Document,
        entity: Entity<'_>,
    ) -> Result<()> {
        let collection = self.collection(model);
        run!(
            self,
            "insert",
            Some(&model.collection),
            collection.insert_one(document)
        )
        .map_err(|error| self.explain(entity, error))?;
        Ok(())
    }

    pub async fn update_first(
        &self,
        model: &Model,
        filter: &Document,
        update: &Document,
        is_upsert: bool,
        entity: Entity<'_>,
    ) -> Result<()> {
        let collection = self.collection(model);
        run!(
            self,
            "update",
            Some(&model.collection),
            collection
                .update_one(filter.clone(), update.clone())
                .upsert(is_upsert)
        )
        .map_err(|error| self.explain(entity, error))?;
        Ok(())
    }

    pub async fn update_all(
        &self,
        model: &Model,
        filter: &Document,
        update: &Document,
        entity: Entity<'_>,
    ) -> Result<()> {
        let collection = self.collection(model);
        run!(
            self,
            "update",
            Some(&model.collection),
            collection.update_many(filter.clone(), update.clone())
        )
        .map_err(|error| self.explain(entity, error))?;
        Ok(())
    }

    pub async fn change(
        &self,
        model: &Model,
        filter: &Document,
        update: &Document,
        mut options: FindOneAndUpdateOptions,
        entity: Entity<'_>,
    ) -> Result<Option<Document>> {
        let collection = self.collection(model);
        options.return_document = Some(ReturnDocument::After);
        run!(
            self,
            "findAndModify",
            Some(&model.collection),
            collection
                .find_one_and_update(filter.clone(), update.clone())
                .with_options(options.clone())
        )
        .map_err(|error| self.explain(entity, error))
    }

    pub async fn remove(
        &self,
        model: &Model,
        filter: &Document,
        projection: Option<&Document>,
    ) -> Result<Option<Document>> {
        let collection = self.collection(model);
        Ok(run!(
            self,
            "findAndModify",
            Some(&model.collection),
            collection
                .find_one_and_delete(filter.clone())
                .optional(projection.cloned(), |remove, projection| remove
                    .projection(projection))
        )?)
    }

    pub async fn remove_first(&self, model: &Model, filter: &Document) -> Result<()> {
        let collection = self.collection(model);
        run!(
            self,
            "delete",
            Some(&model.collection),
            collection.delete_one(filter.clone())
        )?;
        Ok(())
    }

    pub async fn remove_all(&self, model: &Model, filter: &Document) -> Result<()> {
        let collection = self.collection(model);
        run!(
            self,
            "delete",
            Some(&model.collection),
            collection.delete_many(filter.clone())
        )?;
        Ok(())
    }

    pub async fn command(&self, command: Document) -> Result<Document> {
        let database = &self.storage.database;
        let name = command.keys().next().map_or("", String::as_str);
        Ok(run!(
            self,
            name,
            None,
            database.run_command(command.clone())
        )?)
    }

    fn explain(&self, entity: Entity<'_>, error: mongodb::error::Error) -> Error {
        let Some(path) = duplicate_path(&error) else {
            return error.into();
        };
        let path = match path.rsplit_once('.') {
            Some((path, locale)) if self.locales().iter().any(|known| known == locale) => path,
            _ => &path,
        };
        let message = match self.i18n.t("error:valueMustBeUnique") {
            key if key == "error:valueMustBeUnique" => "Value must be unique".into(),
            message => message,
        };
        let problem = FieldError {
            label: None,
            locale: None,
            message,
            path: path.into(),
            table_name: None,
        };
        Error::validation(self.i18n, Some(entity), None, vec![problem])
    }
}

fn duplicate_path(error: &mongodb::error::Error) -> Option<String> {
    const DUPLICATE: i32 = 11000;
    let (code, message) = match &*error.kind {
        ErrorKind::Write(mongodb::error::WriteFailure::WriteError(error)) => {
            (error.code, error.message.clone())
        }
        ErrorKind::InsertMany(error) => {
            let error = error.write_errors.as_ref()?.first()?;
            (error.code, error.message.clone())
        }
        ErrorKind::Command(error) => (error.code, error.message.clone()),
        _ => return None,
    };
    if code != DUPLICATE {
        return None;
    }
    let key = message.split("dup key: { ").nth(1);
    if let Some((path, _)) = key.and_then(|key| key.split_once(": ")) {
        return Some(path.into());
    }
    let index = message.split("index: ").nth(1)?;
    Some(index.split_once('_').map_or(index, |(path, _)| path).into())
}
