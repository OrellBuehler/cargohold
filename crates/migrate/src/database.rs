use std::collections::HashMap;

use cargohold_contracts::{
    Database, Document, Result, Value,
    db::{DbContext, Execute},
};
use serde::{Deserialize, de::DeserializeOwned};

use crate::snapshot::{
    Check, Column, Enum, ForeignKey, Generated, Index, IndexColumn, Policy, PrimaryKey, Sequence,
    Snapshot, Table, Unique, View, key,
};

const RELATIONS: &str = "
    select c.oid::int8 as id, c.relname as name, c.relkind as kind, c.relrowsecurity as has_rls,
        case when c.relkind <> 'r' then pg_get_viewdef(c.oid, true) end as definition
    from pg_class c
    where c.relnamespace = (select oid from pg_namespace where nspname = $1) and c.relkind in ('r', 'v', 'm')
        and not exists (select from pg_depend d where d.objid = c.oid and d.deptype = 'e')
    order by c.oid";

const COLUMNS: &str = "
    select a.attrelid::int8 as relation, a.attname as name, a.attnotnull as not_null,
        case when item.typtype = 'e' then item.typname || '[]'
            when t.typnamespace <> 'pg_catalog'::regnamespace and t.typtype <> 'd'
                and t.typcategory <> 'A'
                and t.typname not in ('vector', 'geometry', 'halfvec', 'sparsevec', 'bit')
            then t.typname else format_type(a.atttypid, a.atttypmod) end as kind,
        'e' in (t.typtype, coalesce(item.typtype, 'b')) and t.typnamespace = c.relnamespace as is_enum,
        case when t.typcategory = 'A' then a.attndims else 0 end as dimensions,
        a.attidentity as identity, a.attgenerated as generated,
        pg_get_expr(d.adbin, d.adrelid) as expression,
        a.atttypid in ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
            and pg_get_expr(d.adbin, d.adrelid)
                = 'nextval(''' || s.name::regclass || '''::regclass)' as is_serial,
        s.name as sequence
    from pg_attribute a
        join pg_class c on c.oid = a.attrelid
        join pg_type t on t.oid = a.atttypid
        left join pg_type item on t.typcategory = 'A' and item.oid = t.typelem
        left join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
        cross join lateral (select pg_get_serial_sequence(
            c.oid::regclass::text, a.attname) as name) s
    where c.relnamespace = (select oid from pg_namespace where nspname = $1) and c.relkind = 'r'
        and a.attnum > 0 and not a.attisdropped
    order by a.attrelid, a.attnum";

const CONSTRAINTS: &str = "
    select con.conrelid::int8 as relation, con.conname as name, con.contype as kind,
        array(select a.attname from unnest(con.conkey) with ordinality k(number, position)
            join pg_attribute a on a.attrelid = con.conrelid and a.attnum = k.number
            order by k.position) as columns,
        f.relname as to_table,
        (select nspname from pg_namespace where oid = f.relnamespace) as to_schema,
        array(select a.attname from unnest(con.confkey) with ordinality k(number, position)
            join pg_attribute a on a.attrelid = con.confrelid and a.attnum = k.number
            order by k.position) as to_columns,
        con.confupdtype as on_update, con.confdeltype as on_delete,
        case when con.contype = 'c' then pg_get_constraintdef(con.oid) end as definition
    from pg_constraint con left join pg_class f on f.oid = con.confrelid
    where con.connamespace = (select oid from pg_namespace where nspname = $1) and con.contype in ('p', 'u', 'f', 'c')
    order by con.oid";

const INDEXES: &str = "
    select i.indrelid::int8 as relation, c.relname as name, i.indisunique as is_unique,
        m.amname as method, c.reloptions as options,
        pg_get_expr(i.indpred, i.indrelid) as filter,
        (select json_agg(json_build_object(
            'expression', coalesce(a.attname, pg_get_indexdef(i.indexrelid, k, false)),
            'isExpression', a.attname is null,
            'asc', coalesce(i.indoption[k - 1] & 1, 0) = 0,
            'nulls', case coalesce(i.indoption[k - 1] & 2, 0) when 0 then 'last' else 'first' end
        ) order by k)
        from generate_series(1, i.indnatts) k
            left join pg_attribute a on a.attrelid = i.indrelid and a.attnum = i.indkey[k - 1]
        ) as columns
    from pg_index i
        join pg_class c on c.oid = i.indexrelid
        join pg_am m on m.oid = c.relam
    where c.relnamespace = (select oid from pg_namespace where nspname = $1)
        and not exists (select from pg_constraint con
            where con.conindid = i.indexrelid and con.contype in ('p', 'u', 'x'))
    order by i.indexrelid";

const ENUMS: &str = "
    select t.typname as name, array_agg(e.enumlabel order by e.enumsortorder) as values
    from pg_type t join pg_enum e on e.enumtypid = t.oid
    where t.typnamespace = (select oid from pg_namespace where nspname = $1)
        and not exists (select from pg_depend d where d.objid = t.oid and d.deptype = 'e')
    group by t.oid, t.typname order by t.typname";

const SEQUENCES: &str = "
    select c.relname as name from pg_class c
    where c.relnamespace = (select oid from pg_namespace where nspname = $1) and c.relkind = 'S'
        and not exists (select from pg_depend d
            where d.objid = c.oid and d.deptype in ('a', 'e', 'i'))
    order by c.oid";

const POLICIES: &str = "
    select tablename as relation, policyname as name, permissive as kind, cmd as command,
        roles::text[] as roles, qual as using, with_check
    from pg_policies where schemaname = $1";

#[derive(Deserialize)]
struct Relation {
    id: i64,
    name: String,
    kind: String,
    has_rls: bool,
    definition: Option<String>,
}

#[derive(Deserialize)]
struct ColumnRow {
    relation: i64,
    name: String,
    not_null: bool,
    kind: String,
    is_enum: bool,
    dimensions: usize,
    identity: String,
    generated: String,
    expression: Option<String>,
    is_serial: Option<bool>,
    sequence: Option<String>,
}

#[derive(Deserialize)]
struct Constraint {
    relation: i64,
    name: String,
    kind: String,
    columns: Vec<String>,
    to_table: Option<String>,
    to_schema: Option<String>,
    to_columns: Vec<String>,
    on_update: String,
    on_delete: String,
    definition: Option<String>,
}

#[derive(Deserialize)]
struct IndexRow {
    relation: i64,
    name: String,
    is_unique: bool,
    method: String,
    options: Option<Vec<String>>,
    filter: Option<String>,
    columns: Vec<IndexColumn>,
}

#[derive(Deserialize)]
struct EnumRow {
    name: String,
    values: Vec<String>,
}

#[derive(Deserialize)]
struct SequenceRow {
    name: String,
}

#[derive(Deserialize)]
struct PolicyRow {
    relation: String,
    name: String,
    kind: String,
    command: String,
    roles: Vec<String>,
    using: Option<String>,
    with_check: Option<String>,
}

pub(crate) async fn rows<T: DeserializeOwned>(
    db: &dyn Database,
    ctx: &DbContext,
    query: &str,
    params: Vec<Value>,
) -> Result<Vec<T>> {
    let rows = db.execute(ctx, Execute::new(query).params(params)).await?;
    let rows = rows
        .into_iter()
        .map(|row| Ok(serde_json::from_value(Value::Object(row))?));
    rows.collect()
}

pub async fn read(db: &dyn Database, ctx: &DbContext, schema: &str) -> Result<Snapshot> {
    let params = || vec![schema.into()];
    let mut snapshot = Snapshot::default();
    let own_schema = if schema == "public" { "" } else { schema };
    let is_there = "select 1 from pg_namespace where nspname = $1";
    let there = db.execute(ctx, Execute::new(is_there).params(params()));
    if !own_schema.is_empty() && !there.await?.is_empty() {
        snapshot.schemas.insert(schema.into(), schema.into());
    }

    for values in rows::<EnumRow>(db, ctx, ENUMS, params()).await? {
        let values = Enum {
            name: values.name,
            schema: schema.into(),
            values: values.values,
        };
        snapshot.enums.insert(key(schema, &values.name), values);
    }
    for sequence in rows::<SequenceRow>(db, ctx, SEQUENCES, params()).await? {
        let sequence = Sequence {
            name: sequence.name,
            schema: schema.into(),
            ..Sequence::default()
        };
        snapshot
            .sequences
            .insert(key(schema, &sequence.name), sequence);
    }

    let mut tables: HashMap<i64, Table> = HashMap::new();
    let mut order = Vec::new();
    for relation in rows::<Relation>(db, ctx, RELATIONS, params()).await? {
        if relation.kind == "r" {
            order.push(relation.id);
            let table = Table {
                name: relation.name,
                schema: own_schema.into(),
                is_rls_enabled: relation.has_rls,
                ..Table::default()
            };
            tables.insert(relation.id, table);
            continue;
        }
        let definition = relation.definition.unwrap_or_default();
        let view = View {
            name: relation.name,
            schema: schema.into(),
            definition: Some(definition.trim_end_matches(';').trim().into()),
            materialized: relation.kind == "m",
            ..View::default()
        };
        snapshot.views.insert(key(schema, &view.name), view);
    }
    for row in rows::<ColumnRow>(db, ctx, COLUMNS, params()).await? {
        if let Some(table) = tables.get_mut(&row.relation) {
            let column = column(row, schema);
            table.columns.insert(column.name.clone(), column);
        }
    }
    for constraint in rows::<Constraint>(db, ctx, CONSTRAINTS, params()).await? {
        if let Some(table) = tables.get_mut(&constraint.relation) {
            add_constraint(table, constraint);
        }
    }
    for row in rows::<IndexRow>(db, ctx, INDEXES, params()).await? {
        let Some(table) = tables.get_mut(&row.relation) else {
            continue;
        };
        let options = row.options.iter().flatten().filter_map(|option| {
            let (name, value) = option.split_once('=')?;
            let value = serde_json::from_str(value).unwrap_or_else(|_| value.into());
            Some((name.into(), value))
        });
        let index = Index {
            name: row.name.clone(),
            columns: row.columns,
            is_unique: row.is_unique,
            filter: row.filter,
            concurrently: false,
            method: row.method,
            with: options.collect::<Document>(),
        };
        table.indexes.insert(row.name, index);
    }
    let tables = order.iter().filter_map(|id| tables.remove(id));
    snapshot.tables = tables
        .map(|table| (key(schema, &table.name), table))
        .collect();
    for policy in rows::<PolicyRow>(db, ctx, POLICIES, params()).await? {
        if let Some(table) = snapshot.tables.get_mut(&key(schema, &policy.relation)) {
            let policy = Policy {
                name: policy.name,
                kind: Some(policy.kind),
                command: Some(policy.command),
                to: Some(policy.roles),
                using: policy.using,
                with_check: policy.with_check,
            };
            table.policies.insert(policy.name.clone(), policy);
        }
    }
    Ok(snapshot)
}

fn column(row: ColumnRow, schema: &str) -> Column {
    let is_serial = row.is_serial == Some(true);
    let mut kind = match (is_serial, row.kind.as_str()) {
        (true, "integer") => "serial".into(),
        (true, "bigint") => "bigserial".into(),
        (true, _) => "smallserial".into(),
        _ => row.kind,
    };
    if kind.starts_with("numeric(") {
        kind = kind.replacen(',', ", ", 1);
    }
    kind += &"[]".repeat(row.dimensions.saturating_sub(1));
    let kind = kind
        .replacen("character varying", "varchar", 1)
        .replacen(" without time zone", "", 1)
        .replacen("character", "char", 1);
    let is_generated = !row.generated.is_empty();
    let expression = row.expression.filter(|_| !is_serial);
    let (generated, default) = match (expression, is_generated) {
        (Some(expression), true) => {
            let generated = Generated {
                expression,
                kind: "stored".into(),
            };
            (Some(generated), None)
        }
        (expression, _) => (None, expression.map(Value::String)),
    };
    let identity = (!row.identity.is_empty()).then(|| Sequence {
        kind: Some(match row.identity.as_str() {
            "a" => "always".into(),
            _ => "byDefault".into(),
        }),
        name: row.sequence.unwrap_or_default(),
        schema: schema.into(),
        ..Sequence::default()
    });
    Column {
        name: row.name,
        kind: kind.trim_matches('"').into(),
        type_schema: row.is_enum.then(|| schema.into()),
        primary_key: false,
        not_null: row.not_null,
        generated,
        identity,
        default,
    }
}

fn action(letter: &str) -> Option<String> {
    let action = match letter {
        "r" => "restrict",
        "n" => "set null",
        "c" => "cascade",
        "d" => "set default",
        _ => "no action",
    };
    Some(action.into())
}

fn add_constraint(table: &mut Table, constraint: Constraint) {
    let Constraint { name, columns, .. } = constraint;
    match constraint.kind.as_str() {
        "p" => match columns.as_slice() {
            [column] => {
                if let Some(column) = table.columns.get_mut(column) {
                    column.primary_key = true;
                }
            }
            _ => {
                let primary = PrimaryKey {
                    name: name.clone(),
                    columns,
                };
                table.composite_primary_keys.insert(name, primary);
            }
        },
        "u" => {
            let unique = Unique {
                name: name.clone(),
                nulls_not_distinct: false,
                columns,
            };
            table.unique_constraints.insert(name, unique);
        }
        "c" => {
            let definition = constraint.definition.unwrap_or_default();
            let value = definition.trim().trim_start_matches("CHECK").trim();
            let value = value
                .strip_prefix("((")
                .and_then(|value| value.strip_suffix("))"))
                .unwrap_or(value);
            let check = Check {
                name: name.clone(),
                value: value.into(),
            };
            table.check_constraints.insert(name, check);
        }
        _ => {
            let foreign_key = ForeignKey {
                name: name.clone(),
                table_from: table.name.clone(),
                table_to: constraint.to_table.unwrap_or_default(),
                schema_to: constraint.to_schema,
                columns_from: columns,
                columns_to: constraint.to_columns,
                on_delete: action(&constraint.on_delete),
                on_update: action(&constraint.on_update),
            };
            table.foreign_keys.insert(name, foreign_key);
        }
    }
}
