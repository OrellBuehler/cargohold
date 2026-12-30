use cargohold_contracts::{Database, Error, Result, SanitizedConfig, db::DbContext};
use cargohold_sql::Schema;
use tracing::info;

use super::run;
use crate::{
    predefined::localize_status::{Localized, STATUS, VERSION_STATUS, localized, without_status},
    sqlite::{
        change::{Change, quote},
        read::read,
        snapshot::{Index, Snapshot},
    },
    statement::literal,
};

struct Script<'a> {
    snapshot: &'a mut Snapshot,
    wanted: &'a Snapshot,
    locales: String,
    suffix: &'a str,
    sql: Vec<String>,
    indexes: Vec<Change>,
}

impl Script<'_> {
    fn has(&self, table: &str, column: &str) -> bool {
        let table = self.snapshot.tables.get(table);
        table.is_some_and(|table| table.columns.contains_key(column))
    }

    fn drop_column(&mut self, name: &str, column: &str) {
        let Some(table) = self.snapshot.tables.get_mut(name) else {
            return;
        };
        if table.columns.shift_remove(column).is_none() {
            return;
        }
        table.indexes.retain(|index, on| {
            let is_kept = !on.columns.iter().any(|it| it == column);
            if !is_kept {
                self.sql.extend(Change::DropIndex(index.clone()).sql());
            }
            is_kept
        });
        let drop = Change::DropColumn {
            table: name.into(),
            column: column.into(),
        };
        self.sql.extend(drop.sql());
    }

    fn add_status(&mut self, main: &str, column: &str) -> Result<()> {
        let name = format!("{main}{}", self.suffix);
        let missing = || Error::internal(format!("There is no column {column} in {name}."));
        let wanted = self.wanted.tables.get(&name).ok_or_else(missing)?;
        let status = wanted.columns.get(column).ok_or_else(missing)?;
        if let Some(existing) = self.snapshot.tables.get_mut(&name) {
            if existing.columns.contains_key(column) {
                return Ok(());
            }
            existing.columns.insert(column.into(), status.clone());
            let is_added = |index: &&Index| {
                let mut columns = index.columns.iter();
                index.columns.iter().any(|it| it == column)
                    && columns.all(|it| existing.columns.contains_key(it))
            };
            let indexes: Vec<_> = wanted.indexes.values().filter(is_added).cloned().collect();
            for index in indexes {
                existing.indexes.insert(index.name.clone(), index.clone());
                self.indexes.push(Change::CreateIndex {
                    table: existing.clone(),
                    index,
                });
            }
            let add = Change::AddColumn {
                table: name,
                column: status.clone(),
                reference: None,
            };
            self.sql.extend(add.sql());
            return Ok(());
        }
        let mut created = wanted.clone();
        let keys = ["id", "_locale", "_parent_id", column];
        let is_key = |name: &String| keys.contains(&name.as_str());
        created.columns.retain(|name, _| is_key(name));
        created
            .indexes
            .retain(|_, index| index.columns.iter().all(is_key));
        created
            .foreign_keys
            .retain(|_, foreign_key| foreign_key.columns_from == ["_parent_id"]);
        self.sql.extend(Change::CreateTable(created.clone()).sql());
        let indexes = created.indexes.values().cloned();
        self.indexes
            .extend(indexes.map(|index| Change::CreateIndex {
                table: created.clone(),
                index,
            }));
        self.snapshot.tables.insert(name, created);
        Ok(())
    }

    fn insert(&mut self, main: &str, column: &str, status: &str) {
        let name = format!("{main}{}", self.suffix);
        let keys = ["id", "_locale", "_parent_id", column];
        let columns = self.snapshot.tables[&name].columns.values();
        let defaults: Vec<_> = columns
            .filter(|it| it.default.is_some() && !keys.contains(&it.name.as_str()))
            .map(|it| format!(", {}", quote(&it.name)))
            .collect();
        self.sql.push(format!(
            "insert into {table} (_locale, _parent_id, {column}{defaults})\n\
             select own._locale, own._parent_id, {status}{nulls}\n\
             from (select locale.value as _locale, doc.id as _parent_id\n\
             from {main} doc cross join json_each({locales}) locale) own\n\
             where not exists (select 1 from {table} it\n\
             where it._parent_id = own._parent_id and it._locale = own._locale);",
            table = quote(&name),
            main = quote(main),
            locales = self.locales,
            nulls = ", null".repeat(defaults.len()),
            defaults = defaults.concat(),
        ));
    }

    fn update(&mut self, main: &str, column: &str, status: &str) {
        self.sql.push(format!(
            "update {} as own set {column} = {status};",
            quote(&format!("{main}{}", self.suffix)),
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
                " and (event.version__status is not 'published' \
                 or event.published_locale is null \
                 or event.published_locale = own._locale)"
            }
            false => "",
        };
        let is_event = match self.has(versions, "snapshot") {
            true => " and event.snapshot is not 1",
            false => "",
        };
        let latest = format!(
            "coalesce((select event.version__status from {versions} event\n\
             join {versions} doc on {same_document}(event.created_at < doc.created_at \
             or event.created_at = doc.created_at and event.id <= doc.id)\n\
             where doc.id = own._parent_id{concerns_locale}{is_event}\n\
             order by event.created_at desc, event.id desc limit 1), 'draft')",
            versions = quote(versions)
        );
        self.fill(versions, VERSION_STATUS, &latest)
    }

    fn main(&mut self, entity: &Localized) -> Result<()> {
        let (main, versions) = (&entity.main, &entity.versions);
        if !self.has(main, STATUS) {
            return Err(without_status(STATUS, main));
        }
        let mut status = format!(
            "(select doc._status from {} doc where doc.id = own._parent_id) = 'published'",
            quote(main)
        );
        if self.has(versions, "published_locale") {
            let versions = quote(versions);
            let same_document = match entity.is_global {
                true => "true",
                false => "version.parent_id = own._parent_id",
            };
            let is_history_cut = match entity.max_versions {
                0 => String::new(),
                max => format!(
                    "\nor (select count(*) from {versions} version where {same_document}) >= {max}"
                ),
            };
            status = format!(
                "{status} and (coalesce((select max(version.published_locale is null\n\
                 or version.published_locale = own._locale)\n\
                 from {versions} version\n\
                 where {same_document} and version.version__status = 'published'), 1)\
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
        let versions = &entity.versions;
        if self.has(versions, "snapshot") {
            self.sql.push(format!(
                "delete from {} where snapshot = 1;",
                quote(versions)
            ));
            self.drop_column(versions, "snapshot");
        }
    }
}

pub fn localize(
    snapshot: &mut Snapshot,
    config: &SanitizedConfig,
    schema: &Schema,
) -> Result<Vec<String>> {
    let wanted = Snapshot::of(schema, snapshot)?;
    let locales = serde_json::to_string(&schema.locales)?;
    let mut script = Script {
        snapshot,
        wanted: &wanted,
        locales: literal(&locales),
        suffix: &schema.options.locales_suffix,
        sql: Vec::new(),
        indexes: Vec::new(),
    };
    for entity in localized(config, schema) {
        let versions = &entity.versions;
        if !script.snapshot.tables.contains_key(versions) {
            info!("Skipping {versions}, which does not exist yet");
            continue;
        }
        if !script.has(versions, VERSION_STATUS) {
            if script.has(&format!("{versions}{}", script.suffix), VERSION_STATUS) {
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
        let indexes = std::mem::take(&mut script.indexes);
        script.sql.extend(indexes.iter().flat_map(Change::sql));
    }
    Ok(script.sql)
}

pub async fn migrate(
    db: &dyn Database,
    ctx: &DbContext,
    config: &SanitizedConfig,
    schema: &Schema,
) -> Result<()> {
    let mut snapshot = read(db, ctx).await?;
    let script = localize(&mut snapshot, config, schema)?;
    if script.is_empty() {
        info!("No status to change to one per language");
    }
    run(db, ctx, &script).await
}
