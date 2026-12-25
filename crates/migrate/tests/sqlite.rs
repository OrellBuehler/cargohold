use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Arc,
    sync::atomic::{AtomicUsize, Ordering},
};

use cargohold::{
    Config, Database, Document, Result, Value,
    db::{DbContext, Execute, ExecuteScript, Prompt},
    json, sanitize, sqlite,
};
use cargohold_migrate::sqlite::{Change, Column, Index, Snapshot, Table, changes, read, sql};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("cargohold-migrate-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    async fn open(&self) -> Arc<dyn Database> {
        let db = sqlite(format!("file:{}/test.db", self.0.display()));
        let (config, db) = sanitize(Config::new("secret", db)).await.unwrap();
        db.connect(Arc::new(config)).await.unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Default)]
struct InTurn(AtomicUsize);

impl Prompt for InTurn {
    fn confirm(&self, _question: &str) -> Result<bool> {
        Ok(true)
    }

    fn choose(&self, _question: &str, answers: &[String]) -> Result<usize> {
        Ok(self.0.fetch_add(1, Ordering::Relaxed) % answers.len())
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }

    fn is(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

const TABLES: [&str; 6] = ["posts", "pages", "Media", "users", "posts_rels", "or`der"];
const COLUMNS: [&str; 7] = [
    "title",
    "slug",
    "select",
    "createdAt",
    "count",
    "b`c",
    "x\"y",
];
const NOW: &str = "(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))";

fn snapshot(random: &mut Random) -> Snapshot {
    let tables: Vec<_> = TABLES.into_iter().filter(|_| random.is(65)).collect();
    let mut snapshot = Snapshot::default();
    for name in &tables {
        let table = table(random, name, &tables);
        snapshot.tables.insert((*name).into(), table);
    }
    snapshot
}

fn table(random: &mut Random, name: &str, tables: &[&str]) -> Table {
    let mut table = Table {
        name: name.into(),
        ..Table::default()
    };
    let is_text = random.is(20);
    let id = Column {
        name: "id".into(),
        kind: if is_text { "text" } else { "integer" }.into(),
        primary_key: true,
        not_null: true,
        autoincrement: !is_text && random.is(50),
        ..Column::default()
    };
    table.columns.insert("id".into(), id);
    let columns: Vec<_> = COLUMNS.into_iter().filter(|_| random.is(60)).collect();
    for column in columns {
        let (kind, defaults) = match random.below(3) {
            0 => ("text", vec![json!("'it''s, (a) \"b\"'"), json!(NOW)]),
            1 => ("integer", vec![json!(false), json!(-3)]),
            _ => ("numeric", vec![json!(1.5), json!(7)]),
        };
        let default = random.is(40).then(|| {
            let index = random.below(2) as usize;
            defaults[index].clone()
        });
        let converted = Column {
            name: column.into(),
            kind: kind.into(),
            not_null: default.is_some() && random.is(50) || random.is(4),
            default,
            ..Column::default()
        };
        table.columns.insert(column.into(), converted);
        if random.is(30) {
            let index = Index {
                name: format!("{name}_{column}_idx"),
                columns: vec![column.into()],
                is_unique: false,
                filter: random.is(20).then(|| "id > 1".into()),
            };
            table.indexes.insert(index.name.clone(), index);
        }
    }
    let targets: Vec<_> = tables.iter().filter(|_| random.is(30)).collect();
    for target in targets {
        let column = format!("{target}_id");
        let converted = Column {
            name: column.clone(),
            kind: "integer".into(),
            ..Column::default()
        };
        table.columns.insert(column.clone(), converted);
        let action = ["cascade", "set null", "no action"][random.below(3) as usize];
        let key = json!({
            "name": format!("{name}_{column}_{target}_id_fk"),
            "tableFrom": name,
            "tableTo": target,
            "columnsFrom": [column],
            "columnsTo": ["id"],
            "onUpdate": "no action",
            "onDelete": action,
        });
        let key: cargohold_migrate::ForeignKey = serde_json::from_value(key).unwrap();
        table.foreign_keys.insert(key.name.clone(), key);
    }
    if random.is(20) {
        let check = json!({ "name": format!("{name}_check"), "value": "id <> 'a)b' and (1 = 1)" });
        let check: cargohold_migrate::Check = serde_json::from_value(check).unwrap();
        table.check_constraints.insert(check.name.clone(), check);
    }
    table
}

fn quote(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

async fn run(db: &dyn Database, statements: &[String]) -> Result<()> {
    let script = ExecuteScript::new(statements.join("\n"));
    db.execute_script(&DbContext::default(), script).await
}

async fn rows(db: &dyn Database, sql: &str) -> Vec<Document> {
    let ctx = DbContext::default();
    db.execute(&ctx, Execute::new(sql)).await.unwrap()
}

type Dump = BTreeMap<String, Vec<HashMap<String, String>>>;

async fn dump(db: &dyn Database, snapshot: &Snapshot) -> Dump {
    let mut dump = Dump::new();
    for table in snapshot.tables.keys() {
        let sql = format!("select * from {} order by id", quote(table));
        let text = |value: Value| match value {
            Value::String(text) => text,
            value => value.to_string(),
        };
        let rows = rows(db, &sql).await.into_iter().map(|row| {
            let row = row.into_iter();
            row.map(|(name, value)| (name, text(value))).collect()
        });
        dump.insert(table.clone(), rows.collect());
    }
    dump
}

fn fill(random: &mut Random, snapshot: &Snapshot) -> Vec<String> {
    let mut statements = vec!["PRAGMA foreign_keys=OFF;".to_string()];
    for table in snapshot.tables.values() {
        for id in 1..=random.below(4) {
            let columns: Vec<_> = table.columns.keys().map(|name| quote(name)).collect();
            let values = table.columns.values().map(|column| {
                let is_key = table
                    .foreign_keys
                    .values()
                    .any(|key| key.columns_from == [column.name.clone()]);
                match column.kind.as_str() {
                    _ if column.primary_key => id.to_string(),
                    _ if is_key => "null".into(),
                    "text" => format!("'{} {id} ''ö'", column.name),
                    "integer" => (id * 10).to_string(),
                    _ => format!("{id}.25"),
                }
            });
            let values: Vec<_> = values.collect();
            statements.push(format!(
                "INSERT INTO {} ({}) VALUES ({});",
                quote(&table.name),
                columns.join(", "),
                values.join(", "),
            ));
        }
        for key in table.foreign_keys.values() {
            statements.push(format!(
                "UPDATE {} SET {} = (select max(id) from {});",
                quote(&table.name),
                quote(&key.columns_from[0]),
                quote(&key.table_to),
            ));
        }
    }
    statements
}

fn expected(before: &Dump, after: &Snapshot, changes: &[Change]) -> Dump {
    let mut tables: HashMap<&str, &str> = HashMap::new();
    let mut columns: HashMap<(&str, &str), &str> = HashMap::new();
    for change in changes {
        match change {
            Change::RenameTable { from, to } => {
                tables.insert(to, from);
            }
            Change::RenameColumn { table, from, to } => {
                columns.insert((table, to), from);
            }
            _ => {}
        }
    }
    let is_new = |name: &str| {
        let mut changes = changes.iter();
        changes.any(|change| matches!(change, Change::CreateTable(table) if table.name == name))
    };
    let kept = after.tables.values().map(|table| {
        let name = table.name.as_str();
        if is_new(name) {
            return (name.to_string(), Vec::new());
        }
        let old = &before[tables.get(name).copied().unwrap_or(name)];
        let rows = old.iter().map(|row| {
            let kept = table.columns.keys().filter_map(|column| {
                let old = columns.get(&(name, column.as_str())).copied();
                let value = row.get(old.unwrap_or(column))?;
                Some((column.clone(), value.clone()))
            });
            kept.collect()
        });
        (name.to_string(), rows.collect())
    });
    kept.collect()
}

fn is_missing_a_value(table: &Table, row: &HashMap<String, String>) -> bool {
    let mut required = table.columns.values().filter(|column| column.not_null);
    required.any(|column| {
        let value = row.get(&column.name);
        value.map_or(column.default.is_none(), |value| value == "null")
    })
}

fn is_dangling(table: &Table, row: &HashMap<String, String>, all: &Dump) -> bool {
    table.foreign_keys.values().any(|key| {
        let value = row.get(&key.columns_from[0]);
        value.is_some_and(|value| {
            let mut targets = all[&key.table_to].iter();
            value != "null" && !targets.any(|target| target["id"] == *value)
        })
    })
}

fn only_known(found: Dump, expected: &Dump) -> Dump {
    let mut found = found;
    for (table, rows) in &mut found {
        for (row, expected) in rows.iter_mut().zip(&expected[table]) {
            row.retain(|column, _| expected.contains_key(column));
        }
    }
    found
}

async fn is_whole(db: &dyn Database) -> bool {
    rows(db, "pragma foreign_key_check").await.is_empty()
        && rows(db, "pragma integrity_check").await
            == [cargohold::document! { "integrity_check": "ok" }]
        && rows(db, "pragma foreign_keys").await[0]["foreign_keys"] == 1
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_the_rows_through_random_changes() {
    let setting = |name: &str, default: u64| {
        let value = std::env::var(name);
        value.map_or(default, |value| value.parse().unwrap())
    };
    let count = setting("CARGOHOLD_RANDOM_CASES", 60);
    let start = setting("CARGOHOLD_RANDOM_START", 1);
    let folder = Folder::new("random");
    let db = folder.open().await;
    let db = db.as_ref();
    let ctx = DbContext::default();
    let (mut changed, mut refused) = (0, 0);
    for seed in start..start + count {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        db.drop_database(&ctx, Default::default()).await.unwrap();
        let (before, after) = (snapshot(&mut random), snapshot(&mut random));
        let create = changes(&Snapshot::default(), &before, None).unwrap();
        run(db, &sql(&create)).await.unwrap();
        let found = read(db, &ctx).await.unwrap();
        let left = changes(&found, &before, None).unwrap();
        assert!(left.is_empty(), "seed {seed}: {}", sql(&left).join("\n"));
        run(db, &fill(&mut random, &before)).await.unwrap();

        let rows = dump(db, &before).await;
        let steps = changes(&before, &after, Some(&InTurn::default())).unwrap();
        let script = sql(&steps);
        let expected = expected(&rows, &after, &steps);
        let is_impossible = after.tables.values().any(|table| {
            let mut rows = expected[&table.name].iter();
            rows.any(|row| is_missing_a_value(table, row) || is_dangling(table, row, &expected))
        });
        let result = run(db, &script).await;
        if is_impossible {
            assert!(result.is_err(), "seed {seed}");
            assert_eq!(dump(db, &before).await, rows, "seed {seed}");
            refused += 1;
            continue;
        }
        if let Err(error) = result {
            panic!("seed {seed}: {error}\n{}", script.join("\n"));
        }
        let found = read(db, &ctx).await.unwrap();
        let left = changes(&found, &after, None).unwrap();
        assert!(left.is_empty(), "seed {seed}: {}", sql(&left).join("\n"));
        let found = only_known(dump(db, &after).await, &expected);
        assert_eq!(found, expected, "seed {seed}\n{}", script.join("\n"));
        assert!(is_whole(db).await, "seed {seed}\n{}", script.join("\n"));
        changed += 1;
    }
    println!("{changed} changed, {refused} refused");
}
