use cargohold_contracts::{Database, Error, Result, SanitizedConfig, db::DbContext};
use cargohold_sql::Schema;
use tracing::info;

use super::run;
use crate::{
    predefined::localize_status::{
        Added, Localized, STATUS, VERSION_STATUS, localized, without_status,
    },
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

    fn add_status(&mut self, main: &str, column: &str) -> Result<Added> {
        let name = format!("{main}{}", self.suffix);
        let missing = || Error::internal(format!("There is no column {column} in {name}."));
        let wanted = self.wanted.tables.get(&name).ok_or_else(missing)?;
        let status = wanted.columns.get(column).ok_or_else(missing)?;
        if let Some(existing) = self.snapshot.tables.get_mut(&name) {
            if existing.columns.contains_key(column) {
                return Ok(Added::Nothing);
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
            return Ok(Added::Column);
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
        Ok(Added::Table)
    }

    fn insert(&mut self, main: &str, column: &str, status: &str) {
        self.sql.push(format!(
            "insert into {} (_locale, _parent_id, {column})\n\
             select locale.value, doc.id, {status}\n\
             from {} doc cross join json_each({}) locale;",
            quote(&format!("{main}{}", self.suffix)),
            quote(main),
            self.locales,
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
        match self.add_status(versions, VERSION_STATUS)? {
            Added::Table => self.insert(versions, VERSION_STATUS, "doc.version__status"),
            Added::Column => self.update(versions, VERSION_STATUS, &latest),
            Added::Nothing => {}
        }
        self.drop_column(versions, VERSION_STATUS);
        Ok(())
    }

    fn main(&mut self, entity: &Localized) -> Result<()> {
        let (main, versions) = (&entity.main, &entity.versions);
        let has_status = self.has(main, STATUS);
        let added = self.add_status(main, STATUS)?;
        let (id, locale) = match added {
            Added::Table => ("doc.id", "locale.value"),
            _ => ("own._parent_id", "own._locale"),
        };
        let old = match (has_status, &added) {
            (false, _) => "'draft'".into(),
            (true, Added::Table) => "coalesce(doc._status, 'draft')".into(),
            (true, _) => format!(
                "coalesce((select doc._status from {} doc where doc.id = {id}), 'draft')",
                quote(main)
            ),
        };
        let same_document = match entity.is_global {
            true => "true".into(),
            false => format!("version.parent_id = {id}"),
        };
        let status = format!(
            "case when exists (select 1 from {versions} version where {same_document})\n\
             then coalesce((select status.version__status\n\
             from {versions} version join {statuses} status on status._parent_id = version.id\n\
             where {same_document} and status._locale = {locale}\n\
             order by version.created_at desc, version.id desc limit 1), 'draft')\n\
             else {old} end",
            statuses = quote(&format!("{versions}{}", self.suffix)),
            versions = quote(versions),
        );
        match added {
            Added::Table => self.insert(main, STATUS, &status),
            _ => self.update(main, STATUS, &status),
        }
        self.drop_column(main, STATUS);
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
            return Err(without_status(versions));
        }
        script.versions(&entity)?;
        script.main(&entity)?;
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
