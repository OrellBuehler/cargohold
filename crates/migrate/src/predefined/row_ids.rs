use std::collections::{HashMap, HashSet};

use cargohold_contracts::{
    Database, Document, Error, Result, Value,
    db::{DbContext, Execute, ExecuteScript},
};
use cargohold_sql::IdColumn;
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

use crate::{
    diff::{Mode, changes},
    snapshot::{ForeignKey, Index, IndexColumn, Snapshot, Table, key, or_public},
    statement::{Name, literal, quote, sql},
};

pub(crate) const NUMBER: &str = "row_number() over (order by id)";
const UUID: &str = "gen_random_uuid()";
const UUID_V7: &str = "encode(set_bit(set_bit(overlay(uuid_send(gen_random_uuid()) placing \
    substring(int8send((extract(epoch from clock_timestamp()) * 1000)::int8) from 3) \
    from 1 for 6), 52, 1), 53, 1), 'hex')::uuid";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub(crate) create_statements: Vec<String>,
    pub(crate) dialect: String,
    pub(crate) id_type: String,
    pub(crate) index_statements: Vec<String>,
    pub(crate) tables: Vec<PlanTable>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlanTable {
    pub name: String,
    pub columns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversion: Option<Conversion>,
    pub foreign_keys: Vec<Reference>,
    pub key: String,
    pub known_indexes: Vec<String>,
    pub mapping: String,
    #[serde(default)]
    schema: String,
    serial_columns: Vec<String>,
    pub temporary: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Conversion {
    pub new_type: String,
    pub old_type: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Reference {
    pub column: String,
    pub target: String,
}

impl Plan {
    pub(crate) fn check_progress(&self, columns: impl Fn(&PlanTable) -> [bool; 2]) -> Result<bool> {
        let mut converted = 0;
        let tables = self.tables.iter().filter(|it| it.conversion.is_some());
        let tables: Vec<_> = tables.collect();
        for table in &tables {
            let [has_id, has_public_id] = columns(table);
            if !has_id {
                return Err(Error::internal(format!(
                    "Row ID migration cannot find table {}. Restore the expected schema before \
                     migrating.",
                    table.name
                )));
            }
            converted += usize::from(has_public_id);
        }
        if converted > 0 && converted < tables.len() {
            return Err(Error::internal(
                "Incomplete SQL row ID conversion detected. Restore a backup or write a repair \
                 migration before proceeding.",
            ));
        }
        Ok(converted == tables.len())
    }
}

impl PlanTable {
    fn named(&self, name: &str) -> Name {
        Name::new(&self.schema, name)
    }

    fn is(&self, schema: &str, name: &str) -> bool {
        key(&self.schema, &self.name) == key(schema, name)
    }

    fn location(&self) -> [String; 2] {
        [literal(or_public(&self.schema)), literal(&self.name)]
    }
}

fn target(foreign_key: &ForeignKey) -> String {
    let schema = foreign_key.schema_to.as_deref().unwrap_or_default();
    key(schema, &foreign_key.table_to)
}

fn relation_names(snapshot: &Snapshot) -> impl Iterator<Item = String> {
    let tables = snapshot.tables.values().flat_map(|table| {
        std::iter::once(&table.name)
            .chain(table.indexes.keys())
            .chain(table.unique_constraints.keys())
            .chain(table.composite_primary_keys.keys())
            .map(|name| key(&table.schema, name))
    });
    let views = snapshot.views.values();
    let sequences = snapshot.sequences.values();
    tables
        .chain(views.map(|view| key(&view.schema, &view.name)))
        .chain(sequences.map(|sequence| key(&sequence.schema, &sequence.name)))
}

struct Reserved {
    names: HashSet<String>,
    counter: usize,
}

impl Reserved {
    fn name(&mut self, prefix: &str, schema: &str) -> String {
        loop {
            let name = format!("{prefix}{}", self.counter);
            self.counter += 1;
            if self.names.insert(key(schema, &name)) {
                return name;
            }
        }
    }
}

fn row_id_index(table: &Table, wanted: &Table) -> Option<Index> {
    let index = wanted.indexes.values().find(|index| {
        let columns = index.columns.iter();
        let columns: Vec<_> = columns.map(|column| column.expression.as_str()).collect();
        index.is_unique
            && index.filter.as_deref().unwrap_or_default().is_empty()
            && index.columns.iter().all(|column| !column.is_expression)
            && matches!(
                columns[..],
                ["_parent_id", "_locale", "_uuid"] | ["_parent_id", "_uuid"]
            )
    })?;
    let mut index = index.clone();
    let is_localized = |table: &Table| table.columns.contains_key("_locale");
    if is_localized(table) && !is_localized(wanted) {
        let locale = IndexColumn {
            expression: "_locale".into(),
            ..index.columns[0].clone()
        };
        index.columns.insert(1, locale);
    } else if !is_localized(table) && index.columns.len() == 3 {
        index.columns.remove(1);
    }
    Some(index)
}

fn conversion(key: &str, table: &Table, wanted: &Table) -> Result<Option<Conversion>> {
    let has = |table: &Table, name: &str| table.columns.contains_key(name);
    let (Some(id), Some(wanted_id)) = (table.columns.get("id"), wanted.columns.get("id")) else {
        return Ok(None);
    };
    let Some(public_id) = wanted.columns.get("_uuid") else {
        return Ok(None);
    };
    let is_row = has(table, "_order") && has(table, "_parent_id") && !has(table, "_uuid");
    if !is_row || !id.primary_key || !wanted_id.primary_key {
        return Ok(None);
    }
    let is_known = matches!(id.kind.as_str(), "integer" | "numeric" | "text" | "varchar");
    if !is_known || id.kind != public_id.kind {
        return Err(Error::internal(format!(
            "Cannot migrate row IDs in {key}: the public ID type also changed. Migrate those \
             changes separately."
        )));
    }
    Ok(Some(Conversion {
        new_type: wanted_id.kind.clone(),
        old_type: id.kind.clone(),
    }))
}

struct Order<'a> {
    before: &'a Snapshot,
    rebuilt: &'a IndexSet<String>,
    remapped: &'a HashSet<(String, String)>,
    ordered: IndexSet<String>,
    visiting: HashSet<String>,
}

impl Order<'_> {
    fn visit(&mut self, key: &str) -> Result<()> {
        if self.ordered.contains(key) {
            return Ok(());
        }
        if !self.visiting.insert(key.into()) {
            return Err(Error::internal(format!(
                "Row ID migration contains a foreign-key cycle at {key}; write a custom migration."
            )));
        }
        for foreign_key in self.before.tables[key].foreign_keys.values() {
            let target = target(foreign_key);
            if !self.rebuilt.contains(&target) {
                continue;
            }
            let mut columns = foreign_key.columns_to.iter();
            let remapped = columns.find(|column| {
                let column = (target.clone(), (*column).clone());
                self.remapped.contains(&column)
            });
            if let Some(column) = remapped {
                return Err(Error::internal(format!(
                    "Table {key} references {target}.{column}, which also references a converted \
                     row ID. Write a custom migration to preserve this reference."
                )));
            }
            self.visit(&target)?;
        }
        self.visiting.remove(key);
        self.ordered.insert(key.into());
        Ok(())
    }
}

pub fn plan(before: &Snapshot, after: &Snapshot, id: IdColumn) -> Result<(Snapshot, Option<Plan>)> {
    let (snapshot, tables) = convert(before, after)?;
    if tables.is_empty() {
        return Ok((snapshot, None));
    }
    let plan = Plan {
        create_statements: create_statements(&snapshot, &tables)?,
        dialect: "postgresql".into(),
        id_type: id_type(id),
        index_statements: index_statements(&snapshot, &tables)?,
        tables,
    };
    Ok((snapshot, Some(plan)))
}

pub(crate) fn id_type(id: IdColumn) -> String {
    let id = match id {
        IdColumn::Serial => "number",
        IdColumn::Uuid => "uuid",
        IdColumn::UuidV7 => "uuidv7",
    };
    id.into()
}

pub(crate) fn convert(before: &Snapshot, after: &Snapshot) -> Result<(Snapshot, Vec<PlanTable>)> {
    let mut snapshot = before.clone();
    let previous: HashSet<_> = relation_names(before).collect();
    let mut reserved = Reserved {
        names: previous
            .iter()
            .cloned()
            .chain(relation_names(after))
            .collect(),
        counter: 0,
    };
    let mut conversions = IndexMap::new();
    for (key, table) in &before.tables {
        let Some(wanted) = after.tables.get(key) else {
            continue;
        };
        let Some(conversion) = conversion(key, table, wanted)? else {
            continue;
        };
        conversions.insert(key.clone(), conversion);
        let changed = &mut snapshot.tables[key];
        for name in ["id", "_uuid"] {
            let column = wanted.columns[name].clone();
            changed.columns.insert(name.into(), column);
        }
        if let Some(mut index) = row_id_index(table, wanted) {
            if previous.contains(&crate::snapshot::key(&table.schema, &index.name)) {
                index.name = reserved.name("__payload_row_id_idx_", &table.schema);
            }
            changed.indexes.insert(index.name.clone(), index);
        }
    }
    if conversions.is_empty() {
        return Ok((snapshot, Vec::new()));
    }

    let mut rebuilt: IndexSet<String> = conversions.keys().cloned().collect();
    let mut remapped = HashSet::new();
    let mut has_added_table = true;
    while has_added_table {
        has_added_table = false;
        for (key, table) in &before.tables {
            for foreign_key in table.foreign_keys.values() {
                let target = target(foreign_key);
                if rebuilt.contains(&target) && rebuilt.insert(key.clone()) {
                    has_added_table = true;
                }
                if !conversions.contains_key(&target) {
                    continue;
                }
                let is_single = foreign_key.columns_from.len() == 1
                    && foreign_key.columns_to.first().is_some_and(|to| to == "id");
                if !is_single {
                    return Err(Error::internal(format!(
                        "Cannot automatically migrate composite row references in {key}."
                    )));
                }
                let kind = match snapshot.tables[&target].columns["id"].kind.as_str() {
                    "serial" => "integer".into(),
                    kind => kind.to_string(),
                };
                let column = &foreign_key.columns_from[0];
                snapshot.tables[key].columns[column].kind = kind;
                remapped.insert((key.clone(), column.clone()));
            }
        }
    }

    let mut order = Order {
        before,
        rebuilt: &rebuilt,
        remapped: &remapped,
        ordered: IndexSet::new(),
        visiting: HashSet::new(),
    };
    for key in &rebuilt {
        order.visit(key)?;
    }
    let mut tables = Vec::new();
    for key in order.ordered {
        let table = &snapshot.tables[&key];
        if !table.composite_primary_keys.is_empty() || !table.unique_constraints.is_empty() {
            return Err(Error::internal(format!(
                "Row ID migration in {key} has custom key constraints; write a custom migration."
            )));
        }
        let references = table.foreign_keys.values().filter_map(|foreign_key| {
            let target = target(foreign_key);
            let column = foreign_key.columns_from[0].clone();
            conversions
                .contains_key(&target)
                .then_some(Reference { column, target })
        });
        let serial = table.columns.values().filter(|it| it.kind == "serial");
        tables.push(PlanTable {
            name: table.name.clone(),
            columns: table.columns.values().map(|it| it.name.clone()).collect(),
            conversion: conversions.get(&key).cloned(),
            foreign_keys: references.collect(),
            known_indexes: before.tables[&key].indexes.keys().cloned().collect(),
            mapping: reserved.name("__payload_row_map_", &table.schema),
            schema: table.schema.clone(),
            serial_columns: serial.map(|column| column.name.clone()).collect(),
            temporary: reserved.name("__payload_rows_", &table.schema),
            key,
        });
    }
    Ok((snapshot, tables))
}

fn create_statements(snapshot: &Snapshot, tables: &[PlanTable]) -> Result<Vec<String>> {
    let mut empty = snapshot.clone();
    empty.tables.clear();
    empty.views.clear();
    empty.policies.clear();
    let temporary: HashMap<_, _> = tables
        .iter()
        .map(|table| (&table.key, &table.temporary))
        .collect();
    let mut clones = empty.clone();
    for plan in tables {
        let mut table = snapshot.tables[&plan.key].clone();
        table.name.clone_from(&plan.temporary);
        table.indexes.clear();
        for foreign_key in table.foreign_keys.values_mut() {
            foreign_key.table_from.clone_from(&plan.temporary);
            if let Some(name) = temporary.get(&target(foreign_key)) {
                foreign_key.table_to.clone_from(name);
            }
        }
        clones.tables.insert(key(&table.schema, &table.name), table);
    }
    Ok(sql(&changes(&empty, &clones, Mode::Migration, None)?))
}

fn index_statements(snapshot: &Snapshot, tables: &[PlanTable]) -> Result<Vec<String>> {
    let mut without = snapshot.clone();
    for table in tables {
        without.tables[&table.key].indexes.clear();
    }
    Ok(sql(&changes(&without, snapshot, Mode::Migration, None)?))
}

pub async fn migrate(db: &dyn Database, ctx: &DbContext, plan: &str) -> Result<()> {
    let plan: Plan = serde_json::from_str(plan)?;
    if plan.dialect != "postgresql" {
        return Err(Error::internal(format!(
            "The row ID migration was made for {}, not for Postgres.",
            plan.dialect
        )));
    }
    if is_converted(db, ctx, &plan).await? {
        return Ok(());
    }
    check_references(db, ctx, &plan).await?;
    check_custom_objects(db, ctx, &plan).await?;
    let new_id = match plan.id_type.as_str() {
        "number" => NUMBER,
        "uuid" => UUID,
        "uuidv7" => UUID_V7,
        kind => {
            return Err(Error::internal(format!("Unknown ID type: {kind}")));
        }
    };
    let script = plan.statements(|table| numbered(table, new_id))?;
    let script = script.join("\n");
    db.execute_script(ctx, ExecuteScript::new(script)).await
}

async fn rows(db: &dyn Database, ctx: &DbContext, query: String) -> Result<Vec<Document>> {
    db.execute(ctx, Execute::new(query)).await
}

async fn is_converted(db: &dyn Database, ctx: &DbContext, plan: &Plan) -> Result<bool> {
    let mut found = HashMap::new();
    for table in &plan.tables {
        let [schema, name] = table.location();
        let query = format!(
            "select column_name as name from information_schema.columns \
             where table_schema = {schema} and table_name = {name}"
        );
        let columns = rows(db, ctx, query).await?;
        let has = |name| columns.iter().any(|column| column["name"] == name);
        found.insert(&table.key, [has("id"), has("_uuid")]);
    }
    plan.check_progress(|table| found[&table.key])
}

pub(crate) fn drifted(source: &str, target: &str) -> Error {
    Error::internal(format!(
        "SQL row ID migration detected schema drift: table \"{source}\" references \"{target}\" \
         but is outside the migration plan. No tables have been rebuilt. Keep the previous \
         migration snapshot consistent with the database, or write a custom migration to preserve \
         these references."
    ))
}

async fn check_references(db: &dyn Database, ctx: &DbContext, plan: &Plan) -> Result<()> {
    let targets = plan.tables.iter().map(|table| {
        let [schema, name] = table.location();
        format!("({schema}, {name})")
    });
    let targets: Vec<_> = targets.collect();
    let query = format!(
        "select source_schema.nspname as source_schema, source.relname as source_name,
            target_schema.nspname as target_schema, target.relname as target_name
        from pg_constraint reference
            join pg_class source on source.oid = reference.conrelid
            join pg_namespace source_schema on source_schema.oid = source.relnamespace
            join pg_class target on target.oid = reference.confrelid
            join pg_namespace target_schema on target_schema.oid = target.relnamespace
        where reference.contype = 'f'
            and (target_schema.nspname::text, target.relname::text) in ({})",
        targets.join(", ")
    );
    for reference in rows(db, ctx, query).await? {
        let text = |name: &str| reference[name].as_str().unwrap_or_default();
        let (schema, name) = (text("source_schema"), text("source_name"));
        if !plan.tables.iter().any(|table| table.is(schema, name)) {
            let target = format!("{}.{}", text("target_schema"), text("target_name"));
            return Err(drifted(&format!("{schema}.{name}"), &target));
        }
    }
    Ok(())
}

async fn check_custom_objects(db: &dyn Database, ctx: &DbContext, plan: &Plan) -> Result<()> {
    for table in &plan.tables {
        let [schema, name] = table.location();
        let known: Vec<_> = table.known_indexes.iter().map(|it| literal(it)).collect();
        let query = format!(
            "select exists(select from pg_trigger where tgrelid = c.oid and not tgisinternal)
                or c.relacl is not null
                or exists(select from pg_index i join pg_class index on index.oid = i.indexrelid
                    where i.indrelid = c.oid and not i.indisprimary
                        and index.relname <> all(array[{}]::text[])) as has_custom
            from pg_class c
            where c.relname = {name}
                and c.relnamespace = (select oid from pg_namespace where nspname = {schema})",
            known.join(", ")
        );
        let found = rows(db, ctx, query).await?;
        if found
            .iter()
            .any(|row| row["has_custom"] == Value::Bool(true))
        {
            return Err(Error::internal(format!(
                "Table {} has custom triggers, grants, or indexes. Write a custom row ID \
                 migration to preserve them.",
                table.name
            )));
        }
    }
    Ok(())
}

fn storage_type(kind: &str) -> Result<&str> {
    match kind {
        "serial" => Ok("integer"),
        "text(36)" => Ok("text"),
        "integer" | "numeric" | "text" | "uuid" | "varchar" => Ok(kind),
        _ => Err(Error::internal(format!(
            "Unsupported row ID storage type: {kind}"
        ))),
    }
}

pub(crate) fn numbered(table: &PlanTable, new_id: &str) -> Vec<String> {
    let (mapping, source) = (table.named(&table.mapping), table.named(&table.name));
    vec![format!(
        "insert into {mapping} select id, {new_id} from {source};"
    )]
}

impl Plan {
    pub(crate) fn statements(
        &self,
        new_ids: impl Fn(&PlanTable) -> Vec<String>,
    ) -> Result<Vec<String>> {
        let mut statements = Vec::new();
        for table in &self.tables {
            let Some(conversion) = &table.conversion else {
                continue;
            };
            let mapping = table.named(&table.mapping);
            let old_type = storage_type(&conversion.old_type)?;
            let new_type = storage_type(&conversion.new_type)?;
            statements.push(format!(
            "create table {mapping} (old_id {old_type} primary key, new_id {new_type} not null unique);"
        ));
            statements.extend(new_ids(table));
        }
        statements.extend(self.create_statements.iter().cloned());
        for table in &self.tables {
            statements.push(copy(self, table)?);
        }
        for table in self.tables.iter().rev() {
            statements.push(format!("drop table {};", table.named(&table.name)));
        }
        for table in &self.tables {
            let name = table.named(&table.name);
            statements.push(format!(
                "alter table {} rename to {};",
                table.named(&table.temporary),
                quote(&table.name)
            ));
            for column in &table.serial_columns {
                statements.push(format!(
                    "select setval(pg_get_serial_sequence({}, {}), coalesce((select max({column}) \
                 from {name}), 1), exists(select from {name}));",
                    literal(&name.to_string()),
                    literal(column),
                    column = quote(column),
                ));
            }
        }
        statements.extend(self.index_statements.iter().cloned());
        for table in self.tables.iter().filter(|it| it.conversion.is_some()) {
            statements.push(format!("drop table {};", table.named(&table.mapping)));
        }
        Ok(statements)
    }
}

fn copy(plan: &Plan, table: &PlanTable) -> Result<String> {
    let mapped = |mapping: Name, column: &str| {
        let column = quote(column);
        format!("(select new_id from {mapping} where old_id = source.{column})")
    };
    let mut values = Vec::new();
    for column in &table.columns {
        let mut references = table.foreign_keys.iter();
        values.push(match (column.as_str(), &table.conversion) {
            ("id", Some(_)) => mapped(table.named(&table.mapping), "id"),
            ("_uuid", Some(_)) => "source.id".into(),
            _ => match references.find(|reference| reference.column == *column) {
                Some(reference) => {
                    let mut tables = plan.tables.iter();
                    let parent = tables.find(|table| table.key == reference.target);
                    let parent = parent.ok_or_else(|| {
                        let target = &reference.target;
                        Error::internal(format!("The row ID plan has no table {target}."))
                    })?;
                    mapped(parent.named(&parent.mapping), column)
                }
                None => format!("source.{}", quote(column)),
            },
        });
    }
    let columns: Vec<_> = table.columns.iter().map(|it| quote(it)).collect();
    Ok(format!(
        "insert into {} ({}) select {} from {} as source;",
        table.named(&table.temporary),
        columns.join(", "),
        values.join(", "),
        table.named(&table.name),
    ))
}
