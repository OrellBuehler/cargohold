use cargohold_contracts::{
    Document, Error, FieldKind, FlattenedField, Id, Page, Result, Value,
    db::{
        Find, FindGlobal, FindGlobalVersions, Prompt, UpdateGlobal, UpdateGlobalVersion, UpdateOne,
        UpdateVersion,
    },
    field,
};
use cargohold_sql::{
    Context, Options, Schema, Store,
    layout::{Layout, Node, NodeKind},
};
use tracing::info;

use crate::{
    diff::{Mode, changes},
    predefined::relations::path_pattern,
    snapshot::{Snapshot, key, schema_name},
    statement::{Name, Statement, literal, sql},
};

const PAGE: i64 = 100;

#[derive(Debug)]
pub(crate) struct Create;

impl Prompt for Create {
    fn confirm(&self, _question: &str) -> Result<bool> {
        Ok(true)
    }

    fn choose(&self, _question: &str, _answers: &[String]) -> Result<usize> {
        Ok(0)
    }
}

pub struct Steps {
    pub snapshot: Snapshot,
    pub before: String,
    pub after: String,
}

pub(crate) fn options(store: &Store, blocks_as_json: bool) -> Options {
    Options {
        blocks_as_json,
        ..store.schema.options.clone()
    }
}

pub fn create(store: &Store, previous: &Snapshot) -> Result<Steps> {
    let schema = |as_json| Schema::new(&store.config, options(store, as_json));
    let old = schema(false)?;
    let layout = Layout::new(&store.config, &old)?;
    let before = Snapshot::of(&old, previous)?;
    let snapshot = Snapshot::of(&schema(true)?, previous)?;
    let statements = changes(&before, &snapshot, Mode::Migration, Some(&Create))?;
    let add = statements
        .into_iter()
        .filter_map(|statement| match statement {
            Statement::AddColumn(table, mut column) => {
                column.not_null = false;
                Some(Statement::AddColumn(table, column))
            }
            Statement::CreateTable(_) => Some(statement),
            _ => None,
        });
    let add: Vec<_> = add.collect();
    let before = with(&before, &add);
    let rest = changes(&before, &snapshot, Mode::Migration, Some(&Create))?;
    let mut after = leftovers(&layout, &snapshot, schema_name(&store.schema));
    after.extend(sql(&rest));
    Ok(Steps {
        snapshot,
        before: sql(&add).join("\n"),
        after: after.join("\n"),
    })
}

fn with(before: &Snapshot, added: &[Statement]) -> Snapshot {
    let mut snapshot = before.clone();
    for statement in added {
        match statement {
            Statement::AddColumn(table, column) => {
                let key = key(&table.schema, &table.name);
                if let Some(table) = snapshot.tables.get_mut(&key) {
                    table.columns.insert(column.name.clone(), column.clone());
                }
            }
            Statement::CreateTable(table) => {
                let mut table = table.clone();
                table.indexes.clear();
                table.foreign_keys.clear();
                let key = key(&table.schema, &table.name);
                snapshot.tables.insert(key, table);
            }
            _ => {}
        }
    }
    snapshot
}

#[derive(Clone)]
pub(crate) enum Step {
    Field(String),
    Row,
}

impl Step {
    fn pattern(&self) -> String {
        match self {
            Self::Field(name) => path_pattern(name),
            Self::Row => "\\d+".into(),
        }
    }
}

fn add_block_paths(fields: &[Node], prefix: &[Step], paths: &mut Vec<Vec<Step>>) {
    for node in fields {
        let mut path = prefix.to_vec();
        path.push(Step::Field(node.name.clone()));
        match &node.kind {
            NodeKind::Blocks(_) => paths.push(path),
            NodeKind::Group(fields) => add_block_paths(fields, &path, paths),
            NodeKind::Array(rows) => {
                path.push(Step::Row);
                add_block_paths(&rows.fields, &path, paths);
            }
            _ => {}
        }
    }
}

pub(crate) fn block_paths(layout: &Layout) -> Vec<(&str, Vec<Vec<Step>>)> {
    let mut found = Vec::new();
    for entity in layout.entities() {
        let mut paths = Vec::new();
        add_block_paths(&entity.rows.fields, &[], &mut paths);
        let relations = entity.relations.as_ref().map(|relations| &relations.table);
        let tables = [relations, entity.texts.as_ref(), entity.numbers.as_ref()];
        for table in tables.into_iter().flatten().filter(|_| !paths.is_empty()) {
            found.push((table.as_str(), paths.clone()));
        }
    }
    found
}

fn leftovers(layout: &Layout, after: &Snapshot, schema: &str) -> Vec<String> {
    let tables = block_paths(layout).into_iter();
    let tables = tables.filter(|(table, _)| after.tables.contains_key(&key(schema, table)));
    let statements = tables.map(|(table, paths)| {
        let paths = paths.iter().map(|path| {
            let steps: Vec<_> = path.iter().map(Step::pattern).collect();
            steps.join("\\.")
        });
        let paths: Vec<_> = paths.collect();
        let pattern = literal(&format!("^({})\\.", paths.join("|")));
        let table = Name::new(schema, table);
        format!("delete from {table} where path ~ {pattern};")
    });
    statements.collect()
}

fn has_blocks(fields: &[FlattenedField]) -> bool {
    fields
        .iter()
        .any(|field| matches!(field.kind, FieldKind::Blocks(_)) || has_blocks(&field.fields))
}

fn id(doc: &Document) -> Result<Id> {
    let id = doc.get("id").cloned().unwrap_or(Value::Null);
    serde_json::from_value(id).map_err(Error::from)
}

fn log(kind: &str, slug: &str, page: &Page, number: i64) {
    info!(
        "Migrated {} {kind} of {slug} (page {number})",
        page.docs.len()
    );
}

pub async fn copy(store: &Store, context: Context<'_>) -> Result<()> {
    let config = &store.config;
    let from = Store::new(config.clone(), options(store, false))?;
    let to = Store::new(config.clone(), options(store, true))?;
    for collection in &config.collections {
        if !has_blocks(&collection.flattened_fields) {
            continue;
        }
        let slug = &collection.slug;
        for number in 1.. {
            let find = Find::new(slug).sort("id").limit(PAGE).page(number);
            let page = from.find(context, find).await?;
            for doc in &page.docs {
                let update = UpdateOne::new(slug, doc.clone())
                    .filter(field("id").equals(id(doc)?))
                    .returning(false);
                to.update_one(context, update).await?;
            }
            log("documents", slug, &page, number);
            if !page.info.has_next_page {
                break;
            }
        }
        if !collection.versions.is_enabled() {
            continue;
        }
        for number in 1.. {
            let find = Find::new(slug).sort("id").limit(PAGE).page(number);
            let page = from.find_versions(context, find).await?;
            for doc in &page.docs {
                let update = UpdateVersion::new(slug, doc.clone())
                    .id(id(doc)?)
                    .returning(false);
                to.update_version(context, update).await?;
            }
            log("versions", slug, &page, number);
            if !page.info.has_next_page {
                break;
            }
        }
    }
    for global in &config.globals {
        if !has_blocks(&global.flattened_fields) {
            continue;
        }
        let slug = &global.slug;
        if let Some(doc) = from.find_global(context, FindGlobal::new(slug)).await? {
            let update = UpdateGlobal::new(slug, doc).returning(false);
            to.update_global(context, update).await?;
        }
        if !global.versions.is_enabled() {
            continue;
        }
        for number in 1.. {
            let find = FindGlobalVersions::new(slug)
                .sort("id")
                .limit(PAGE)
                .page(number);
            let page = from.find_global_versions(context, find).await?;
            for doc in &page.docs {
                let update = UpdateGlobalVersion::new(slug, doc.clone())
                    .id(id(doc)?)
                    .returning(false);
                to.update_global_version(context, update).await?;
            }
            log("versions", slug, &page, number);
            if !page.info.has_next_page {
                break;
            }
        }
    }
    Ok(())
}
