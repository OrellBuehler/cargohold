use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{Error, Field, I18n, Result, SanitizedConfig, Value, number, text};

use crate::{
    handler::{OperatorHandler, check_handlers},
    layout::{Entity, Layout},
    schema::{IdColumn, Options, Schema},
    sql::Sql,
    versions::collection_drafts,
};

#[derive(Debug)]
pub struct Failure {
    pub unique: Option<Unique>,
    pub error: Error,
}

#[derive(Clone, Debug, Default)]
pub struct Unique {
    pub constraint: Option<String>,
    pub detail: Option<String>,
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        failure.error
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self {
            unique: None,
            error,
        }
    }
}

pub type Rows = Vec<Value>;

#[async_trait]
pub trait Connection: Send + Sync {
    fn in_transaction(&self) -> bool;
    async fn run(&self, statements: Vec<Sql>) -> Result<Vec<Rows>, Failure>;
}

#[derive(Debug)]
pub struct Store {
    pub config: Arc<SanitizedConfig>,
    pub schema: Schema,
    pub allow_id_on_create: bool,
    pub(crate) layout: Layout,
    pub(crate) handlers: Vec<OperatorHandler>,
    default_locale: String,
    id_field: Arc<Field>,
}

#[derive(Clone, Copy)]
pub struct Context<'c> {
    pub connection: &'c dyn Connection,
    pub i18n: &'c I18n,
}

impl Store {
    pub fn new(config: Arc<SanitizedConfig>, options: Options) -> Result<Self> {
        let schema = Schema::new(&config, options)?;
        let default_locale = match &config.localization {
            Some(localization) => localization.default_locale.clone(),
            None => String::new(),
        };
        let id_field = match schema.options.id {
            IdColumn::Serial => number("id").into(),
            IdColumn::Uuid | IdColumn::UuidV7 => text("id").into(),
        };
        Ok(Self {
            handlers: Vec::new(),
            id_field: Arc::new(id_field),
            layout: Layout::new(&config, &schema)?,
            schema,
            config,
            allow_id_on_create: false,
            default_locale,
        })
    }

    pub fn set_operator_handlers(&mut self, handlers: Vec<OperatorHandler>) -> Result<()> {
        check_handlers(&handlers)?;
        self.handlers = handlers;
        Ok(())
    }

    pub(crate) fn id_field(&self) -> Arc<Field> {
        self.id_field.clone()
    }

    pub(crate) fn default_locale(&self) -> &String {
        &self.default_locale
    }

    pub(crate) fn collection(&self, slug: &str) -> Result<&Entity> {
        let entity = self.layout.collections.get(slug);
        entity.ok_or_else(|| Error::internal(format!("The collection {slug} does not exist.")))
    }

    pub(crate) fn collection_versions(&self, slug: &str) -> Result<&Entity> {
        let entity = self.layout.collection_versions.get(slug);
        entity.ok_or_else(|| Error::internal(format!("The collection {slug} has no versions.")))
    }

    pub(crate) fn global(&self, slug: &str) -> Result<&Entity> {
        let entity = self.layout.globals.get(slug);
        entity.ok_or_else(|| Error::internal(format!("The global {slug} does not exist.")))
    }

    pub(crate) fn global_versions(&self, slug: &str) -> Result<&Entity> {
        let entity = self.layout.global_versions.get(slug);
        entity.ok_or_else(|| Error::internal(format!("The global {slug} has no versions.")))
    }
}

impl Store {
    pub(crate) fn has_drafts(&self, slug: &str) -> bool {
        let collection = self.config.collection(slug);
        collection.is_some_and(|collection| collection_drafts(collection).is_some())
    }
}

pub(crate) struct Batch<'c> {
    connection: &'c dyn Connection,
    pending: Vec<Sql>,
    begun: bool,
}

impl<'c> Batch<'c> {
    pub fn new(connection: &'c dyn Connection) -> Self {
        Self {
            connection,
            pending: Vec::new(),
            begun: false,
        }
    }

    pub fn begin(&mut self) {
        if !self.begun && !self.connection.in_transaction() {
            self.begun = true;
            self.pending.insert(0, "begin".into());
        }
    }

    pub fn add(&mut self, sql: Sql) {
        self.pending.push(sql);
    }

    pub async fn fetch(&mut self, statements: Vec<Sql>) -> Result<Vec<Rows>, Failure> {
        let skipped = self.pending.len();
        let mut all = std::mem::take(&mut self.pending);
        all.extend(statements);
        if all.is_empty() {
            return Ok(Vec::new());
        }
        let mut results = self.connection.run(all).await?;
        results.drain(..skipped);
        Ok(results)
    }

    pub async fn finish(&mut self, last: Option<Sql>) -> Result<Rows, Failure> {
        let has_result = last.is_some();
        let mut statements: Vec<Sql> = last.into_iter().collect();
        if self.begun {
            statements.push("commit".into());
        }
        let mut results = self.fetch(statements).await?.into_iter();
        self.begun = false;
        Ok(if has_result {
            results.next().unwrap_or_default()
        } else {
            Rows::new()
        })
    }

    pub async fn abort(self) {
        if self.begun {
            let _ = self.connection.run(vec!["rollback".into()]).await;
        }
    }
}
