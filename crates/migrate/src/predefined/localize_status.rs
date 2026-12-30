use cargohold_contracts::{
    Database, Error, Result, SanitizedConfig,
    db::{DbContext, ExecuteScript},
};
use cargohold_sql::{Schema, collection_drafts, global_drafts, snake_case};
use tracing::info;

use crate::{
    database,
    snapshot::{Enum, Index, Snapshot, Table, key, or_public, schema_name},
    statement::{Name, Statement, column_type, literal, quote, sql},
};

pub(crate) const VERSION_STATUS: &str = "version__status";
pub(crate) const STATUS: &str = "_status";

pub(crate) struct Localized {
    pub main: String,
    pub versions: String,
    pub is_global: bool,
    pub max_versions: i64,
}

pub(crate) fn localized(config: &SanitizedConfig, schema: &Schema) -> Vec<Localized> {
    if config.localization.is_none() {
        return Vec::new();
    }
    let named = |slug: &str, is_global: bool, max_versions: Option<i64>| {
        let slug = snake_case(slug);
        let versions = format!("_{slug}{}", schema.options.versions_suffix);
        Some(Localized {
            main: schema.table_name(&slug)?.into(),
            versions: schema.table_name(&versions)?.into(),
            is_global,
            max_versions: max_versions.unwrap_or_default(),
        })
    };
    let collections = config.collections.iter().filter(|collection| {
        collection_drafts(collection).is_some_and(|drafts| drafts.localize_status)
    });
    let globals = config
        .globals
        .iter()
        .filter(|global| global_drafts(global).is_some_and(|drafts| drafts.localize_status));
    collections
        .filter_map(|collection| {
            let versions = collection.versions.get();
            named(&collection.slug, false, versions.map(|it| it.max_per_doc))
        })
        .chain(globals.filter_map(|global| {
            let versions = global.versions.get();
            named(&global.slug, true, versions.map(|it| it.max))
        }))
        .collect()
}

struct Script<'a> {
    schema: &'a str,
    snapshot: &'a mut Snapshot,
    wanted: &'a Snapshot,
    locales: &'a [String],
    suffix: &'a str,
    sql: Vec<String>,
    indexes: Vec<Statement>,
}

impl Script<'_> {
    fn add(&mut self, statement: Statement) {
        self.sql.extend(sql(&[statement]));
    }

    fn has(&self, table: &str, column: &str) -> bool {
        let table = self.snapshot.tables.get(&key(self.schema, table));
        table.is_some_and(|table| table.columns.contains_key(column))
    }

    fn add_enums(&mut self, table: &Table) {
        for column in table.columns.values() {
            let schema = column.type_schema.as_deref();
            let name = key(schema.unwrap_or_default(), &column.kind);
            if self.snapshot.enums.contains_key(&name) {
                continue;
            }
            let Some(values) = self.wanted.enums.get(&name) else {
                continue;
            };
            let values: Enum = values.clone();
            self.add(Statement::CreateEnum(values.clone()));
            self.snapshot.enums.insert(name, values);
        }
    }

    fn drop_column(&mut self, table: &str, column: &str) {
        let Some(table) = self.snapshot.tables.get_mut(&key(self.schema, table)) else {
            return;
        };
        if table.columns.shift_remove(column).is_none() {
            return;
        }
        table.indexes.retain(|_, index| {
            let mut columns = index.columns.iter();
            !columns.any(|it| it.expression == column)
        });
        let name = Name::of(table);
        self.add(Statement::DropColumn(name, column.into()));
    }

    fn add_status(&mut self, main: &str, column: &str) -> Result<()> {
        let name = key(self.schema, &format!("{main}{}", self.suffix));
        let missing = || Error::internal(format!("There is no column {column} in {name}."));
        let wanted = self.wanted.tables.get(&name).ok_or_else(missing)?;
        let status = wanted.columns.get(column).ok_or_else(missing)?;
        let table = Name::of(wanted);
        let of_status = wanted.indexes.values().filter(|index| {
            let mut columns = index.columns.iter();
            columns.any(|it| it.expression == column)
        });
        let of_status: Vec<_> = of_status.cloned().collect();
        let indexes = of_status.iter().cloned();
        let create = |index| Statement::CreateIndex(table.clone(), index);
        if let Some(existing) = self.snapshot.tables.get_mut(&name) {
            if existing.columns.contains_key(column) {
                return Ok(());
            }
            existing.columns.insert(column.into(), status.clone());
            let columns = &existing.columns;
            let is_possible = |index: &Index| {
                let mut used = index.columns.iter();
                used.all(|it| columns.contains_key(&it.expression))
            };
            for index in indexes.filter(is_possible) {
                existing.indexes.insert(index.name.clone(), index.clone());
                self.indexes.push(create(index));
            }
            let only = Table {
                columns: [(column.to_string(), status.clone())].into(),
                ..Table::default()
            };
            self.add_enums(&only);
            self.add(Statement::AddColumn(table, status.clone()));
            return Ok(());
        }
        let mut created = wanted.clone();
        let keys = ["id", "_locale", "_parent_id", column];
        created
            .columns
            .retain(|name, _| keys.contains(&name.as_str()));
        created.indexes.retain(|_, index| {
            let mut columns = index.columns.iter();
            columns.all(|column| keys.contains(&column.expression.as_str()))
        });
        created
            .foreign_keys
            .retain(|_, foreign_key| foreign_key.columns_from == ["_parent_id"]);
        self.add_enums(&created);
        self.add(Statement::CreateTable(created.clone()));
        for foreign_key in created.foreign_keys.values() {
            self.add(Statement::AddForeignKey(table.clone(), foreign_key.clone()));
        }
        let created_indexes = created.indexes.values().cloned();
        self.indexes.extend(created_indexes.map(create));
        self.snapshot.tables.insert(name, created);
        Ok(())
    }

    fn types(&self, main: &str, column: &str) -> Option<[String; 2]> {
        let table = self
            .wanted
            .tables
            .get(&key(self.schema, &format!("{main}{}", self.suffix)))?;
        let kind = |name: &str| Some(column_type(table.columns.get(name)?));
        Some([kind("_locale")?, kind(column)?])
    }

    fn insert(&mut self, main: &str, column: &str, status: &str) {
        let Some([locale, kind]) = self.types(main, column) else {
            return;
        };
        let name = format!("{main}{}", self.suffix);
        let keys = ["id", "_locale", "_parent_id", column];
        let columns = self.snapshot.tables[&key(self.schema, &name)]
            .columns
            .values();
        let defaults: Vec<_> = columns
            .filter(|it| it.default.is_some() && !keys.contains(&it.name.as_str()))
            .map(|it| format!(", {}", quote(&it.name)))
            .collect();
        let table = Name::new(self.schema, &name);
        let locales: Vec<_> = self.locales.iter().map(|locale| literal(locale)).collect();
        self.sql.push(format!(
            "insert into {table} (_locale, _parent_id, {column}{defaults})\n\
             select own._locale, doc.id, ({status})::text::{kind}{nulls}\n\
             from {main} doc cross join unnest(array[{locales}]::{locale}[]) own(_locale)\n\
             where not exists (select from {table} it\n\
             where it._parent_id = doc.id and it._locale = own._locale);",
            main = Name::new(self.schema, main),
            locales = locales.join(", "),
            nulls = ", null".repeat(defaults.len()),
            defaults = defaults.concat(),
        ));
    }

    fn update(&mut self, main: &str, column: &str, status: &str) {
        let Some([_, kind]) = self.types(main, column) else {
            return;
        };
        self.sql.push(format!(
            "update {} own set {column} = ({status})::text::{kind}\n\
             from {} doc where doc.id = own._parent_id;",
            Name::new(self.schema, &format!("{main}{}", self.suffix)),
            Name::new(self.schema, main),
        ));
    }

    fn versions(&mut self, entity: &Localized) -> Result<()> {
        let versions = &entity.versions;
        let same_document = match entity.is_global {
            true => "",
            false => "event.parent_id = doc.parent_id and ",
        };
        let concerns_locale = match self.has(versions, "published_locale") {
            true => {
                " and (event.version__status is distinct from 'published' \
                 or event.published_locale is null \
                 or event.published_locale::text = own._locale::text)"
            }
            false => "",
        };
        let is_event = match self.has(versions, "snapshot") {
            true => " and event.snapshot is not true",
            false => "",
        };
        let latest = format!(
            "coalesce((select event.version__status::text from {} event\n\
             where {same_document}(event.created_at, event.id) <= (doc.created_at, doc.id)\
             {concerns_locale}{is_event}\n\
             order by event.created_at desc, event.id desc limit 1), 'draft')",
            Name::new(self.schema, versions)
        );
        self.fill(versions, VERSION_STATUS, &latest)
    }

    fn main(&mut self, entity: &Localized) -> Result<()> {
        let (main, versions) = (&entity.main, &entity.versions);
        if !self.has(main, STATUS) {
            return Err(without_status(STATUS, main));
        }
        let mut status = "doc._status::text = 'published'".to_string();
        if self.has(versions, "published_locale") {
            let versions = Name::new(self.schema, versions);
            let same_document = match entity.is_global {
                true => "true",
                false => "version.parent_id = doc.id",
            };
            let is_history_cut = match entity.max_versions {
                0 => String::new(),
                max => format!(
                    "\nor (select count(*) from {versions} version where {same_document}) >= {max}"
                ),
            };
            status = format!(
                "{status} and (coalesce((select bool_or(version.published_locale is null\n\
                 or version.published_locale::text = own._locale::text)\n\
                 from {versions} version\n\
                 where {same_document} and version.version__status::text = 'published'), true)\
                 {is_history_cut})"
            );
        }
        let status = format!("case when {status} then 'published' else 'draft' end");
        self.fill(main, STATUS, &status)
    }

    fn fill(&mut self, main: &str, column: &str, status: &str) -> Result<()> {
        self.add_status(main, column)?;
        self.update(main, column, status);
        self.insert(main, column, status);
        Ok(())
    }

    fn snapshots(&mut self, entity: &Localized) {
        let table = &self.snapshot.tables[&key(self.schema, &entity.versions)];
        if table.columns.contains_key("snapshot") {
            let name = Name::of(table);
            self.sql
                .push(format!("delete from {name} where snapshot = true;"));
            self.drop_column(&entity.versions, "snapshot");
        }
    }
}

pub(crate) fn without_status(column: &str, table: &str) -> Error {
    Error::internal(format!(
        "Migration aborted: {column} column not found in {table} table. This migration \
         should only run on schemas that have NOT yet been migrated to per-locale status."
    ))
}

pub fn localize(
    snapshot: &mut Snapshot,
    config: &SanitizedConfig,
    schema: &Schema,
) -> Result<Vec<String>> {
    let wanted = Snapshot::of(schema, snapshot)?;
    let mut script = Script {
        schema: schema_name(schema),
        snapshot,
        wanted: &wanted,
        locales: &schema.locales,
        suffix: &schema.options.locales_suffix,
        sql: Vec::new(),
        indexes: Vec::new(),
    };
    for entity in localized(config, schema) {
        let versions = &entity.versions;
        let Some(table) = script.snapshot.tables.get(&key(script.schema, versions)) else {
            info!("Skipping {versions}, which does not exist yet");
            continue;
        };
        if !table.columns.contains_key(VERSION_STATUS) {
            let locales = key(script.schema, &format!("{versions}{}", script.suffix));
            let locales = script.snapshot.tables.get(&locales);
            if locales.is_some_and(|table| table.columns.contains_key(VERSION_STATUS)) {
                info!("Skipping {versions}, which has a status per language already");
                continue;
            }
            return Err(without_status(VERSION_STATUS, versions));
        }
        script.main(&entity)?;
        script.versions(&entity)?;
        script.drop_column(&entity.main, STATUS);
        script.drop_column(versions, VERSION_STATUS);
        script.snapshots(&entity);
        for index in std::mem::take(&mut script.indexes) {
            script.add(index);
        }
    }
    Ok(script.sql)
}

pub async fn migrate(
    db: &dyn Database,
    ctx: &DbContext,
    config: &SanitizedConfig,
    schema: &Schema,
) -> Result<()> {
    let mut database = database::read(db, ctx, or_public(schema_name(schema))).await?;
    let script = localize(&mut database, config, schema)?;
    if script.is_empty() {
        info!("No status to change to one per language");
        return Ok(());
    }
    db.execute_script(ctx, ExecuteScript::new(script.join("\n")))
        .await
}
