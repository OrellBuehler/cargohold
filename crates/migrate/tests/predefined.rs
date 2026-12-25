use std::{fs, path::Path, sync::Arc};

use cargohold::{
    Block, Cms, Collection, CollectionVersions, Config, Document, Drafts, Global, GlobalVersions,
    ImageSize, Localization, Postgres, Req, Result, Start, Upload, Value, array, blocks,
    db::{
        Create, CreateMigration, CreatedMigration, DbContext, FindGlobal, FindOne, Migrate,
        Migration, PredefinedMigration, UpdateGlobal,
    },
    document, field, json, migrate, migrate_down, relationship, sanitize, start_with, text,
};
use cargohold_migrate::{Mode, Snapshot, changes, sql};
use cargohold_sql::{Dialect, Options, Schema};
use cms::{database, directory, nothing, postgres, push, rows, run, schema, table};

#[path = "common/cms.rs"]
mod cms;

async fn command(config: Config) -> Cms {
    start_with(config, Start::Command).await.unwrap()
}

fn move_to(snapshot: &mut Snapshot, schema: &str) {
    if schema == "public" {
        return;
    }
    let moved = |key: &str| key.replacen("public.", &format!("{schema}."), 1);
    snapshot.schemas = [(schema.into(), schema.into())].into();
    let enums = std::mem::take(&mut snapshot.enums).into_iter();
    snapshot.enums = enums
        .map(|(key, mut values)| {
            values.schema = schema.into();
            (moved(&key), values)
        })
        .collect();
    let tables = std::mem::take(&mut snapshot.tables).into_iter();
    snapshot.tables = tables
        .map(|(key, mut table)| {
            table.schema = schema.into();
            for column in table.columns.values_mut() {
                column.type_schema = column.type_schema.take().map(|_| schema.into());
            }
            for foreign_key in table.foreign_keys.values_mut() {
                foreign_key.schema_to = Some(schema.into());
            }
            (moved(&key), table)
        })
        .collect();
}

async fn set_up(
    directory: &Path,
    config: impl Fn(Postgres) -> Config,
    url: &str,
    change: impl FnOnce(&mut Snapshot),
) -> Cms {
    let (sanitized, _) = sanitize(config(postgres(url))).await.unwrap();
    let schema = Schema::new(&sanitized, Options::new(Dialect::Postgres)).unwrap();
    let mut empty = Snapshot::default();
    let mut old = Snapshot::of(&schema, &empty).unwrap();
    change(&mut old);
    move_to(&mut old, cms::schema());
    move_to(&mut empty, cms::schema());
    fs::create_dir_all(directory).unwrap();
    fs::write(directory.join("0_old.json"), old.to_json().unwrap()).unwrap();
    let cms = command(config(postgres(url))).await;
    let statements = changes(&empty, &old, Mode::Migration, None).unwrap();
    run(&cms, &sql(&statements).join("\n")).await;
    cms
}

async fn try_create(
    directory: &Path,
    config: impl Fn(Postgres) -> Config,
    file: &str,
) -> Result<CreatedMigration> {
    let (config, db) = sanitize(config(postgres("").migration_dir(directory)))
        .await
        .unwrap();
    let args = CreateMigration {
        file: (!file.is_empty()).then(|| file.into()),
        ..CreateMigration::default()
    };
    db.create_migration(Arc::new(config), args).await
}

async fn create(directory: &Path, config: impl Fn(Postgres) -> Config, file: &str) -> String {
    let created = try_create(directory, config, file).await.unwrap();
    fs::read_to_string(created.path.unwrap()).unwrap()
}

async fn has_no_changes(directory: &Path, config: impl Fn(Postgres) -> Config) {
    let (config, db) = sanitize(config(postgres("").migration_dir(directory)))
        .await
        .unwrap();
    let args = CreateMigration::default();
    let created = db.create_migration(Arc::new(config), args).await.unwrap();
    assert!(!created.created, "{created:?}");
}

fn raw_strings(source: &str) -> Vec<String> {
    let parts = source.split("r#\"").skip(1);
    parts
        .map(|part| part.split("\"#").next().unwrap().into())
        .collect()
}

fn calls(up: PredefinedMigration, down: Option<PredefinedMigration>) -> Vec<Migration> {
    let run = |migration: Option<PredefinedMigration>| {
        move |req: Req| {
            let migration = migration.clone();
            async move {
                match migration {
                    Some(migration) => req.predefined_migration(migration).await,
                    None => Ok(()),
                }
            }
        }
    };
    vec![Migration::new("predefined", run(Some(up)), run(down))]
}

async fn migrated(config: Config) -> Result<Cms> {
    let cms = command(config).await;
    migrate(&cms, Migrate::default()).await?;
    Ok(cms)
}

async fn find(cms: &Cms, collection: &str, id: i64) -> Document {
    let find = FindOne::new(collection).filter(field("id").equals(id));
    let doc = cms.db.find_one(&DbContext::default(), find).await.unwrap();
    doc.unwrap()
}

fn pages(db: Postgres) -> Config {
    Config::new("secret", db)
        .localization(Localization::new(["en".into(), "de".into()], "en"))
        .collection(
            Collection::new("people")
                .authorship(false)
                .versions(false)
                .field(text("name")),
        )
        .collection(
            Collection::new("pages")
                .authorship(false)
                .versions(false)
                .field(relationship("owner", "people"))
                .field(
                    array("items")
                        .field(text("label"))
                        .field(relationship("author", "people").localized())
                        .field(
                            array("tags")
                                .field(text("name"))
                                .field(relationship("by", "people")),
                        ),
                )
                .field(
                    blocks("layout")
                        .block(
                            Block::new("person")
                                .field(text("role").localized())
                                .field(relationship("who", "people").required()),
                        )
                        .block(
                            Block::new("team").field(relationship("who", "people").has_many(true)),
                        ),
                ),
        )
}

fn page() -> Document {
    document! {
        "owner": 1,
        "items": [
            {
                "id": "a", "label": "A", "author": { "en": 1, "de": 2 },
                "tags": [{ "id": "t", "name": "T", "by": 2 }],
            },
            { "id": "b", "label": "B", "author": {}, "tags": [] },
        ],
        "layout": [
            { "blockType": "person", "id": "p", "role": { "en": "Boss", "de": "Chefin" }, "who": 2, "blockName": null },
            { "blockType": "team", "id": "q", "who": [1, 2], "blockName": null },
        ],
    }
}

fn to_version_3(snapshot: &mut Snapshot) {
    let mut rows = Vec::new();
    for (key, table) in &mut snapshot.tables {
        let Some(mut id) = table.columns.shift_remove("_uuid") else {
            continue;
        };
        id.name = "id".into();
        id.primary_key = true;
        id.not_null = true;
        table.columns.insert("id".into(), id);
        table.indexes.retain(|_, index| {
            let mut columns = index.columns.iter();
            !columns.any(|column| column.expression == "_uuid")
        });
        rows.push(key.trim_start_matches("public.").to_string());
    }
    for table in snapshot.tables.values_mut() {
        for foreign_key in table.foreign_keys.values() {
            if rows.contains(&foreign_key.table_to) {
                table.columns[&foreign_key.columns_from[0]].kind = "varchar".into();
            }
        }
    }
}

const VERSION_3_ROWS: &str = "
    insert into people (id, name) values (1, 'One'), (2, 'Two');
    insert into pages (owner_id) values (1);
    insert into pages_items (_order, _parent_id, id, label) values (1, 1, 'a', 'A'), (2, 1, 'b', 'B');
    insert into pages_items_locales (_locale, _parent_id, author_id, id)
        values ('en', 'a', 1, 7), ('de', 'a', 2, 8);
    insert into pages_items_tags (_order, _parent_id, id, name, by_id) values (1, 'a', 't', 'T', 2);
    insert into pages_blocks_person (_order, _parent_id, _path, id, who_id) values (1, 1, 'layout', 'p', 2);
    insert into pages_blocks_person_locales (_locale, _parent_id, role)
        values ('en', 'p', 'Boss'), ('de', 'p', 'Chefin');
    insert into pages_blocks_team (_order, _parent_id, _path, id) values (2, 1, 'layout', 'q');
    insert into pages_rels (\"order\", parent_id, path, people_id)
        values (1, 1, 'layout.1.who', 1), (2, 1, 'layout.1.who', 2);";

fn assert_is_page(doc: &Document) {
    for (name, value) in page() {
        assert_eq!(doc[&name], value, "{name}: {}", json!(doc));
    }
}

async fn row_ids_keep_every_row() {
    let url = database("row_ids").await;
    let directory = directory("row-ids");
    let cms = set_up(&directory, pages, &url, to_version_3).await;
    run(&cms, VERSION_3_ROWS).await;
    let ctx = DbContext::default();
    let error = cms.db.push_schema(&ctx, Default::default());
    let error = error.await.unwrap_err().to_string();
    assert!(error.contains("--file row-ids"), "{error}");

    let empty = cms::directory("row-ids-empty");
    let error = try_create(&empty, pages, "row-ids").await.unwrap_err();
    assert!(
        error.to_string().contains("requires the snapshot"),
        "{error}"
    );
    fs::remove_dir_all(empty).unwrap();
    let source = create(&directory, pages, "@payloadcms/db-postgres/row-ids").await;
    let [plan] = raw_strings(&source).try_into().unwrap();
    has_no_changes(&directory, pages).await;

    let old_ids = rows(&cms, "select id, label from pages_items order by id").await;
    let mut broken: Value = serde_json::from_str(&plan).unwrap();
    let indexes = broken["indexStatements"].as_array_mut().unwrap();
    let index = format!(
        "create unique index broken on {} ((1));",
        table("pages_items")
    );
    indexes.push(json!(index));
    let plan_of_broken = broken.to_string();
    let broken = PredefinedMigration::RowIds {
        plan: plan_of_broken,
    };
    let error = cms.db.predefined_migration(&ctx, broken).await.unwrap_err();
    assert!(error.to_string().contains("could not create unique index"));
    let still = rows(&cms, "select id, label from pages_items order by id").await;
    assert_eq!(still, old_ids);

    let migrations = calls(PredefinedMigration::RowIds { plan: plan.clone() }, None);
    let config = || pages(postgres(&url).migrations(migrations.clone()));

    run(
        &cms,
        "create table notes (id int, item varchar references pages_items (id))",
    )
    .await;
    let error = migrated(config()).await.unwrap_err().to_string();
    let notes = format!("\"{}.notes\" references", schema());
    assert!(error.contains(&notes), "{error}");
    run(
        &cms,
        "drop table notes;
         create function own() returns trigger language plpgsql as 'begin return new; end;'",
    )
    .await;
    for (own, drop) in [
        ("create index own on pages_items (label)", "drop index own"),
        (
            "create trigger own after insert on pages_items for each row execute function own()",
            "drop trigger own on pages_items",
        ),
    ] {
        run(&cms, own).await;
        let error = migrated(config()).await.unwrap_err().to_string();
        let problem = "custom triggers, grants, or indexes";
        assert!(error.contains(problem), "{error}");
        run(&cms, drop).await;
    }

    let cms = migrated(config()).await.unwrap();
    assert_is_page(&find(&cms, "pages", 1).await);
    let ids = rows(&cms, "select id, _uuid from pages_items order by id").await;
    assert_eq!(
        json!(ids),
        json!([{ "id": 1, "_uuid": "a" }, { "id": 2, "_uuid": "b" }])
    );
    let ctx = DbContext::default();
    let again = Create::new("pages", page());
    let doc = cms.db.create(&ctx, again).await.unwrap();
    assert_is_page(&doc);
    let converted = "select * from pages_items order by id";
    let before = rows(&cms, converted).await;
    let result = migrate_down(&cms).await.unwrap();
    assert_eq!(result.rolled_back, ["predefined"]);
    assert_eq!(rows(&cms, converted).await, before);
    cms.db
        .predefined_migration(&ctx, PredefinedMigration::RowIds { plan })
        .await
        .unwrap();
    assert_eq!(push(&cms).await, Vec::<String>::new());
    fs::remove_dir_all(directory).unwrap();
}

async fn row_ids_become_uuids() {
    for (name, id) in [
        ("uuid", cargohold_sql::IdColumn::Uuid),
        ("uuidv7", cargohold_sql::IdColumn::UuidV7),
    ] {
        let url = database(&format!("row_ids_{name}")).await;
        let config = |db: Postgres| {
            Config::new("secret", db.id_type(id)).collection(
                Collection::new("pages")
                    .authorship(false)
                    .versions(false)
                    .field(array("items").field(text("label"))),
            )
        };
        let (sanitized, _) = sanitize(config(postgres(&url))).await.unwrap();
        let mut options = Options::new(Dialect::Postgres);
        options.id = id;
        let schema = Schema::new(&sanitized, options).unwrap();
        let mut after = Snapshot::of(&schema, &Snapshot::default()).unwrap();
        let mut before = after.clone();
        to_version_3(&mut before);
        move_to(&mut before, cms::schema());
        move_to(&mut after, cms::schema());
        let cms = command(config(postgres(&url))).await;
        let mut empty = Snapshot::default();
        move_to(&mut empty, cms::schema());
        let old = changes(&empty, &before, Mode::Migration, None).unwrap();
        run(&cms, &sql(&old).join("\n")).await;
        run(
            &cms,
            "insert into pages (id) values ('019b3534-0000-7000-8000-000000000001');
             insert into pages_items (_order, _parent_id, id, label)
                values (1, '019b3534-0000-7000-8000-000000000001', 'a', 'A');",
        )
        .await;
        let (_, plan) = cargohold_migrate::row_id_plan(&before, &after, id).unwrap();
        let plan = serde_json::to_string(&plan).unwrap();
        cms.db
            .predefined_migration(&DbContext::default(), PredefinedMigration::RowIds { plan })
            .await
            .unwrap();
        let ids = rows(&cms, "select id::text as id, _uuid from pages_items").await;
        let version = if name == "uuid" { "4" } else { "7" };
        assert_eq!(&ids[0]["id"].as_str().unwrap()[14..15], version);
        assert_eq!(ids[0]["_uuid"], "a");
        assert_eq!(push(&cms).await, Vec::<String>::new());
    }
}

fn media(db: Postgres) -> Config {
    Config::new("secret", db).collection(
        Collection::new("media")
            .db_name("me\"dia")
            .authorship(false)
            .versions(true)
            .upload(Upload::default().variants([ImageSize::new("bigCard")])),
    )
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
                    if column.expression.contains("variants_") {
                        column.expression = rename(&column.expression);
                        let path = column.expression.trim_end_matches("_filename");
                        let name = format!("{}_{path}_{}", table.name, column.expression);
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
    rows(
        cms,
        "select c.relname as \"table\", a.attname as name from pg_class c
            join pg_attribute a on a.attrelid = c.oid
         where c.relnamespace = current_schema()::regnamespace
            and (c.relname like '%sizes%' or c.relname like '%variants%'
                or a.attname like '%sizes%' or a.attname like '%variants%')
         order by 1, 2",
    )
    .await
}

async fn sizes_become_variants_and_back() {
    let url = database("sizes").await;
    let directory = directory("sizes");
    let cms = set_up(&directory, media, &url, to_sizes).await;
    let sizes = names(&cms).await;
    assert!(json!(sizes).to_string().contains("sizes_big_card_filename"));
    run(
        &cms,
        "insert into \"me\"\"dia\" (id, filename, sizes_big_card_filename) values (1, 'a.png', 'b.png');
         insert into \"_me\"\"dia_v\" (parent_id, version_sizes_big_card_filename) values (1, 'c.png');",
    )
    .await;
    let source = create(&directory, media, "sizes-to-variants").await;
    assert!(source.contains("db::PredefinedMigration"), "{source}");
    assert!(source.contains("PredefinedMigration::SizesToVariants"));
    assert!(source.contains("PredefinedMigration::VariantsToSizes"));
    has_no_changes(&directory, media).await;

    let to_variants = PredefinedMigration::SizesToVariants;
    let back = PredefinedMigration::VariantsToSizes;
    let migrations = calls(to_variants.clone(), Some(back));
    let cms = migrated(media(postgres(&url).migrations(migrations)))
        .await
        .unwrap();
    let ctx = DbContext::default();
    cms.db
        .predefined_migration(&ctx, to_variants)
        .await
        .unwrap();
    assert_eq!(
        json!(find(&cms, "media", 1).await["variants"]["bigCard"]["filename"]),
        "b.png"
    );
    assert_eq!(
        json!(
            rows(
                &cms,
                "select version_variants_big_card_filename as name from \"_me\"\"dia_v\""
            )
            .await
        ),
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
        run(
            &cms,
            &format!("alter table \"me\"\"dia\" add column {column} varchar"),
        )
        .await;
        let error = migrate(&cms, Migrate::default()).await.unwrap_err();
        assert!(error.to_string().contains(problem), "{error}");
        assert!(names(&cms).await.len() > sizes.len());
        run(
            &cms,
            &format!("alter table \"me\"\"dia\" drop column {column}"),
        )
        .await;
    }
    fs::remove_dir_all(directory).unwrap();
}

fn drafts(db: Postgres) -> Config {
    let localization = Localization::new(["en".into(), "de".into()], "en");
    let per_language = || Drafts::default().localize_status(true);
    Config::new("secret", db)
        .localization(localization)
        .collection(
            Collection::new("posts")
                .authorship(false)
                .versions(CollectionVersions::default().drafts(per_language()))
                .field(text("title").localized()),
        )
        .collection(
            Collection::new("notes")
                .authorship(false)
                .versions(CollectionVersions::default().drafts(per_language()))
                .field(text("title"))
                .field(text("summary").localized()),
        )
        .collection(
            Collection::new("tags")
                .authorship(false)
                .versions(false)
                .field(text("title").localized()),
        )
        .global(
            Global::new("site")
                .authorship(false)
                .versions(GlobalVersions::default().drafts(per_language()))
                .field(text("title").localized()),
        )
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
        let locales = format!("public.{main}_locales");
        let table = &mut snapshot.tables[&locales];
        let status = table.columns.shift_remove(column).unwrap();
        table.indexes.retain(|_, index| {
            let mut columns = index.columns.iter();
            !columns.any(|it| it.expression == column)
        });
        if main.contains("notes") {
            snapshot.tables.shift_remove(&locales);
        }
        let main = &mut snapshot.tables[&format!("public.{main}")];
        if column == "version__status" {
            let snapshots = main.columns["latest"].clone();
            main.columns.insert("snapshot".into(), snapshots);
            main.columns["snapshot"].name = "snapshot".into();
        }
        main.columns.insert(column.into(), status);
    }
}

async fn status_becomes_one_per_language() {
    let url = database("status").await;
    let directory = directory("status");
    let cms = set_up(&directory, drafts, &url, to_one_status).await;
    run(
        &cms,
        "insert into posts (id, _status) values (1, 'published'), (2, 'published');
         insert into posts_locales (_locale, _parent_id, title)
            values ('en', 1, 'One'), ('de', 1, 'Eins'), ('en', 2, 'Two');
         insert into _posts_v (id, parent_id, version__status, published_locale, snapshot, created_at) values
            (1, 1, 'published', null, null, '2025-01-01'),
            (2, 1, 'draft', null, null, '2025-01-02'),
            (3, 1, 'published', 'en', null, '2025-01-03'),
            (4, 1, 'draft', null, true, '2025-01-04');
         insert into _posts_v_locales (_locale, _parent_id, version_title)
            select l::_locales, v, 'title' from generate_series(1, 4) v, unnest(array['en', 'de']) l;
         insert into notes (id, title, _status) values (1, 'Note', 'published'), (2, 'Other', 'draft');
         insert into _notes_v (id, parent_id, version_title, version__status) values
            (1, 1, 'Note', 'published');
         insert into site (id, _status) values (1, 'published');
         insert into site_locales (_locale, _parent_id, title) values ('en', 1, 'Site'), ('de', 1, 'Seite');
         insert into _site_v (id, version__status, published_locale, created_at) values
            (1, 'published', 'de', '2025-01-01');
         insert into _site_v_locales (_locale, _parent_id) values ('en', 1), ('de', 1);",
    )
    .await;
    let source = create(&directory, drafts, "localize-status").await;
    assert!(source.contains("PredefinedMigration::LocalizeStatus"));
    let missing = [
        ("_notes_v_locales", "version_summary"),
        ("notes_locales", "summary"),
    ];
    let missing = missing.map(|(name, column)| {
        let table = table(name);
        format!("ALTER TABLE {table} ADD COLUMN \"{column}\" varchar;")
    });
    let next = create(&directory, drafts, "").await;
    assert_eq!(raw_strings(&next)[0].trim(), missing.join("\n"));

    let migrations = calls(PredefinedMigration::LocalizeStatus, None);
    let cms = migrated(drafts(postgres(&url).migrations(migrations)))
        .await
        .unwrap();
    let versions =
        "select _parent_id as id, _locale::text as locale, version__status::text as status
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
            ]
            .concat()
        )
    );
    let ctx = DbContext::default();
    let one = find(&cms, "posts", 1).await;
    assert_eq!(one["_status"], json!({ "en": "published", "de": "draft" }));
    assert_eq!(
        find(&cms, "posts", 2).await["_status"],
        json!({ "en": "published" })
    );
    let notes = "select _parent_id as id, _locale::text as locale, _status::text as status
        from notes_locales order by 1, 2 desc";
    assert_eq!(
        json!(rows(&cms, notes).await),
        json!(
            [
                status(1, "published", "published"),
                status(2, "draft", "draft"),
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
    fs::remove_dir_all(directory).unwrap();
}

fn to_version_2(snapshot: &mut Snapshot) {
    snapshot.tables.shift_remove("public.pages_items_locales");
    for (table, column) in [
        ("pages", "owner_id"),
        ("pages_items_tags", "by_id"),
        ("pages_blocks_person", "who_id"),
    ] {
        let table = &mut snapshot.tables[&format!("public.{table}")];
        table.columns.shift_remove(column).unwrap();
        table
            .foreign_keys
            .retain(|_, it| it.columns_from != [column]);
        table
            .indexes
            .retain(|_, it| it.columns[0].expression != column);
    }
    let mut locale =
        snapshot.tables["public.pages_blocks_person_locales"].columns["_locale"].clone();
    locale.name = "locale".into();
    locale.not_null = false;
    let relations = &mut snapshot.tables["public.pages_rels"];
    relations.columns.insert("locale".into(), locale);
}

async fn relationships_of_version_2_move_into_columns() {
    let url = database("relationships").await;
    let directory = directory("relationships");
    let cms = set_up(&directory, pages, &url, to_version_2).await;
    run(
        &cms,
        "insert into people (id, name) values (1, 'One'), (2, 'Two');
         insert into pages (id) values (1);
         insert into pages_items (_order, _parent_id, id, _uuid, label)
            values (1, 1, 10, 'a', 'A'), (2, 1, 20, 'b', 'B');
         insert into pages_items_tags (_order, _parent_id, id, _uuid, name) values (1, 10, 5, 't', 'T');
         insert into pages_blocks_person (_order, _parent_id, _path, id, _uuid)
            values (1, 1, 'layout', 3, 'p');
         insert into pages_blocks_person_locales (_locale, _parent_id, role)
            values ('en', 3, 'Boss'), ('de', 3, 'Chefin');
         insert into pages_blocks_team (_order, _parent_id, _path, id, _uuid)
            values (2, 1, 'layout', 4, 'q');
         insert into pages_rels (\"order\", parent_id, path, locale, people_id) values
            (null, 1, 'owner', null, 1),
            (null, 1, 'items.0.author', 'en', 1),
            (null, 1, 'items.0.author', 'de', 2),
            (null, 1, 'items.0.tags.0.by', null, 2),
            (null, 1, 'layout.0.who', null, 2),
            (1, 1, 'layout.1.who', null, 1),
            (2, 1, 'layout.1.who', null, 2);",
    )
    .await;
    let source = create(&directory, pages, "relationships-v2-v3").await;
    let [script] = raw_strings(&source).try_into().unwrap();
    has_no_changes(&directory, pages).await;
    let up = move |req: Req| {
        let script = script.clone();
        async move { req.execute_script(script).await }
    };
    let migrations = vec![Migration::new("relationships", up, nothing)];
    let cms = migrated(pages(postgres(&url).migrations(migrations)))
        .await
        .unwrap();
    assert_is_page(&find(&cms, "pages", 1).await);
    assert_eq!(rows(&cms, "select id from pages_rels").await.len(), 2);
    assert_eq!(push(&cms).await, Vec::<String>::new());
    fs::remove_dir_all(directory).unwrap();
}

fn blocks_everywhere(db: Postgres) -> Config {
    let content = || {
        blocks("layout").localized().block(
            Block::new("person")
                .field(text("role"))
                .field(relationship("friends", "people").has_many(true)),
        )
    };
    let config = pages(db);
    config
        .collection(
            Collection::new("posts")
                .authorship(false)
                .versions(true)
                .field(relationship("fans", "people").has_many(true))
                .field(content()),
        )
        .global(
            Global::new("site")
                .authorship(false)
                .versions(true)
                .field(content()),
        )
}

async fn blocks_become_json() {
    let url = database("blocks").await;
    let directory = directory("blocks");
    let cms = set_up(&directory, blocks_everywhere, &url, |_| {}).await;
    let ctx = DbContext::default();
    run(
        &cms,
        "insert into people (id, name) values (1, 'One'), (2, 'Two')",
    )
    .await;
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

    let source = create(&directory, blocks_everywhere, "blocks-as-json").await;
    let [before, after] = raw_strings(&source).try_into().unwrap();
    let migrations = calls(PredefinedMigration::BlocksAsJson { before, after }, None);
    let config = |db: Postgres| blocks_everywhere(db.blocks_as_json(true));
    has_no_changes(&directory, config).await;
    let cms = migrated(config(postgres(&url).migrations(migrations)))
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
    fs::remove_dir_all(directory).unwrap();
}

mod in_each_schema {
    use super::cms::in_each_schema;

    #[tokio::test]
    async fn row_ids_keep_every_row() {
        in_each_schema(super::row_ids_keep_every_row).await;
    }

    #[tokio::test]
    async fn row_ids_become_uuids() {
        in_each_schema(super::row_ids_become_uuids).await;
    }

    #[tokio::test]
    async fn sizes_become_variants_and_back() {
        in_each_schema(super::sizes_become_variants_and_back).await;
    }

    #[tokio::test]
    async fn status_becomes_one_per_language() {
        in_each_schema(super::status_becomes_one_per_language).await;
    }

    #[tokio::test]
    async fn relationships_of_version_2_move_into_columns() {
        in_each_schema(super::relationships_of_version_2_move_into_columns).await;
    }

    #[tokio::test]
    async fn blocks_become_json() {
        in_each_schema(super::blocks_become_json).await;
    }
}
