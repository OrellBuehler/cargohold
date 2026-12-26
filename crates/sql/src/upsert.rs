use std::collections::HashMap;

use cargohold_contracts::{
    Document, Entity as Owner, Error, FieldError, Id, Result, Select, Value, json, now_iso,
};
use indexmap::IndexMap;

use crate::{
    layout::{Entity, Relations},
    read::{Plan, Reading, convert, returned},
    schema::{Column, ColumnKind, IdColumn, Table},
    sql::{Sql, bind_column, value_text},
    sqlite,
    store::{Batch, Context, Failure, Store},
    write::{
        Cell, Mode, Push, Related, Row, Side, Spot, Target, Writes, is_main_row_only, is_truthy,
        writes,
    },
};

const MAX_BINDS: usize = 65_535;

pub(crate) struct Save<'a> {
    pub entity: &'a Entity,
    pub owner: Owner<'a>,
    pub id: Option<Value>,
    pub matching: Option<Sql>,
    pub filter: Option<Sql>,
    pub before: Vec<Sql>,
    pub data: Document,
    pub custom_id: Option<Id>,
    pub restoring: bool,
    pub is_version: bool,
    pub returning: bool,
    pub select: Option<&'a Select>,
}

impl<'a> Save<'a> {
    pub fn new(entity: &'a Entity, owner: Owner<'a>, data: Document) -> Self {
        Self {
            entity,
            owner,
            id: None,
            matching: None,
            filter: None,
            before: Vec::new(),
            data,
            custom_id: None,
            restoring: false,
            is_version: false,
            returning: true,
            select: None,
        }
    }
}

pub(crate) struct Saved {
    pub id: Value,
    pub document: Option<Document>,
}

type Groups<'a> = IndexMap<&'a str, Vec<(Value, Target<'a>)>>;

fn equals(sql: &mut Sql, column: &str, value: &Value) {
    sql.name(column).push(" = ").bind(value_text(value));
}

fn path_pattern(prefix: &str) -> String {
    let mut pattern = String::with_capacity(prefix.len() + 1);
    for character in prefix.chars() {
        if matches!(character, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern + "%"
}

fn starts_with(column: &str, prefix: &str) -> Sql {
    let mut pattern = Sql::from(" like ");
    pattern.bind(Some(path_pattern(prefix)));
    let length = prefix.chars().count();
    let mut start = Sql::from(format!(", 1, {length}) = ").as_str());
    start.bind(Some(prefix.into()));
    let mut sql = Sql::default();
    sql.either("", "substr(")
        .name(column)
        .either(pattern, start);
    sql
}

fn any_locale(column: &str, locales: &[&str]) -> Sql {
    let locales = locales.iter().map(|&locale| Some(locale.to_string()));
    let mut sql = Sql::default();
    sql.name(column).is_any(locales);
    sql
}

fn delete_children(table: &str, parent_column: &str, parent: &Value) -> Sql {
    let mut sql = Sql::from("delete from ");
    sql.table(table).push(" where ");
    equals(&mut sql, parent_column, parent);
    sql
}

fn except_pushed(sql: &mut Sql, table: &Table, columns: [&str; 2], pushes: &[&Push<'_>]) {
    if pushes.is_empty() {
        return;
    }
    let [path, locale] = columns;
    let kept = pushes.iter().map(|push| {
        let mut kept = starts_with(path, &push.path);
        if !push.locales.is_empty() && table.columns.contains_key(locale) {
            let locales: Vec<_> = push.locales.iter().map(String::as_str).collect();
            kept.push(" and ").append(any_locale(locale, &locales));
        }
        kept
    });
    sql.push(" and not coalesce(")
        .append(Sql::joined(" or ", kept))
        .push(", false)");
}

impl Store {
    fn table(&self, name: &str) -> Result<&Table> {
        self.schema
            .table(name)
            .ok_or_else(|| Error::internal(format!("There is no table {name}.")))
    }

    pub(crate) fn select_by_id(entity: &Entity, plan: &Plan<'_>, id: &Value) -> Sql {
        let mut sql = Sql::from("select ");
        sql.append(plan.expression()).push(" from ");
        sql.table(&entity.rows.table).push(" doc where doc.");
        equals(&mut sql, "id", id);
        sql
    }

    pub(crate) async fn save(&self, ctx: Context<'_>, save: Save<'_>) -> Result<Option<Saved>> {
        let (entity, owner, id) = (save.entity, save.owner, save.id.clone());
        let mut batch = self.new_batch(ctx);
        match self.save_rows(&mut batch, save).await {
            Ok(saved) => Ok(saved),
            Err(failure) => {
                batch.abort().await;
                Err(self.explain(ctx, entity, owner, id.as_ref(), failure))
            }
        }
    }

    pub(crate) fn explain(
        &self,
        ctx: Context<'_>,
        entity: &Entity,
        owner: Owner<'_>,
        id: Option<&Value>,
        failure: Failure,
    ) -> Error {
        let Some(unique) = failure.unique else {
            return failure.error;
        };
        let table = &entity.rows.table;
        let known = unique
            .constraint
            .as_deref()
            .and_then(|constraint| self.schema.constraint_path(table, constraint));
        let detail = unique.detail.as_deref().and_then(|detail| {
            let columns = detail.split_once("Key (")?.1;
            Some(columns.split_once(")=(")?.0)
        });
        let message = match ctx.i18n.t("error:valueMustBeUnique") {
            key if key == "error:valueMustBeUnique" => "Value must be unique".into(),
            message => message,
        };
        let error = FieldError {
            label: None,
            locale: None,
            message,
            path: known.or(detail).unwrap_or_default().into(),
            table_name: Some(table.clone()),
        };
        let id = id.and_then(Id::from_value);
        Error::validation(ctx.i18n, Some(owner), id.as_ref(), vec![error])
    }

    async fn save_rows(
        &self,
        batch: &mut Batch<'_>,
        save: Save<'_>,
    ) -> Result<Option<Saved>, Failure> {
        let Save {
            entity,
            id,
            matching,
            filter,
            before,
            mut data,
            custom_id,
            restoring,
            is_version,
            returning,
            select,
            ..
        } = save;
        let target = match (&id, matching) {
            (Some(id), _) => {
                let mut target = Sql::default();
                target.bind(value_text(id));
                Some(target)
            }
            (None, matching) => matching,
        };
        let is_update = target.is_some();
        let own_id = data.get("id").filter(|_| self.allow_id_on_create).cloned();
        let table = self.table(&entity.rows.table)?;
        let is_missing = |data: &Document| !data.get("createdAt").is_some_and(is_truthy);
        let created_at = table.columns.get("createdAt");
        if !is_update && is_missing(&data) {
            data.insert("createdAt".into(), now_iso().into());
        } else if created_at.is_some_and(|column| column.not_null) && is_missing(&data) {
            data.shift_remove("createdAt");
        }
        let mode = Mode {
            atomic: is_update && !restoring && is_main_row_only(&entity.rows.fields, &data),
            restoring,
            blank_locales: if is_version {
                &self.schema.locales
            } else {
                &[]
            },
        };
        let mut writes = writes(&entity.rows, data, mode)?;
        if !is_update && let Some(id) = custom_id.map(Value::from).or(own_id) {
            writes.main.row.insert("id", Cell::Value(id));
        }
        let plan = match returning {
            true => Some(Plan::new(self, entity, Reading::new(select))?),
            false => None,
        };
        let is_simple = writes.is_simple() && !(self.is_sqlite() && plan.is_some());
        if !is_simple || !before.is_empty() {
            batch.begin();
        }
        before.into_iter().for_each(|sql| batch.add(sql));
        let id_kind = entity.rows.id_kind(&self.schema);
        let output = match &plan {
            Some(plan) if is_simple => plan.expression(),
            _ => {
                let mut id = Sql::default();
                id.either("\"doc\".", "").push("\"id\"");
                returned(&[(id_kind, id)])
            }
        };
        let row = std::mem::take(&mut writes.main.row);
        let statement = match target {
            None => {
                let mut sql = self.insert(table, &[&row], " as doc")?.remove(0);
                sql.push(" returning ").append(output);
                Some(sql)
            }
            Some(target) => {
                let only_relations =
                    !(writes.relation_pushes.is_empty() && writes.relation_removals.is_empty());
                let is_needless = only_relations
                    && writes.main.locales.is_empty()
                    && row
                        .keys()
                        .all(|key| ["createdAt", "updatedAt"].contains(key));
                let mut sql = Self::update(table, if is_needless { None } else { Some(&row) });
                sql.push(" where doc.\"id\" = ").append(target);
                if let Some(filter) = filter {
                    sql.push(" and (").append(filter).push(")");
                }
                if row.is_empty() || is_needless {
                    if is_simple && plan.is_none() && id.is_some() {
                        None
                    } else {
                        let mut select = Sql::from("select ");
                        select.append(output).append(sql);
                        if !is_simple {
                            select.either(" for no key update", "");
                        }
                        Some(select)
                    }
                } else {
                    sql.push(" returning ").append(output);
                    Some(sql)
                }
            }
        };
        let id = match (id, statement) {
            (Some(id), None) => {
                return Ok(Some(Saved { id, document: None }));
            }
            (id, Some(statement)) if is_simple => {
                let Some(mut row) = batch.finish(Some(statement)).await?.into_iter().next() else {
                    return Ok(None);
                };
                return Ok(Some(match &plan {
                    Some(plan) => {
                        let document = plan.document(row);
                        Saved {
                            id: document["id"].clone(),
                            document: Some(document),
                        }
                    }
                    None => Saved {
                        id: id.unwrap_or_else(|| convert(id_kind, row[0].take())),
                        document: None,
                    },
                }));
            }
            (_, Some(statement)) => {
                let rows = batch.fetch(vec![statement]).await?;
                let Some(mut row) = rows.into_iter().flatten().next() else {
                    batch.finish(None).await?;
                    return Ok(None);
                };
                convert(id_kind, row[0].take())
            }
            (None, None) => return Ok(None),
        };
        self.save_children(batch, entity, &id, writes, is_update, restoring)
            .await?;
        let select = plan
            .as_ref()
            .map(|plan| Self::select_by_id(entity, plan, &id));
        let rows = batch.finish(select).await?;
        let document = match (&plan, rows.into_iter().next()) {
            (Some(plan), Some(row)) => Some(plan.document(row)),
            _ => None,
        };
        Ok(Some(Saved { id, document }))
    }

    async fn save_children<'a>(
        &self,
        batch: &mut Batch<'_>,
        entity: &'a Entity,
        id: &Value,
        mut writes: Writes<'a>,
        is_update: bool,
        restoring: bool,
    ) -> Result<(), Failure> {
        let rows = &entity.rows;
        if is_update {
            self.clear(batch, entity, id, &writes, restoring)?;
        }
        if let Some(locales) = &rows.locales
            && !writes.main.locales.is_empty()
        {
            if is_update {
                batch.add(delete_children(locales, "_parent_id", id));
            }
            let values = locale_rows(std::mem::take(&mut writes.main.locales), id);
            self.insert_all(batch, locales, &values)?;
        }
        for (table, choices) in std::mem::take(&mut writes.main.choices) {
            let values: Vec<_> = choices
                .into_iter()
                .map(|choice| choice_row(choice, id))
                .collect();
            self.insert_all(batch, table, &values)?;
        }
        let mut groups = Groups::new();
        if !writes.pushes.is_empty() {
            self.place_pushed(batch, id, &mut writes, &mut groups)
                .await?;
        }
        let Side {
            texts,
            numbers,
            relations,
            blocks,
        } = writes.side;
        for (table, items, key) in [
            (&entity.texts, texts, "text"),
            (&entity.numbers, numbers, "number"),
        ] {
            if let Some(table) = table {
                let values = items.into_iter().map(|item| {
                    let mut row = spot_row(item.spot, item.order, id);
                    row.insert(key, Cell::Value(item.value));
                    row
                });
                self.insert_all(batch, table, &values.collect::<Vec<_>>())?;
            }
        }
        if let Some(target) = &entity.relations {
            self.save_relations(
                batch,
                target,
                id,
                relations,
                writes.relation_pushes,
                writes.relation_removals,
            )?;
        }
        for (table, targets) in blocks.into_iter().chain(writes.main.arrays) {
            let group = groups.entry(table).or_default();
            group.extend(targets.into_iter().map(|target| (id.clone(), target)));
        }
        self.insert_rows(batch, groups).await
    }

    fn clear(
        &self,
        batch: &mut Batch<'_>,
        entity: &Entity,
        id: &Value,
        writes: &Writes<'_>,
        restoring: bool,
    ) -> Result<()> {
        let pushes: Vec<_> = writes.pushes.values().collect();
        let side = &writes.side;
        let texts = side.texts.iter().map(|item| &item.spot);
        let numbers = side.numbers.iter().map(|item| &item.spot);
        let relations = side.relations.iter().map(|relation| &relation.spot);
        let texts: Vec<_> = texts.chain(&writes.cleared_texts).collect();
        let numbers: Vec<_> = numbers.chain(&writes.cleared_numbers).collect();
        let relations: Vec<_> = relations.chain(&writes.cleared_relations).collect();
        let relations_table = entity.relations.as_ref().map(|relations| &relations.table);
        for (table, spots) in [
            (entity.texts.as_ref(), texts),
            (entity.numbers.as_ref(), numbers),
            (relations_table, relations),
        ] {
            let Some(table) = table else { continue };
            let table = self.table(table)?;
            if restoring {
                batch.add(delete_children(&table.name, "parent_id", id));
                continue;
            }
            if !writes.cleared_prefixes.is_empty() {
                let mut sql = delete_children(&table.name, "parent_id", id);
                let prefixes = writes.cleared_prefixes.iter();
                let prefixes = prefixes.map(|prefix| starts_with("path", prefix));
                sql.push(" and (")
                    .append(Sql::joined(" or ", prefixes))
                    .push(")");
                except_pushed(&mut sql, table, ["path", "locale"], &pushes);
                batch.add(sql);
            }
            let mut paths: IndexMap<Option<&str>, Vec<&str>> = IndexMap::new();
            for spot in spots {
                let covered = writes
                    .cleared_prefixes
                    .iter()
                    .any(|prefix| spot.path.starts_with(prefix));
                if !covered || !pushes.is_empty() {
                    let paths = paths.entry(spot.locale.as_deref()).or_default();
                    if !paths.contains(&spot.path.as_str()) {
                        paths.push(&spot.path);
                    }
                }
            }
            for (locale, paths) in paths {
                let paths = paths.into_iter().map(|path| Some(path.to_string()));
                let mut sql = delete_children(&table.name, "parent_id", id);
                sql.push(" and \"path\"").is_any(paths);
                if table.columns.contains_key("locale") {
                    match locale {
                        Some(locale) => {
                            sql.push(" and ");
                            equals(&mut sql, "locale", &locale.into());
                        }
                        None => {
                            sql.push(" and \"locale\" is null");
                        }
                    }
                }
                batch.add(sql);
            }
        }
        for table in writes.main.arrays.keys() {
            let mut sql = delete_children(table, "_parent_id", id);
            if let Some(push) = writes.pushes.get(table)
                && !push.locales.is_empty()
            {
                let locales: Vec<_> = push.locales.iter().map(String::as_str).collect();
                sql.push(" and not ")
                    .append(any_locale("_locale", &locales));
            }
            batch.add(sql);
        }
        for table in &writes.cleared_blocks {
            let mut sql = delete_children(table, "_parent_id", id);
            except_pushed(&mut sql, self.table(table)?, ["_path", "_locale"], &pushes);
            batch.add(sql);
        }
        for (table, locales) in &writes.cleared_choices {
            if restoring || !locales.is_empty() {
                let mut sql = delete_children(table, "parent_id", id);
                if !restoring && self.table(table)?.columns.contains_key("locale") {
                    let mut scopes = Vec::new();
                    let named: Vec<_> = locales.iter().flatten().map(String::as_str).collect();
                    if !named.is_empty() {
                        scopes.push(any_locale("locale", &named));
                    }
                    if locales.contains(&None) {
                        scopes.push("\"locale\" is null".into());
                    }
                    sql.push(" and (")
                        .append(Sql::joined(" or ", scopes))
                        .push(")");
                }
                batch.add(sql);
            }
        }
        Ok(())
    }

    fn save_relations(
        &self,
        batch: &mut Batch<'_>,
        target: &Relations,
        id: &Value,
        relations: Vec<Related>,
        pushed: Vec<Related>,
        removed: Vec<Related>,
    ) -> Result<()> {
        let column = |relation: &Related| {
            let column = target.targets.get(&relation.to);
            column.filter(|_| is_truthy(&relation.id))
        };
        let columns = &self.table(&target.table)?.columns;
        let mut values = Vec::with_capacity(relations.len());
        for relation in relations {
            let key = columns.get_key_value(&format!("{}ID", relation.to));
            let (Some((key, _)), Some(_)) = (key, column(&relation)) else {
                continue;
            };
            let mut row = spot_row(relation.spot, relation.order, id);
            row.insert(key.as_str(), Cell::Value(relation.id));
            values.push(row);
        }
        self.insert_all(batch, &target.table, &values)?;
        let matches = |sql: &mut Sql, relation: &Related, column: &Column| {
            equals(sql, "parent_id", id);
            sql.push(" and ");
            equals(sql, "path", &relation.spot.path.as_str().into());
            if target.has_locale {
                sql.push(" and \"locale\" is not distinct from ")
                    .bind(relation.spot.locale.clone());
            }
            sql.push(" and ");
            equals(sql, &column.name, &relation.id);
        };
        for relation in pushed {
            let Some(column) = column(&relation) else {
                continue;
            };
            let mut sql = Sql::from("insert into ");
            sql.table(&target.table)
                .push(" (\"parent_id\", \"path\", \"order\", ")
                .name(&column.name);
            if target.has_locale {
                sql.push(", \"locale\"");
            }
            sql.push(") select ").bind(value_text(id));
            sql.either(
                format!("::{}", self.id_type(&target.table, "parent")?).as_str(),
                "",
            );
            sql.push(", ").bind(Some(relation.spot.path.clone()));
            sql.push(", (select coalesce(max(\"order\"), 0) + 1 from ");
            sql.table(&target.table).push(" where ");
            equals(&mut sql, "parent_id", id);
            sql.push("), ").bind(value_text(&relation.id));
            sql.cast(&column.kind);
            if target.has_locale {
                sql.push(", ").bind(relation.spot.locale.clone());
                sql.cast(&ColumnKind::Locale);
            }
            sql.push(" where not exists (select 1 from ");
            sql.table(&target.table).push(" where ");
            matches(&mut sql, &relation, column);
            sql.push(")");
            batch.add(sql);
        }
        for relation in removed {
            let Some(column) = column(&relation) else {
                continue;
            };
            let mut sql = Sql::from("delete from ");
            sql.table(&target.table).push(" where ");
            matches(&mut sql, &relation, column);
            batch.add(sql);
        }
        Ok(())
    }

    fn id_type(&self, table: &str, key: &str) -> Result<String> {
        let column = self.table(table)?.columns.get(key);
        column
            .map(|column| column.kind.type_name())
            .ok_or_else(|| Error::internal(format!("The table {table} has no column {key}.")))
    }

    async fn place_pushed<'a>(
        &self,
        batch: &mut Batch<'_>,
        id: &Value,
        writes: &mut Writes<'a>,
        groups: &mut Groups<'a>,
    ) -> Result<(), Failure> {
        let pushes = std::mem::take(&mut writes.pushes);
        let positions = pushes.keys().map(|table| {
            let has_locale = self
                .schema
                .table(table)
                .is_some_and(|table| table.columns.contains_key("_locale"));
            let locale = if has_locale { "\"_locale\"" } else { "null" };
            let mut sql = Sql::from("select ");
            sql.array().push(locale);
            sql.push(", max(\"_order\"), count(*)) from ").table(table);
            sql.push(" where ");
            equals(&mut sql, "_parent_id", id);
            if has_locale {
                sql.push(" group by \"_locale\"");
            }
            sql
        });
        let positions = batch.fetch(positions.collect()).await?;
        for ((table, push), positions) in pushes.into_iter().zip(positions) {
            let has_locale = self.table(table)?.columns.contains_key("_locale");
            let mut positions: HashMap<Value, (i64, i64)> = positions
                .into_iter()
                .map(|row| {
                    let number = |index: usize| row[index].as_i64().unwrap_or_default();
                    (row[0].clone(), (number(1), number(2)))
                })
                .collect();
            for (mut target, side) in push.rows {
                let locale = match target.row.get("_locale") {
                    Some(Cell::Value(locale)) => locale.clone(),
                    _ => Value::Null,
                };
                let (last, count) = positions.entry(locale).or_default();
                *last += 1;
                target.row.insert("_order", Cell::Value((*last).into()));
                let index = if has_locale { *last - 1 } else { *count };
                *count += 1;
                writes.side.adopt(side, &format!("{}{index}.", push.path));
                groups.entry(table).or_default().push((id.clone(), target));
            }
        }
        Ok(())
    }

    async fn insert_rows(
        &self,
        batch: &mut Batch<'_>,
        mut groups: Groups<'_>,
    ) -> Result<(), Failure> {
        while !groups.is_empty() {
            let mut statements = Vec::new();
            let mut waiting = Vec::new();
            for (table, mut targets) in std::mem::take(&mut groups) {
                if targets.is_empty() {
                    continue;
                }
                let locales = format!("{table}{}", self.schema.options.locales_suffix);
                let locales = self.schema.tables.contains_key(&locales).then_some(locales);
                let has_children = targets.iter().any(|(_, target)| {
                    !target.choices.values().all(Vec::is_empty)
                        || !target.arrays.values().all(Vec::is_empty)
                        || locales.is_some() && !target.locales.is_empty()
                });
                for (parent, target) in &mut targets {
                    target.row.insert("_parentID", Cell::Value(parent.clone()));
                }
                let definition = self.table(table)?;
                let rows: Vec<_> = targets.iter().map(|(_, target)| &target.row).collect();
                let inserts = self.insert(definition, &rows, "")?;
                if !has_children {
                    inserts.into_iter().for_each(|sql| batch.add(sql));
                    continue;
                }
                let columns: Vec<_> = ["id", "_parentID", "_path", "_locale", "_order"]
                    .into_iter()
                    .filter_map(|key| Some((key, definition.columns.get(key)?)))
                    .collect();
                let output: Vec<_> = columns
                    .iter()
                    .map(|(_, column)| {
                        let mut name = Sql::default();
                        name.name(&column.name);
                        (&column.kind, name)
                    })
                    .collect();
                let output = returned(&output);
                let count = inserts.len();
                statements.extend(inserts.into_iter().map(|mut sql| {
                    sql.push(" returning ").append(output.clone());
                    sql
                }));
                waiting.push((targets, columns, locales, count));
            }
            if statements.is_empty() {
                break;
            }
            let mut results = batch.fetch(statements).await?.into_iter();
            for (targets, columns, locales, count) in waiting {
                let mut ids: HashMap<String, Value> = HashMap::new();
                for row in results.by_ref().take(count).flatten() {
                    if let Value::Array(row) = row {
                        let row = row.into_iter().zip(&columns);
                        let row = row.map(|(value, (_, column))| convert(&column.kind, value));
                        let mut row: Vec<_> = row.collect();
                        let id = row.remove(0);
                        ids.insert(Value::Array(row).to_string(), id);
                    }
                }
                let mut locale_values = Vec::new();
                let mut choices: IndexMap<&str, Vec<Row<'_>>> = IndexMap::new();
                for (_, target) in targets {
                    let keys = columns[1..].iter();
                    let key = keys.map(|(key, _)| match target.row.get(key) {
                        Some(Cell::Value(value)) => value.clone(),
                        _ => Value::Null,
                    });
                    let id = ids
                        .get(&key.collect::<Value>().to_string())
                        .ok_or_else(|| {
                            Error::internal("Could not match an inserted row to its storage ID.")
                        })?;
                    if locales.is_some() {
                        locale_values.extend(locale_rows(target.locales, id));
                    }
                    for (table, values) in target.choices {
                        let rows = choices.entry(table).or_default();
                        rows.extend(values.into_iter().map(|choice| choice_row(choice, id)));
                    }
                    for (table, nested) in target.arrays {
                        let group = groups.entry(table).or_default();
                        group.extend(nested.into_iter().map(|target| (id.clone(), target)));
                    }
                }
                if let Some(locales) = locales {
                    self.insert_all(batch, &locales, &locale_values)?;
                }
                for (table, rows) in choices {
                    self.insert_all(batch, table, &rows)?;
                }
            }
        }
        Ok(())
    }

    fn insert_all(&self, batch: &mut Batch<'_>, table: &str, rows: &[Row<'_>]) -> Result<()> {
        if !rows.is_empty() {
            let rows: Vec<_> = rows.iter().collect();
            let inserts = self.insert(self.table(table)?, &rows, "")?;
            inserts.into_iter().for_each(|sql| batch.add(sql));
        }
        Ok(())
    }

    fn insert(&self, table: &Table, rows: &[&Row<'_>], alias: &str) -> Result<Vec<Sql>> {
        let is_v7 = self.schema.options.id == IdColumn::UuidV7;
        let is_sqlite = self.is_sqlite();
        let max_binds = if is_sqlite {
            sqlite::MAX_BINDS
        } else {
            MAX_BINDS
        };
        let columns: Vec<_> = table
            .columns
            .iter()
            .filter(|(key, column)| {
                let is_generated =
                    (is_v7 || is_sqlite) && column.primary_key && column.kind == ColumnKind::Uuid;
                is_generated || rows.iter().any(|row| row.contains_key(key.as_str()))
            })
            .collect();
        let mut head = Sql::from("insert into ");
        head.table(&table.name).push(alias);
        if columns.is_empty() {
            head.push(" default values");
            return Ok(vec![head]);
        }
        let names = columns.iter().map(|(_, column)| {
            let mut name = Sql::default();
            name.name(&column.name);
            name
        });
        head.push(" (")
            .append(Sql::joined(", ", names))
            .push(") values ");
        rows.chunks((max_binds / columns.len()).max(1))
            .map(|rows| {
                let mut sql = head.clone();
                for (index, row) in rows.iter().enumerate() {
                    sql.push(if index == 0 { "(" } else { ", (" });
                    for (index, (key, column)) in columns.iter().enumerate() {
                        if index > 0 {
                            sql.push(", ");
                        }
                        match row.get(key.as_str()) {
                            Some(Cell::Value(value)) => bind_column(&mut sql, column, value),
                            _ if is_sqlite => {
                                sql.append(sqlite::default_value(column, is_v7)?);
                            }
                            Some(Cell::Add(_)) => {
                                sql.push("default");
                            }
                            None if is_v7 && column.primary_key => {
                                sql.push(UUID_V7);
                            }
                            None => {
                                sql.push("default");
                            }
                        }
                    }
                    sql.push(")");
                }
                Ok(sql)
            })
            .collect()
    }

    pub(crate) fn update(table: &Table, row: Option<&Row<'_>>) -> Sql {
        let Some(row) = row.filter(|row| !row.is_empty()) else {
            let mut sql = Sql::from(" from ");
            sql.table(&table.name).push(" as doc");
            return sql;
        };
        let mut sql = Sql::from("update ");
        sql.table(&table.name).push(" as doc set ");
        let values = row.iter().filter_map(|(key, cell)| {
            let column = table.columns.get(*key)?;
            let mut value = Sql::default();
            value.name(&column.name).push(" = ");
            match cell {
                Cell::Value(new) => bind_column(&mut value, column, new),
                Cell::Add(amount) => {
                    value.column("doc", &column.name).push(" + ");
                    value.bind(value_text(&json!(amount))).cast(&column.kind);
                }
            }
            Some(value)
        });
        sql.append(Sql::joined(", ", values));
        sql
    }
}

const UUID_V7: &str = "(select encode(overlay(overlay(uuid_send(gen_random_uuid()) \
    placing substring(int8send(time / 1000) from 3) from 1 for 6) \
    placing int2send((28672 + time % 1000 * 4096 / 1000)::int2) from 7 for 2), 'hex')::uuid \
    from (select (extract(epoch from clock_timestamp()) * 1000000)::bigint as time) as now)";

fn spot_row(spot: Spot, order: Option<usize>, parent: &Value) -> Row<'static> {
    let mut row = Row::new();
    row.insert("parent", Cell::Value(parent.clone()));
    row.insert("path", Cell::Value(spot.path.into()));
    if let Some(order) = order {
        row.insert("order", Cell::Value(order.into()));
    }
    if let Some(locale) = spot.locale {
        row.insert("locale", Cell::Value(locale.into()));
    }
    row
}

fn choice_row(choice: crate::write::Choice, parent: &Value) -> Row<'static> {
    let mut row = Row::new();
    row.insert("order", Cell::Value(choice.order.into()));
    row.insert("parent", Cell::Value(parent.clone()));
    row.insert("value", Cell::Value(choice.value));
    if let Some(locale) = choice.locale {
        row.insert("locale", Cell::Value(locale.into()));
    }
    row
}

fn locale_rows<'a>(locales: IndexMap<String, Row<'a>>, parent: &Value) -> Vec<Row<'a>> {
    let rows = locales.into_iter().map(|(locale, mut row)| {
        row.insert("_locale", Cell::Value(locale.into()));
        row.insert("_parentID", Cell::Value(parent.clone()));
        row
    });
    rows.collect()
}
