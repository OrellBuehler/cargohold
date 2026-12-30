use cargohold::{
    Block, Cms, Collection, CollectionVersions, Config, DatabaseAdapter, Document, Drafts, Global,
    GlobalVersions, ImageSize, Localization, Req, Result, Start, Upload, array, blocks,
    db::{DbContext, FindOne, Migrate, Migration, PredefinedMigration},
    document, field, json, migrate, relationship, start_with, text,
};

pub async fn command(config: Config) -> Cms {
    start_with(config, Start::Command).await.unwrap()
}

pub fn raw_strings(source: &str) -> Vec<String> {
    let parts = source.split("r#\"").skip(1);
    parts
        .map(|part| part.split("\"#").next().unwrap().into())
        .collect()
}

pub fn calls(up: PredefinedMigration, down: Option<PredefinedMigration>) -> Vec<Migration> {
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

pub async fn migrated(config: Config) -> Result<Cms> {
    let cms = command(config).await;
    migrate(&cms, Migrate::default()).await?;
    Ok(cms)
}

pub async fn find(cms: &Cms, collection: &str, id: i64) -> Document {
    let find = FindOne::new(collection).filter(field("id").equals(id));
    let doc = cms.db.find_one(&DbContext::default(), find).await.unwrap();
    doc.unwrap()
}

pub fn pages(db: impl DatabaseAdapter + 'static) -> Config {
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

pub fn page() -> Document {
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

pub const VERSION_3_ROWS: &str = "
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

pub fn assert_is_page(doc: &Document) {
    for (name, value) in page() {
        assert_eq!(doc[&name], value, "{name}: {}", json!(doc));
    }
}

pub fn media(db: impl DatabaseAdapter + 'static) -> Config {
    Config::new("secret", db).collection(
        Collection::new("media")
            .db_name("me\"dia")
            .authorship(false)
            .versions(true)
            .upload(Upload::default().variants([ImageSize::new("bigCard")])),
    )
}

pub fn drafts(db: impl DatabaseAdapter + 'static) -> Config {
    let localization = Localization::new(["en".into(), "de".into()], "en");
    let per_language = || Drafts::default().localize_status(true);
    Config::new("secret", db)
        .localization(localization)
        .collection(
            Collection::new("posts")
                .authorship(false)
                .versions(CollectionVersions::default().drafts(per_language()))
                .field(text("title").localized())
                .field(text("badge").localized().default_value("New")),
        )
        .collection(
            Collection::new("notes")
                .authorship(false)
                .versions(
                    CollectionVersions::default()
                        .drafts(per_language())
                        .max_per_doc(3),
                )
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

pub fn blocks_everywhere(db: impl DatabaseAdapter + 'static) -> Config {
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
