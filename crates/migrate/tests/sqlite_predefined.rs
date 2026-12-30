use std::{fs, path::Path, sync::Arc};

use apps::{
    VERSION_3_ROWS, assert_is_page, blocks_everywhere, calls, drafts, find, media, migrated, page,
    pages, raw_strings,
};
use cargohold::{
    Cms, Collection, Config, Document, Result, Sqlite, Start, Value, array,
    db::{
        Create, CreateMigration, CreatedMigration, DbContext, Execute, ExecuteScript, FindGlobal,
        Migrate, PredefinedMigration, PushSchema, UpdateGlobal,
    },
    document, json, migrate, migrate_down, sanitize, start_with, text,
};
use cargohold_migrate::sqlite::{Index, Snapshot, changes, sql};
use cargohold_sql::{Dialect, IdColumn, Options, Schema};
use folder::Folder;

#[path = "common/predefined.rs"]
mod apps;
#[path = "common/sqlite.rs"]
mod folder;

fn quiet(folder: &Folder) -> Sqlite {
    folder.sqlite().auto_increment(true).push(false)
}

async fn rows(cms: &Cms, sql: &str) -> Vec<Document> {
    let ctx = DbContext::default();
    cms.db.execute(&ctx, Execute::new(sql)).await.unwrap()
}

async fn run(cms: &Cms, sql: &str) {
    let ctx = DbContext::default();
    let script = ExecuteScript::new(sql);
    cms.db.execute_script(&ctx, script).await.unwrap();
}

async fn push(cms: &Cms) -> Vec<String> {
    let ctx = DbContext::default();
    let pushed = cms.db.push_schema(&ctx, PushSchema::default()).await;
    pushed.unwrap().statements
}

fn options(id: IdColumn) -> Options {
    let mut options = Options::new(Dialect::Sqlite);
    options.id = id;
    options.auto_increment = id == IdColumn::Serial;
    options
}

async fn set_up(
    folder: &Folder,
    config: impl Fn(Sqlite) -> Config,
    id: IdColumn,
    change: impl FnOnce(&mut Snapshot),
    rows: &str,
) {
    let db = || quiet(folder).id_type(id);
    let (sanitized, _) = sanitize(config(db())).await.unwrap();
    let schema = Schema::new(&sanitized, options(id)).unwrap();
    let empty = Snapshot::default();
    let mut old = Snapshot::of(&schema, &empty).unwrap();
    change(&mut old);
    let directory = folder.0.join("migrations");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("0_old.json"), old.to_json().unwrap()).unwrap();
    let cms = start_with(config(db()), Start::Command).await.unwrap();
    let statements = changes(&empty, &old, None).unwrap();
    run(&cms, &sql(&statements).join("\n")).await;
    run(&cms, rows).await;
    cms.db.disconnect().await.unwrap();
}

async fn try_create(
    folder: &Folder,
    config: impl Fn(Sqlite) -> Config,
    file: &str,
) -> Result<CreatedMigration> {
    let db = quiet(folder).migration_dir(folder.0.join("migrations"));
    let (config, db) = sanitize(config(db)).await.unwrap();
    let args = CreateMigration {
        file: (!file.is_empty()).then(|| file.into()),
        ..CreateMigration::default()
    };
    db.create_migration(Arc::new(config), args).await
}

async fn create(folder: &Folder, config: impl Fn(Sqlite) -> Config, file: &str) -> String {
    let created = try_create(folder, config, file).await.unwrap();
    fs::read_to_string(created.path.unwrap()).unwrap()
}

async fn has_no_changes(folder: &Folder, config: impl Fn(Sqlite) -> Config) {
    let created = try_create(folder, config, "").await.unwrap();
    assert!(!created.created, "{created:?}");
}

fn copy(from: &Folder, name: &str) -> Folder {
    let to = Folder::new(name);
    let file = |folder: &Folder| -> std::path::PathBuf { Path::new(&folder.0).join("test.db") };
    fs::copy(file(from), file(&to)).unwrap();
    to
}

fn to_version_3(snapshot: &mut Snapshot) {
    let mut converted = Vec::new();
    for (name, table) in &mut snapshot.tables {
        let Some(mut id) = table.columns.shift_remove("_uuid") else {
            continue;
        };
        id.name = "id".into();
        id.primary_key = true;
        id.not_null = true;
        table.columns.insert("id".into(), id);
        table
            .indexes
            .retain(|_, index| !index.columns.iter().any(|column| column == "_uuid"));
        converted.push(name.clone());
    }
    for table in snapshot.tables.values_mut() {
        for foreign_key in table.foreign_keys.values() {
            if converted.contains(&foreign_key.table_to) {
                table.columns[&foreign_key.columns_from[0]].kind = "text".into();
            }
        }
    }
}

#[tokio::test]
async fn row_ids_keep_every_row() {
    let old = Folder::new("sqlite-row-ids");
    let config = |db: Sqlite| pages(db);
    set_up(&old, config, IdColumn::Serial, to_version_3, VERSION_3_ROWS).await;
    let empty = Folder::new("sqlite-row-ids-empty");
    let error = try_create(&empty, config, "row-ids").await.unwrap_err();
    assert!(
        error.to_string().contains("requires the snapshot"),
        "{error}"
    );
    let source = create(&old, config, "@payloadcms/db-sqlite/row-ids").await;
    let [plan] = raw_strings(&source).try_into().unwrap();
    has_no_changes(&old, config).await;

    for transactions in [false, true] {
        let folder = copy(&old, &format!("sqlite-row-ids-{transactions}"));
        let ids = || PredefinedMigration::RowIds { plan: plan.clone() };
        let db = || {
            quiet(&folder)
                .transactions(transactions)
                .migrations(calls(ids(), None))
        };
        let cms = start_with(pages(db()), Start::Command).await.unwrap();
        let ctx = DbContext::default();
        let error = cms.db.push_schema(&ctx, PushSchema::default()).await;
        let error = error.unwrap_err().to_string();
        assert!(error.contains("--file row-ids"), "{error}");

        let everything = "select * from pages_items order by id";
        let before = rows(&cms, everything).await;
        for (own, drop, problem) in [
            (
                "create table notes (id int, item text references PAGES_items (id))",
                "drop table notes",
                "\"notes\" references",
            ),
            (
                "create index own on pages_items (label)",
                "drop index own",
                "custom triggers or indexes",
            ),
            (
                "create trigger own after insert on pages_items begin select 1; end",
                "drop trigger own",
                "custom triggers or indexes",
            ),
        ] {
            run(&cms, own).await;
            let error = migrate(&cms, Migrate::default()).await;
            let error = error.unwrap_err().to_string();
            assert!(error.contains(problem), "{error}");
            assert_eq!(rows(&cms, everything).await, before);
            run(&cms, drop).await;
        }

        let mut broken: Value = serde_json::from_str(&plan).unwrap();
        let indexes = broken["indexStatements"].as_array_mut().unwrap();
        indexes.push(json!(
            "create unique index broken on pages_items (_parent_id);"
        ));
        let broken = PredefinedMigration::RowIds {
            plan: broken.to_string(),
        };
        let error = cms.db.predefined_migration(&ctx, broken).await;
        let error = error.unwrap_err().to_string();
        assert!(error.contains("UNIQUE constraint failed"), "{error}");
        assert_eq!(rows(&cms, everything).await, before);

        migrate(&cms, Migrate::default()).await.unwrap();
        assert_is_page(&find(&cms, "pages", 1).await);
        let ids_of = "select id, _uuid from pages_items order by id";
        assert_eq!(
            json!(rows(&cms, ids_of).await),
            json!([{ "id": 1, "_uuid": "a" }, { "id": 2, "_uuid": "b" }])
        );
        let again = Create::new("pages", page());
        let doc = cms.db.create(&ctx, again).await.unwrap();
        assert_is_page(&doc);
        let converted = rows(&cms, everything).await;
        assert_eq!(converted.len(), 4);
        let result = migrate_down(&cms).await.unwrap();
        assert_eq!(result.rolled_back, ["predefined"]);
        cms.db.predefined_migration(&ctx, ids()).await.unwrap();
        assert_eq!(rows(&cms, everything).await, converted);
        assert_eq!(push(&cms).await, Vec::<String>::new());
        run(&cms, "delete from pages where id = 1").await;
        assert_eq!(rows(&cms, everything).await.len(), 2);
    }

    let folder = copy(&old, "sqlite-row-ids-names");
    let ids = PredefinedMigration::RowIds { plan };
    let db = quiet(&folder).migrations(calls(ids, None));
    let cms = start_with(pages(db), Start::Command).await.unwrap();
    for sql in [
        "alter table pages_items_tags rename to other",
        "alter table other rename to PAGES_ITEMS_TAGS",
        "create table \"pages_bloc\u{212a}s_person\" (id text primary key)",
        "create table notes (person text references \"pages_bloc\u{212a}s_person\" (id))",
        "insert into \"pages_bloc\u{212a}s_person\" values ('own')",
        "insert into notes values ('own')",
    ] {
        run(&cms, sql).await;
    }
    migrate(&cms, Migrate::default()).await.unwrap();
    assert_is_page(&find(&cms, "pages", 1).await);
    let notes = "select person from notes join \"pages_bloc\u{212a}s_person\" on id = person";
    assert_eq!(json!(rows(&cms, notes).await), json!([{ "person": "own" }]));
}

#[tokio::test]
async fn row_ids_become_uuids() {
    for (name, id) in [("uuid", IdColumn::Uuid), ("uuidv7", IdColumn::UuidV7)] {
        let folder = Folder::new(&format!("sqlite-row-ids-{name}"));
        let config = |db: Sqlite| {
            Config::new("secret", db.id_type(id)).collection(
                Collection::new("pages")
                    .authorship(false)
                    .versions(false)
                    .field(array("items").field(text("label"))),
            )
        };
        let old = "insert into pages (id) values ('019b3534-0000-7000-8000-000000000001');
             insert into pages_items (_order, _parent_id, id, label)
                values (1, '019b3534-0000-7000-8000-000000000001', 'it''s', 'A');";
        set_up(&folder, config, id, to_version_3, old).await;
        let source = create(&folder, config, "row-ids").await;
        let [plan] = raw_strings(&source).try_into().unwrap();
        let cms = start_with(config(quiet(&folder)), Start::Command).await;
        let cms = cms.unwrap();
        cms.db
            .predefined_migration(&DbContext::default(), PredefinedMigration::RowIds { plan })
            .await
            .unwrap();
        let ids = rows(&cms, "select id, _uuid from pages_items").await;
        let version = if name == "uuid" { "4" } else { "7" };
        assert_eq!(&ids[0]["id"].as_str().unwrap()[14..15], version);
        assert_eq!(ids[0]["_uuid"], "it's");
        assert_eq!(push(&cms).await, Vec::<String>::new());
    }
}

fn to_sizes(snapshot: &mut Snapshot) {
    let rename = |name: &str| name.replace("variants_", "sizes_");
    for table in snapshot.tables.values_mut() {
        let columns = std::mem::take(&mut table.columns).into_values();
        table.columns = columns
            .map(|mut column| {
                column.name = rename(&column.name);
                (column.name.clone(), column)
            })
            .collect();
        let indexes = std::mem::take(&mut table.indexes).into_values();
        table.indexes = indexes
            .map(|mut index| {
                for column in &mut index.columns {
                    if column.contains("variants_") {
                        *column = rename(column);
                        let path = column.trim_end_matches("_filename");
                        let name = format!("{}_{path}_{column}", table.name);
                        let name: String = name.chars().take(56).collect();
                        index.name = format!("{name}_idx");
                    }
                }
                (index.name.clone(), index)
            })
            .collect();
    }
}

async fn names(cms: &Cms) -> Vec<Document> {
    let named = |column: &str| format!("({column} like '%sizes%' or {column} like '%variants%')");
    let query = format!(
        "select m.name as \"table\", p.name from sqlite_master m, pragma_table_info(m.name) p
         where m.type = 'table' and {}
         union all select tbl_name, name from sqlite_master where type = 'index' and {}
         order by 1, 2",
        named("p.name"),
        named("name"),
    );
    rows(cms, &query).await
}

#[tokio::test]
async fn sizes_become_variants_and_back() {
    let folder = Folder::new("sqlite-sizes");
    let config = |db: Sqlite| media(db);
    let old = "insert into `me\"dia` (id, filename, sizes_big_card_filename) values (1, 'a.png', 'b.png');
         insert into `_me\"dia_v` (parent_id, version_sizes_big_card_filename) values (1, 'c.png');";
    set_up(&folder, config, IdColumn::Serial, to_sizes, old).await;
    let source = create(&folder, config, "sizes-to-variants").await;
    assert!(source.contains("db::PredefinedMigration"), "{source}");
    assert!(source.contains("PredefinedMigration::SizesToVariants"));
    assert!(source.contains("PredefinedMigration::VariantsToSizes"));
    has_no_changes(&folder, config).await;

    let to_variants = PredefinedMigration::SizesToVariants;
    let empty = Folder::new("sqlite-sizes-empty");
    let empty = apps::command(media(quiet(&empty))).await;
    let ctx = DbContext::default();
    empty
        .db
        .predefined_migration(&ctx, to_variants.clone())
        .await
        .unwrap();
    let back = PredefinedMigration::VariantsToSizes;
    let migrations = calls(to_variants.clone(), Some(back));
    let db = quiet(&folder).migrations(migrations);
    let cms = start_with(media(db), Start::Command).await.unwrap();
    let sizes = names(&cms).await;
    let has = |name: &str| sizes.iter().any(|row| row["name"] == name);
    assert!(has("sizes_big_card_filename"));
    assert!(has("me\"dia_sizes_big_card_sizes_big_card_filename_idx"));
    migrate(&cms, Migrate::default()).await.unwrap();
    cms.db
        .predefined_migration(&ctx, to_variants)
        .await
        .unwrap();
    assert_eq!(
        json!(find(&cms, "media", 1).await["variants"]["bigCard"]["filename"]),
        "b.png"
    );
    let version = "select version_variants_big_card_filename as name from `_me\"dia_v`";
    assert_eq!(
        json!(rows(&cms, version).await),
        json!([{ "name": "c.png" }])
    );
    assert_eq!(push(&cms).await, Vec::<String>::new());

    run(&cms, "delete from payload_migrations where batch = -1").await;
    migrate_down(&cms).await.unwrap();
    assert_eq!(names(&cms).await, sizes);
    for (column, problem) in [
        (
            "other",
            "contains both the \"sizes\" and \"variants\" fields",
        ),
        (
            "big_card_filename",
            "contains both \"sizes_big_card_filename\" and \"variants_big_card_filename\"",
        ),
    ] {
        let column = format!("variants_{column}");
        let add = format!("alter table `me\"dia` add column {column} text");
        run(&cms, &add).await;
        let error = migrate(&cms, Migrate::default()).await.unwrap_err();
        assert!(error.to_string().contains(problem), "{error}");
        assert!(names(&cms).await.len() > sizes.len());
        run(&cms, &format!("alter table `me\"dia` drop column {column}")).await;
    }
}

fn to_one_status(snapshot: &mut Snapshot) {
    for (main, column) in [
        ("posts", "_status"),
        ("notes", "_status"),
        ("site", "_status"),
        ("_posts_v", "version__status"),
        ("_notes_v", "version__status"),
        ("_site_v", "version__status"),
    ] {
        let locales = format!("{main}_locales");
        let table = &mut snapshot.tables[&locales];
        let status = table.columns.shift_remove(column).unwrap();
        table
            .indexes
            .retain(|_, index| !index.columns.iter().any(|it| it == column));
        if main.contains("notes") {
            snapshot.tables.shift_remove(&locales);
        }
        let main = &mut snapshot.tables[main];
        if column == "version__status" {
            let snapshots = main.columns["latest"].clone();
            main.columns.insert("snapshot".into(), snapshots);
            main.columns["snapshot"].name = "snapshot".into();
        }
        main.columns.insert(column.into(), status);
        let name = format!("{}_{column}_idx", main.name);
        let index = Index {
            name: name.clone(),
            columns: vec![column.into()],
            is_unique: false,
            filter: None,
        };
        main.indexes.insert(name, index);
    }
}

#[tokio::test]
async fn status_becomes_one_per_language() {
    let folder = Folder::new("sqlite-status");
    let config = |db: Sqlite| drafts(db);
    let old = "insert into posts (id, _status) values
            (1, 'published'), (2, 'published'), (3, 'published'), (4, 'published'), (5, 'draft');
         insert into posts_locales (_locale, _parent_id, title)
            values ('en', 1, 'One'), ('de', 1, 'Eins'), ('en', 2, 'Two'), ('en', 3, 'Three'), ('en', 4, 'Four');
         insert into _posts_v (id, parent_id, version__status, published_locale, snapshot, created_at) values
            (1, 1, 'published', null, null, '2025-01-01T00:00:00.000Z'),
            (2, 1, 'draft', null, null, '2025-01-02T00:00:00.000Z'),
            (3, 1, 'published', 'en', null, '2025-01-03T00:00:00.000Z'),
            (4, 1, 'draft', null, 1, '2025-01-04T00:00:00.000Z'),
            (5, 3, 'published', null, null, '2025-01-01T00:00:00.000Z'),
            (6, 3, 'draft', null, null, '2025-01-02T00:00:00.000Z'),
            (7, 4, 'published', 'en', null, '2025-01-01T00:00:00.000Z'),
            (8, 4, 'draft', null, null, '2025-01-02T00:00:00.000Z'),
            (9, 5, 'published', null, null, '2025-01-01T00:00:00.000Z'),
            (10, 5, 'draft', null, null, '2025-01-02T00:00:00.000Z');
         insert into _posts_v_locales (_locale, _parent_id, version_title)
            select l.value, v.id, 'title' from _posts_v v cross join json_each('[\"en\",\"de\"]') l;
         insert into notes (id, title, _status) values
            (1, 'Note', 'published'), (2, 'Other', 'draft'), (3, 'Third', 'published'), (4, 'Fourth', 'published');
         insert into _notes_v (id, parent_id, version_title, version__status, published_locale) values
            (1, 1, 'Note', 'published', null),
            (2, 3, 'Third', 'published', 'de'), (3, 3, 'Third', 'draft', null),
            (4, 4, 'Fourth', 'published', 'de'), (5, 4, 'Fourth', 'draft', null), (6, 4, 'Fourth', 'draft', null);
         insert into site (id, _status) values (1, 'published');
         insert into site_locales (_locale, _parent_id, title) values ('en', 1, 'Site'), ('de', 1, 'Seite');
         insert into _site_v (id, version__status, published_locale, created_at) values
            (1, 'published', 'de', '2025-01-01T00:00:00.000Z'), (2, 'draft', null, '2025-01-02T00:00:00.000Z');
         insert into _site_v_locales (_locale, _parent_id) values ('en', 1), ('de', 1);";
    set_up(&folder, config, IdColumn::Serial, to_one_status, old).await;
    let source = create(&folder, config, "localize-status").await;
    assert!(source.contains("PredefinedMigration::LocalizeStatus"));
    let missing = [
        ("notes_locales", "summary"),
        ("_notes_v_locales", "version_summary"),
    ];
    let missing =
        missing.map(|(table, column)| format!("ALTER TABLE `{table}` ADD `{column}` text;"));
    let next = create(&folder, config, "").await;
    assert_eq!(raw_strings(&next)[0].trim(), missing.join("\n"));

    let migrations = calls(PredefinedMigration::LocalizeStatus, None);
    let cms = migrated(drafts(quiet(&folder).migrations(migrations)))
        .await
        .unwrap();
    let versions = "select _parent_id as id, _locale as locale, version__status as status
        from _posts_v_locales order by 1, 2 desc";
    let status = |id: i64, en: &str, de: &str| {
        [
            json!({ "id": id, "locale": "en", "status": en }),
            json!({ "id": id, "locale": "de", "status": de }),
        ]
    };
    assert_eq!(
        json!(rows(&cms, versions).await),
        json!(
            [
                status(1, "published", "published"),
                status(2, "draft", "draft"),
                status(3, "published", "draft"),
                status(5, "published", "published"),
                status(6, "draft", "draft"),
                status(7, "published", "draft"),
                status(8, "draft", "draft"),
                status(9, "published", "published"),
                status(10, "draft", "draft"),
            ]
            .concat()
        )
    );
    let ctx = DbContext::default();
    for (id, en, de) in [
        (1, "published", "published"),
        (2, "published", "published"),
        (3, "published", "published"),
        (4, "published", "draft"),
        (5, "draft", "draft"),
    ] {
        let post = find(&cms, "posts", id).await;
        assert_eq!(post["_status"], json!({ "en": en, "de": de }), "{id}");
    }
    let badges =
        "select _locale as locale from posts_locales where _parent_id = 2 and badge is null";
    assert_eq!(json!(rows(&cms, badges).await), json!([{ "locale": "de" }]));
    let notes = "select _parent_id as id, _locale as locale, _status as status
        from notes_locales order by 1, 2 desc";
    assert_eq!(
        json!(rows(&cms, notes).await),
        json!(
            [
                status(1, "published", "published"),
                status(2, "draft", "draft"),
                status(3, "draft", "published"),
                status(4, "published", "published"),
            ]
            .concat()
        )
    );
    let site = cms
        .db
        .find_global(&ctx, FindGlobal::new("site"))
        .await
        .unwrap();
    assert_eq!(
        site.unwrap()["_status"],
        json!({ "en": "draft", "de": "published" })
    );
    assert_eq!(push(&cms).await, missing);
    cms.db
        .predefined_migration(&ctx, PredefinedMigration::LocalizeStatus)
        .await
        .unwrap();
}

#[tokio::test]
async fn blocks_become_json() {
    let old = Folder::new("sqlite-blocks");
    let config = |db: Sqlite| blocks_everywhere(db);
    let people = "insert into people (id, name) values (1, 'One'), (2, 'Two')";
    set_up(&old, config, IdColumn::Serial, |_| {}, people).await;
    let ctx = DbContext::default();
    let cms = start_with(config(quiet(&old)), Start::Command)
        .await
        .unwrap();
    let create_page = Create::new("pages", page());
    let page = cms.db.create(&ctx, create_page).await.unwrap();
    let person =
        |id: &str| json!({ "blockType": "person", "id": id, "role": id, "friends": [2, 1] });
    let localized = json!({ "en": [person("a"), person("b")], "de": [person("c")] });
    let mut posts = Vec::new();
    for _ in 0..3 {
        let data = document! { "fans": [2], "layout": localized.clone() };
        let create = Create::new("posts", data);
        posts.push(cms.db.create(&ctx, create).await.unwrap());
    }
    let site = document! { "layout": localized.clone(), "createdAt": "2025-01-01T00:00:00.000Z" };
    let site = cms
        .db
        .update_global(&ctx, UpdateGlobal::new("site", site))
        .await
        .unwrap();
    cms.db.disconnect().await.unwrap();

    let source = create(&old, config, "blocks-as-json").await;
    let [before, after] = raw_strings(&source).try_into().unwrap();
    let config = |db: Sqlite| blocks_everywhere(db.blocks_as_json(true));
    has_no_changes(&old, config).await;
    for transactions in [false, true] {
        let folder = copy(&old, &format!("sqlite-blocks-{transactions}"));
        let migrations = |after: &str| {
            let (before, after) = (before.clone(), after.into());
            calls(PredefinedMigration::BlocksAsJson { before, after }, None)
        };
        let db = || quiet(&folder).transactions(transactions);
        let broken = format!("{after}\ndrop table missing;");
        let cms = start_with(
            blocks_everywhere(db().migrations(migrations(&broken))),
            Start::Command,
        );
        let cms = cms.await.unwrap();
        let error = migrate(&cms, Migrate::default()).await.unwrap_err();
        assert!(error.to_string().contains("no such table"), "{error}");
        assert_eq!(find(&cms, "pages", 1).await, page);
        assert_eq!(find(&cms, "posts", 3).await, posts[2]);
        cms.db.disconnect().await.unwrap();

        let cms = migrated(config(db().migrations(migrations(&after))))
            .await
            .unwrap();
        assert_eq!(find(&cms, "pages", 1).await, page);
        assert_eq!(find(&cms, "posts", 3).await, posts[2]);
        let relations = rows(&cms, "select distinct path from posts_rels").await;
        assert_eq!(json!(relations), json!([{ "path": "fans" }]));
        let found = cms
            .db
            .find_global(&ctx, FindGlobal::new("site"))
            .await
            .unwrap();
        assert_eq!(found.unwrap()["layout"], site["layout"]);
        assert_eq!(push(&cms).await, Vec::<String>::new());
    }
}
