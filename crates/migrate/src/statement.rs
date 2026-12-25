use std::fmt;

use cargohold_contracts::{Document, Value};
use cargohold_sql::value_text;

use crate::snapshot::{
    Check, Column, Enum, ForeignKey, Generated, Index, Policy, PrimaryKey, Sequence, Table, Unique,
    View,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Name {
    pub schema: String,
    pub name: String,
}

impl Name {
    pub fn new(schema: &str, name: &str) -> Self {
        Self {
            schema: schema.into(),
            name: name.into(),
        }
    }

    pub fn of(table: &Table) -> Self {
        Self::new(&table.schema, &table.name)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.schema.is_empty() {
            f.write_str(&quote(&self.name))
        } else {
            write!(f, "{}.{}", quote(&self.schema), quote(&self.name))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    CreateSchema(String),
    RenameSchema {
        from: String,
        to: String,
    },
    DropSchema(String),
    CreateEnum(Enum),
    MoveEnum {
        from: Name,
        schema: String,
    },
    RenameEnum {
        from: Name,
        name: String,
    },
    AddEnumValue {
        name: Name,
        value: String,
        before: Option<String>,
    },
    ReplaceEnum {
        values: Enum,
        columns: Vec<(Name, Column)>,
    },
    DropEnum(Name),
    CreateSequence(Sequence),
    AlterSequence(Sequence),
    DropSequence(Name),
    CreateTable(Table),
    DropTable(Table),
    MoveTable {
        from: Name,
        schema: String,
    },
    RenameTable {
        from: Name,
        name: String,
    },
    EnableRls(Name),
    DisableRls(Name),
    RenameColumn {
        table: Name,
        from: String,
        to: String,
    },
    AddColumn(Name, Column),
    DropColumn(Name, String),
    AlterColumn(Name, Column, Box<ColumnChange>),
    AddPrimaryKey(Name, PrimaryKey),
    DropPrimaryKey(Name, PrimaryKey),
    AddUnique(Name, Unique),
    DropUnique(Name, Unique),
    AddCheck(Name, Check),
    DropCheck(Name, Check),
    AddForeignKey(Name, ForeignKey),
    DropForeignKey(Name, ForeignKey),
    CreateIndex(Name, Index),
    DropIndex(Name, Index),
    CreateView(View),
    DropView(View),
    CreatePolicy(Name, Policy),
    DropPolicy(Name, Policy),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ColumnChange {
    SetType {
        from: String,
        was_enum: bool,
        is_enum: bool,
    },
    SetPrimaryKey,
    DropPrimaryKey,
    SetDefault,
    DropDefault,
    SetNotNull,
    DropNotNull,
    SetIdentity(Sequence),
    ChangeIdentity(Sequence, Sequence),
    DropIdentity,
    SetGenerated,
    DropGenerated,
}

pub fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn quoted(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| quote(name)).collect();
    names.join(",")
}

fn text(value: &Value) -> String {
    value_text(value).unwrap_or_else(|| "null".into())
}

pub fn has_default(column: &Column) -> bool {
    match &column.default {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(_) => true,
    }
}

const NATIVE_TYPES: [&str; 25] = [
    "uuid",
    "smallint",
    "integer",
    "bigint",
    "boolean",
    "text",
    "varchar",
    "serial",
    "bigserial",
    "decimal",
    "numeric",
    "real",
    "json",
    "jsonb",
    "time",
    "timestamp",
    "date",
    "interval",
    "double precision",
    "char",
    "vector",
    "geometry",
    "halfvec",
    "sparsevec",
    "bit",
];

pub fn without_array(kind: &str) -> &str {
    let bytes = kind.as_bytes();
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'[' | b']' | b'0'..=b'9') {
        end -= 1;
    }
    match kind[end..].find('[') {
        Some(start) => &kind[..end + start],
        None => kind,
    }
}

fn type_name(column: &Column, names_public: bool) -> String {
    let kind = &column.kind;
    let schema = match column.type_schema.as_deref() {
        None if NATIVE_TYPES.iter().any(|native| kind.starts_with(native)) => return kind.clone(),
        None => String::new(),
        Some("public") if !names_public => String::new(),
        Some(schema) => format!("{}.", quote(schema)),
    };
    let name = without_array(kind);
    format!("{schema}{}{}", quote(name), &kind[name.len()..])
}

pub fn column_type(column: &Column) -> String {
    type_name(column, false)
}

fn enum_type(column: &Column) -> String {
    type_name(column, true)
}

fn sequence_options(sequence: &Sequence) -> String {
    let mut sql = String::new();
    for (name, value) in [
        ("INCREMENT BY", &sequence.increment),
        ("MINVALUE", &sequence.min_value),
        ("MAXVALUE", &sequence.max_value),
        ("START WITH", &sequence.start_with),
        ("CACHE", &sequence.cache),
    ] {
        if let Some(value) = value {
            sql += &format!(" {name} {value}");
        }
    }
    if sequence.cycle == Some(true) {
        sql += " CYCLE";
    }
    sql
}

fn identity_kind(identity: &Sequence) -> &str {
    match identity.kind.as_deref() {
        Some("always") => "ALWAYS",
        _ => "BY DEFAULT",
    }
}

fn identity_clause(table: &Name, identity: &Sequence) -> String {
    format!(
        " GENERATED {} AS IDENTITY (sequence name {}{})",
        identity_kind(identity),
        Name::new(&table.schema, &identity.name),
        sequence_options(identity),
    )
}

fn default_clause(column: &Column) -> String {
    let default = column.default.as_ref();
    default.map_or_else(String::new, |value| format!(" DEFAULT {}", text(value)))
}

fn generated_clause(generated: Option<&Generated>) -> String {
    generated.map_or_else(String::new, |generated| {
        format!(" GENERATED ALWAYS AS ({}) STORED", generated.expression)
    })
}

fn unique_clause(unique: &Unique) -> String {
    let nulls = match unique.nulls_not_distinct {
        true => " NULLS NOT DISTINCT",
        false => "",
    };
    format!(
        "CONSTRAINT {} UNIQUE{nulls}({})",
        quote(&unique.name),
        quoted(&unique.columns)
    )
}

fn primary_key_clause(key: &PrimaryKey) -> String {
    format!(
        "CONSTRAINT {} PRIMARY KEY({})",
        quote(&key.name),
        quoted(&key.columns)
    )
}

fn check_clause(check: &Check) -> String {
    format!("CONSTRAINT {} CHECK ({})", quote(&check.name), check.value)
}

fn create_table(table: &Table) -> Vec<String> {
    let name = Name::of(table);
    let columns = table.columns.values().map(|column| {
        let mut sql = format!("{} {}", quote(&column.name), column_type(column));
        if column.primary_key {
            sql += " PRIMARY KEY";
        }
        sql += &default_clause(column);
        sql += &generated_clause(column.generated.as_ref());
        if column.not_null && column.identity.is_none() {
            sql += " NOT NULL";
        }
        if let Some(identity) = &column.identity {
            sql += &identity_clause(&name, identity);
        }
        sql
    });
    let primary_key = table.composite_primary_keys.values().next();
    let lines: Vec<_> = columns
        .chain(primary_key.map(primary_key_clause))
        .chain(table.unique_constraints.values().map(unique_clause))
        .chain(table.check_constraints.values().map(check_clause))
        .collect();
    let mut sql = vec![format!(
        "CREATE TABLE {name} (\n\t{}\n);\n",
        lines.join(",\n\t")
    )];
    if table.is_rls_enabled || !table.policies.is_empty() {
        sql.extend(Statement::EnableRls(name).sql());
    }
    sql
}

fn create_enum(values: &Enum) -> String {
    let options: Vec<_> = values.values.iter().map(|value| literal(value)).collect();
    let name = Name::new(&values.schema, &values.name);
    format!("CREATE TYPE {name} AS ENUM({});", options.join(", "))
}

fn replace_enum(values: &Enum, columns: &[(Name, Column)]) -> Vec<String> {
    let mut sql = Vec::new();
    let alter = |table: &Name, column: &Column| {
        format!("ALTER TABLE {table} ALTER COLUMN {}", quote(&column.name))
    };
    let default = |column: &Column| column.default.as_ref().map(text).unwrap_or_default();
    for (table, column) in columns {
        let alter = alter(table, column);
        sql.push(format!("{alter} SET DATA TYPE text;"));
        if has_default(column) {
            sql.push(format!("{alter} SET DEFAULT {}::text;", default(column)));
        }
    }
    let name = Name::new(&values.schema, &values.name);
    sql.extend(Statement::DropEnum(name).sql());
    sql.push(create_enum(values));
    for (table, column) in columns {
        let alter = alter(table, column);
        let kind = enum_type(column);
        if has_default(column) {
            sql.push(format!("{alter} SET DEFAULT {}::{kind};", default(column)));
        }
        sql.push(format!(
            "{alter} SET DATA TYPE {kind} USING {}::{kind};",
            quote(&column.name)
        ));
    }
    sql
}

fn add_column(table: &Name, column: &Column) -> String {
    format!(
        "ALTER TABLE {table} ADD COLUMN {} {}{}{}{}{}{};",
        quote(&column.name),
        column_type(column),
        if column.primary_key {
            " PRIMARY KEY"
        } else {
            ""
        },
        default_clause(column),
        generated_clause(column.generated.as_ref()),
        if column.not_null { " NOT NULL" } else { "" },
        column
            .identity
            .as_ref()
            .map(|identity| identity_clause(table, identity))
            .unwrap_or_default(),
    )
}

fn set_type(
    alter: &str,
    column: &Column,
    from: &str,
    was_enum: bool,
    is_enum: bool,
) -> Vec<String> {
    let kind = enum_type(column);
    let name = quote(&column.name);
    let default = has_default(column)
        .then(|| column.default.as_ref().map(text))
        .flatten();
    let mut sql = Vec::new();
    match (was_enum, is_enum) {
        (_, false) => {
            sql.push(format!("{alter} SET DATA TYPE {kind};"));
            sql.extend(default.map(|default| format!("{alter} SET DEFAULT {default};")));
        }
        (false, true) => {
            sql.extend(default.map(|default| format!("{alter} SET DEFAULT {default}::{kind};")));
            sql.push(format!(
                "{alter} SET DATA TYPE {kind} USING {name}::{kind};"
            ));
        }
        (true, true) => {
            let set = format!("{alter} SET DATA TYPE {kind} USING {name}::text::{kind};");
            match default {
                Some(default) if from != column.kind => sql.extend([
                    format!("{alter} DROP DEFAULT;"),
                    set,
                    format!("{alter} SET DEFAULT {default};"),
                ]),
                _ => sql.push(set),
            }
        }
    }
    sql
}

fn change_identity(alter: &str, from: &Sequence, to: &Sequence) -> Vec<String> {
    let mut sql = Vec::new();
    if from.kind != to.kind {
        sql.push(format!("{alter} SET GENERATED {};", identity_kind(to)));
    }
    for (name, from, to) in [
        ("MINVALUE", &from.min_value, &to.min_value),
        ("MAXVALUE", &from.max_value, &to.max_value),
        ("INCREMENT BY", &from.increment, &to.increment),
        ("START WITH", &from.start_with, &to.start_with),
        ("CACHE", &from.cache, &to.cache),
    ] {
        if from != to {
            let to = to.as_deref().unwrap_or("undefined");
            sql.push(format!("{alter} SET {name} {to};"));
        }
    }
    if from.cycle.unwrap_or_default() != to.cycle.unwrap_or_default() {
        let cycle = match to.cycle {
            Some(true) => "CYCLE",
            _ => "NO CYCLE",
        };
        sql.push(format!("{alter} SET {cycle};"));
    }
    sql
}

fn alter_column(table: &Name, column: &Column, change: &ColumnChange) -> Vec<String> {
    let name = quote(&column.name);
    let alter = format!("ALTER TABLE {table} ALTER COLUMN {name}");
    vec![match change {
        ColumnChange::SetType {
            from,
            was_enum,
            is_enum,
        } => return set_type(&alter, column, from, *was_enum, *is_enum),
        ColumnChange::ChangeIdentity(from, to) => return change_identity(&alter, from, to),
        ColumnChange::SetPrimaryKey => format!("ALTER TABLE {table} ADD PRIMARY KEY ({name});"),
        ColumnChange::DropPrimaryKey => {
            let schema = match table.schema.as_str() {
                "" => "public",
                schema => schema,
            };
            let relation = &table.name;
            format!(
                "/* 
    Unfortunately in current drizzle-kit version we can't automatically get name for primary key.
    We are working on making it available!

    Meanwhile you can:
        1. Check pk name in your database, by running
            SELECT constraint_name FROM information_schema.table_constraints
            WHERE table_schema = '{schema}'
                AND table_name = '{relation}'
                AND constraint_type = 'PRIMARY KEY';
        2. Uncomment code below and paste pk name manually
        
    Hope to release this update as soon as possible
*/

-- ALTER TABLE \"{relation}\" DROP CONSTRAINT \"<constraint_name>\";"
            )
        }
        ColumnChange::SetDefault => {
            let default = column.default.as_ref().map(text).unwrap_or_default();
            format!("{alter} SET DEFAULT {default};")
        }
        ColumnChange::DropDefault => format!("{alter} DROP DEFAULT;"),
        ColumnChange::SetNotNull => format!("{alter} SET NOT NULL;"),
        ColumnChange::DropNotNull => format!("{alter} DROP NOT NULL;"),
        ColumnChange::SetIdentity(identity) => {
            format!("{alter} ADD{};", identity_clause(table, identity))
        }
        ColumnChange::DropIdentity => format!("{alter} DROP IDENTITY;"),
        ColumnChange::SetGenerated => {
            return vec![
                format!("ALTER TABLE {table} drop column {name};"),
                add_column(
                    table,
                    &Column {
                        type_schema: None,
                        identity: None,
                        ..column.clone()
                    },
                ),
            ];
        }
        ColumnChange::DropGenerated => format!("{alter} DROP EXPRESSION;"),
    }]
}

fn add_foreign_key(table: &Name, key: &ForeignKey) -> String {
    let action = |event: &str, action: &Option<String>| match action.as_deref() {
        None | Some("") => String::new(),
        Some(action) => format!(" ON {event} {action}"),
    };
    let schema_to = key.schema_to.as_deref().filter(|name| !name.is_empty());
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {}({}){}{};",
        Name::new(&table.schema, &key.table_from),
        quote(&key.name),
        quoted(&key.columns_from),
        Name::new(schema_to.unwrap_or("public"), &key.table_to),
        quoted(&key.columns_to),
        action("DELETE", &key.on_delete),
        action("UPDATE", &key.on_update),
    )
}

fn create_index(table: &Name, index: &Index) -> String {
    let columns = index.columns.iter().map(|column| {
        let mut sql = match column.is_expression {
            true => column.expression.clone(),
            false => quote(&column.expression),
        };
        if let Some(class) = column.opclass.as_deref().filter(|name| !name.is_empty()) {
            return format!("{sql} {class}");
        }
        if !column.asc {
            sql += " DESC";
        }
        let nulls = column.nulls.as_deref().unwrap_or("last");
        if !(column.asc && nulls == "last") {
            sql += &format!(" NULLS {}", nulls.to_uppercase());
        }
        sql
    });
    let columns: Vec<_> = columns.collect();
    let with: Vec<_> = index
        .with
        .iter()
        .map(|(name, value)| format!("{name}={}", text(value)))
        .collect();
    let with = match with.is_empty() {
        true => String::new(),
        false => format!(" WITH ({})", with.join(",")),
    };
    let filter = index.filter.as_deref().filter(|filter| !filter.is_empty());
    format!(
        "CREATE {}INDEX{} {} ON {table} USING {} ({}){with}{};",
        if index.is_unique { "UNIQUE " } else { "" },
        if index.concurrently {
            " CONCURRENTLY"
        } else {
            ""
        },
        quote(&index.name),
        index.method,
        columns.join(","),
        filter
            .map(|filter| format!(" WHERE {filter}"))
            .unwrap_or_default(),
    )
}

fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() {
            snake.push('_');
        }
        snake.extend(letter.to_lowercase());
    }
    snake
}

fn view_options(options: &Document) -> String {
    let options: Vec<_> = options
        .iter()
        .map(|(name, value)| format!("{} = {}", snake_case(name), text(value)))
        .collect();
    options.join(", ")
}

fn create_view(view: &View) -> String {
    let mut sql = format!("CREATE {}VIEW {}", materialized(view), view_name(view));
    if let Some(using) = &view.using {
        sql += &format!(" USING {}", quote(using));
    }
    if let Some(with) = &view.with {
        sql += &format!(" WITH ({})", view_options(with));
    }
    if let Some(tablespace) = &view.tablespace {
        sql += &format!(" TABLESPACE {tablespace}");
    }
    let definition = view.definition.as_deref().unwrap_or("undefined");
    sql += &format!(" AS ({definition})");
    if view.with_no_data == Some(true) {
        sql += " WITH NO DATA";
    }
    sql + ";"
}

fn materialized(view: &View) -> &str {
    match view.materialized {
        true => "MATERIALIZED ",
        false => "",
    }
}

fn view_name(view: &View) -> Name {
    Name::new(&view.schema, &view.name)
}

fn create_policy(table: &Name, policy: &Policy) -> String {
    let to: Vec<_> = policy
        .to
        .iter()
        .flatten()
        .map(|role| match role.as_str() {
            "current_user" | "current_role" | "session_user" | "public" => role.clone(),
            role => quote(role),
        })
        .collect();
    let upper = |text: &Option<String>| text.as_deref().unwrap_or("undefined").to_uppercase();
    let clause = |name: &str, value: &Option<String>| match value.as_deref() {
        None | Some("") => String::new(),
        Some(value) => format!(" {name} ({value})"),
    };
    format!(
        "CREATE POLICY {} ON {table} AS {} FOR {} TO {}{}{};",
        quote(&policy.name),
        upper(&policy.kind),
        upper(&policy.command),
        to.join(", "),
        clause("USING", &policy.using),
        clause("WITH CHECK", &policy.with_check),
    )
}

impl Statement {
    pub fn sql(&self) -> Vec<String> {
        let drop_constraint = |table: &Name, name: &str| {
            format!("ALTER TABLE {table} DROP CONSTRAINT {};", quote(name))
        };
        vec![match self {
            Self::CreateSchema(name) => format!("CREATE SCHEMA {};\n", quote(name)),
            Self::RenameSchema { from, to } => {
                format!("ALTER SCHEMA {} RENAME TO {};\n", quote(from), quote(to))
            }
            Self::DropSchema(name) => format!("DROP SCHEMA {};\n", quote(name)),
            Self::CreateEnum(values) => create_enum(values),
            Self::MoveEnum { from, schema } => {
                format!("ALTER TYPE {from} SET SCHEMA {};", quote(schema))
            }
            Self::RenameEnum { from, name } => {
                format!("ALTER TYPE {from} RENAME TO {};", quote(name))
            }
            Self::AddEnumValue {
                name,
                value,
                before,
            } => {
                let before = before.as_ref();
                let before = before.map(|before| format!(" BEFORE {}", literal(before)));
                format!(
                    "ALTER TYPE {name} ADD VALUE {}{};",
                    literal(value),
                    before.unwrap_or_default()
                )
            }
            Self::ReplaceEnum { values, columns } => return replace_enum(values, columns),
            Self::DropEnum(name) => format!("DROP TYPE {name};"),
            Self::CreateSequence(sequence) => {
                let name = Name::new(&sequence.schema, &sequence.name);
                format!("CREATE SEQUENCE {name}{};", sequence_options(sequence))
            }
            Self::AlterSequence(sequence) => {
                let name = Name::new(&sequence.schema, &sequence.name);
                format!("ALTER SEQUENCE {name}{};", sequence_options(sequence))
            }
            Self::DropSequence(name) => format!("DROP SEQUENCE {name};"),
            Self::CreateTable(table) => return create_table(table),
            Self::DropTable(table) => {
                let name = Name::of(table);
                let policies = table.policies.values();
                let policies = policies.map(|policy| drop_policy(&name, policy));
                let mut sql: Vec<_> = policies.collect();
                sql.push(format!("DROP TABLE {name} CASCADE;"));
                return sql;
            }
            Self::MoveTable { from, schema } => {
                format!("ALTER TABLE {from} SET SCHEMA {};\n", quote(schema))
            }
            Self::RenameTable { from, name } => {
                format!("ALTER TABLE {from} RENAME TO {};", quote(name))
            }
            Self::EnableRls(table) => format!("ALTER TABLE {table} ENABLE ROW LEVEL SECURITY;"),
            Self::DisableRls(table) => format!("ALTER TABLE {table} DISABLE ROW LEVEL SECURITY;"),
            Self::RenameColumn { table, from, to } => format!(
                "ALTER TABLE {table} RENAME COLUMN {} TO {};",
                quote(from),
                quote(to)
            ),
            Self::AddColumn(table, column) => add_column(table, column),
            Self::DropColumn(table, column) => {
                format!("ALTER TABLE {table} DROP COLUMN {};", quote(column))
            }
            Self::AlterColumn(table, column, change) => return alter_column(table, column, change),
            Self::AddPrimaryKey(table, key) => {
                format!("ALTER TABLE {table} ADD {};", primary_key_clause(key))
            }
            Self::DropPrimaryKey(table, key) => drop_constraint(table, &key.name),
            Self::AddUnique(table, unique) => {
                format!("ALTER TABLE {table} ADD {};", unique_clause(unique))
            }
            Self::DropUnique(table, unique) => drop_constraint(table, &unique.name),
            Self::AddCheck(table, check) => {
                format!("ALTER TABLE {table} ADD {};", check_clause(check))
            }
            Self::DropCheck(table, check) => drop_constraint(table, &check.name),
            Self::AddForeignKey(table, key) => add_foreign_key(table, key),
            Self::DropForeignKey(table, key) => drop_constraint(table, &key.name) + "\n",
            Self::CreateIndex(table, index) => create_index(table, index),
            Self::DropIndex(table, index) => {
                format!("DROP INDEX {};", Name::new(&table.schema, &index.name))
            }
            Self::CreateView(view) => create_view(view),
            Self::DropView(view) => {
                format!("DROP {}VIEW {};", materialized(view), view_name(view))
            }
            Self::CreatePolicy(table, policy) => create_policy(table, policy),
            Self::DropPolicy(table, policy) => drop_policy(table, policy),
        }]
    }
}

fn drop_policy(table: &Name, policy: &Policy) -> String {
    format!("DROP POLICY {} ON {table} CASCADE;", quote(&policy.name))
}

pub fn sql(statements: &[Statement]) -> Vec<String> {
    let mut sql: Vec<String> = Vec::new();
    for statement in statements.iter().flat_map(Statement::sql) {
        if !sql.contains(&statement) {
            sql.push(statement);
        }
    }
    sql
}
