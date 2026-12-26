use cargohold_contracts::{
    Database, Document, DocumentExt, Result, Value,
    db::{DbContext, Execute},
};
use indexmap::IndexMap;

use super::{
    snapshot::{Column, Index, Snapshot, Table, View},
    text::{inside, is, items, joined, tokens, unquoted},
};
use crate::snapshot::{Check, ForeignKey, Generated, PrimaryKey};

const IGNORED: [&str; 5] = [
    "sqlite_",
    "__turso_internal_",
    "_cf_",
    "_litestream_",
    "libsql_",
];

pub async fn read(db: &dyn Database, ctx: &DbContext) -> Result<Snapshot> {
    let rows = async |sql: &str| db.execute(ctx, Execute::new(sql)).await;
    let mut snapshot = Snapshot::default();
    let entries = rows(
        "select type, name, tbl_name, sql from sqlite_master \
         where type in ('table', 'view', 'index') order by type <> 'table', rowid",
    )
    .await?;
    let columns = rows(
        "select m.name as \"table\", p.name, p.type, p.\"notnull\" as required, \
         p.dflt_value as value, p.pk from sqlite_master m, pragma_table_xinfo(m.name) p \
         where m.type = 'table' and p.hidden <> 1 order by m.rowid, p.cid",
    )
    .await?;
    let keys = rows(
        "select m.name as \"table\", f.id, f.\"table\" as target, f.\"from\" as source, \
         f.\"to\" as key, f.on_update, f.on_delete from sqlite_master m, \
         pragma_foreign_key_list(m.name) f where m.type = 'table' order by m.rowid, f.id desc, f.seq",
    )
    .await?;

    for entry in &entries {
        let (name, sql) = (text(entry, "name"), text(entry, "sql"));
        if is_ignored(&text(entry, "tbl_name")) {
            continue;
        }
        match text(entry, "type").as_str() {
            "table" => {
                let columns = columns.iter().filter(|row| text(row, "table") == name);
                let mut table = table(&name, &sql, columns);
                let keys = keys.iter().filter(|row| text(row, "table") == name);
                table.foreign_keys = foreign_keys(&name, keys);
                snapshot.tables.insert(name, table);
            }
            "view" => {
                let view = View {
                    columns: IndexMap::new(),
                    name: name.clone(),
                    is_existing: false,
                    definition: Some(sql),
                };
                snapshot.views.insert(name, view);
            }
            _ => {
                let table = snapshot.tables.get_mut(&text(entry, "tbl_name"));
                if let (Some(table), false) = (table, sql.is_empty()) {
                    table.indexes.insert(name.clone(), index(&name, &sql));
                }
            }
        }
    }
    Ok(snapshot)
}

fn text(row: &Document, name: &str) -> String {
    row.text(name).unwrap_or_default().into()
}

fn number(row: &Document, name: &str) -> i64 {
    row.get(name).and_then(Value::as_i64).unwrap_or_default()
}

fn is_ignored(table: &str) -> bool {
    let name = table.to_ascii_lowercase();
    name == "__drizzle_migrations" || IGNORED.iter().any(|prefix| name.starts_with(prefix))
}

fn known_type(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    let starts_with = |types: &[&str]| types.iter().any(|kind| name.starts_with(kind));
    if starts_with(&[
        "int",
        "tinyint",
        "smallint",
        "mediumint",
        "bigint",
        "unsigned big int",
    ]) {
        return "integer".into();
    }
    if starts_with(&[
        "char", "varchar", "varying", "national", "nchar", "native", "nvarchar", "text", "clob",
    ]) {
        let digits = name.chars().skip_while(|letter| !letter.is_ascii_digit());
        let digits: String = digits.take_while(char::is_ascii_digit).collect();
        return match digits.as_str() {
            "" => "text".into(),
            digits => format!("text({digits})"),
        };
    }
    if starts_with(&["blob"]) {
        return "blob".into();
    }
    if starts_with(&["real", "double", "float"]) {
        return "real".into();
    }
    "numeric".into()
}

fn table<'a>(name: &str, sql: &str, columns: impl Iterator<Item = &'a Document>) -> Table {
    let tokens = tokens(sql);
    let group = tokens.iter().find(|token| token.starts_with('('));
    let items = group.map(|group| items(group)).unwrap_or_default();
    let mut primary = Vec::new();
    let mut table = Table {
        name: name.into(),
        ..Table::default()
    };
    for row in columns {
        let column = text(row, "name");
        let has_name = |item: &&Vec<&str>| {
            let first = item.first();
            first.is_some_and(|first| unquoted(first).eq_ignore_ascii_case(&column))
        };
        let item = items.iter().find(has_name);
        let item = item.map(Vec::as_slice).unwrap_or_default();
        if number(row, "pk") > 0 {
            primary.push((number(row, "pk"), column.clone()));
        }
        let converted = Column {
            name: column.clone(),
            kind: known_type(&text(row, "type")),
            primary_key: false,
            not_null: number(row, "required") == 1,
            autoincrement: item.iter().any(|token| is(token, "autoincrement")),
            generated: generated(item),
            default: row.get("value").filter(|value| !value.is_null()).cloned(),
        };
        table.columns.insert(column, converted);
    }
    primary.sort();
    let primary: Vec<_> = primary.into_iter().map(|(_, column)| column).collect();
    match primary.as_slice() {
        [] => {}
        [column] => {
            let column = &mut table.columns[column];
            column.primary_key = true;
            column.not_null = true;
        }
        _ => {
            let name = format!("{name}_{}_pk", primary.join("_"));
            let key = PrimaryKey {
                name: name.clone(),
                columns: primary,
            };
            table.composite_primary_keys.insert(name, key);
        }
    }
    let checks = items.iter().filter_map(|item| match item.as_slice() {
        [constraint, name, check, value] if is(constraint, "constraint") && is(check, "check") => {
            Some((unquoted(name), *value))
        }
        [check, value] if is(check, "check") => Some((String::new(), *value)),
        _ => None,
    });
    for (number, (check, value)) in checks.enumerate() {
        let check = match check.as_str() {
            "" => format!("{name}_check_{}", number + 1),
            _ => check,
        };
        let value = inside(value).to_string();
        table
            .check_constraints
            .insert(check.clone(), Check { name: check, value });
    }
    table
}

fn generated(item: &[&str]) -> Option<Generated> {
    let start = item.iter().position(|token| is(token, "as"))?;
    let expression = item.get(start + 1).filter(|token| token.starts_with('('))?;
    let is_stored = item[start..].iter().any(|token| is(token, "stored"));
    let kind = if is_stored { "stored" } else { "virtual" };
    Some(Generated {
        expression: (*expression).into(),
        kind: kind.into(),
    })
}

fn foreign_keys<'a>(
    table: &str,
    rows: impl Iterator<Item = &'a Document>,
) -> IndexMap<String, ForeignKey> {
    let mut keys: IndexMap<i64, ForeignKey> = IndexMap::new();
    for row in rows {
        let key = keys.entry(number(row, "id"));
        let key = key.or_insert_with(|| ForeignKey {
            name: String::new(),
            table_from: table.into(),
            table_to: text(row, "target"),
            schema_to: None,
            columns_from: Vec::new(),
            columns_to: Vec::new(),
            on_delete: Some(text(row, "on_delete").to_lowercase()),
            on_update: Some(text(row, "on_update").to_lowercase()),
        });
        key.columns_from.push(text(row, "source"));
        key.columns_to.push(match text(row, "key") {
            key if key.is_empty() => "id".into(),
            key => key,
        });
    }
    let named = keys.into_values().map(|mut key| {
        key.name = format!(
            "{table}_{}_{}_{}_fk",
            key.columns_from.join("_"),
            key.table_to,
            key.columns_to.join("_")
        );
        (key.name.clone(), key)
    });
    named.collect()
}

fn index(name: &str, sql: &str) -> Index {
    let tokens = tokens(sql);
    let start = tokens.iter().position(|token| token.starts_with('('));
    let start = start.unwrap_or(tokens.len());
    let columns = tokens.get(start).map(|group| items(group));
    let columns = columns.unwrap_or_default().into_iter().map(|column| {
        let column = match column.as_slice() {
            [rest @ .., order] if is(order, "asc") => rest,
            column => column,
        };
        match column {
            [name] => unquoted(name),
            column => joined(column),
        }
    });
    let filter = tokens.get(start + 1).filter(|token| is(token, "where"));
    Index {
        name: name.into(),
        columns: columns.collect(),
        is_unique: tokens.get(1).is_some_and(|token| is(token, "unique")),
        filter: filter.map(|_| joined(&tokens[start + 2..])),
    }
}
