mod common;

use cargohold::{
    Cms, Collection, Config, Localization, Value, array,
    db::{Create, DbContext, DeleteOne, Execute, Find, FindOne, PushSchema},
    document, field, group, json, point, relationship, select,
    sql::{Column, ColumnDefault, ColumnKind, Index, OnDelete},
    text,
};
use common::{start_app, with_database};

#[test]
fn documents_let_go_of_deleted_ones() {
    with_database("foreign_keys", async |db| {
        let categories = Collection::new("categories")
            .versions(false)
            .field(text("name"));
        let posts = Collection::new("posts")
            .field(point("place").default_value(json!([10, 20.5])))
            .field(relationship("category", "categories"))
            .field(relationship("other", "categories").localized())
            .field(relationship("many", "categories").has_many(true))
            .field(select("tags", ["a"]).has_many(true))
            .field(array("rows").field(relationship("inRow", "categories")));
        let config = Config::new("secret", db)
            .localization(Localization::new(vec!["en".into()], "en"))
            .collection(categories)
            .collection(posts);
        let cms = start_app(config).await.unwrap();
        let ctx = DbContext::default();
        let keys = Execute::new(
            "select conrelid::regclass || ' ' || conname || ' ' || pg_get_constraintdef(oid) as key \
             from pg_constraint where contype = 'f' and conrelid::regclass::text like 'posts%'",
        );
        let keys = cms.db.execute(&ctx, keys).await.unwrap();
        let mut keys: Vec<_> = keys.iter().filter_map(|row| row["key"].as_str()).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "posts posts_category_id_categories_id_fk FOREIGN KEY (category_id) REFERENCES categories(id) ON DELETE SET NULL",
                "posts_locales posts_locales_other_id_categories_id_fk FOREIGN KEY (other_id) REFERENCES categories(id) ON DELETE SET NULL",
                "posts_locales posts_locales_parent_id_fk FOREIGN KEY (_parent_id) REFERENCES posts(id) ON DELETE CASCADE",
                "posts_rels posts_rels_categories_fk FOREIGN KEY (categories_id) REFERENCES categories(id) ON DELETE CASCADE",
                "posts_rels posts_rels_parent_fk FOREIGN KEY (parent_id) REFERENCES posts(id) ON DELETE CASCADE",
                "posts_rels posts_rels_users_fk FOREIGN KEY (users_id) REFERENCES users(id) ON DELETE CASCADE",
                "posts_rows posts_rows_in_row_id_categories_id_fk FOREIGN KEY (in_row_id) REFERENCES categories(id) ON DELETE SET NULL",
                "posts_rows posts_rows_parent_id_fk FOREIGN KEY (_parent_id) REFERENCES posts(id) ON DELETE CASCADE",
                "posts_tags posts_tags_parent_fk FOREIGN KEY (parent_id) REFERENCES posts(id) ON DELETE CASCADE",
            ]
        );

        let category = Create::new("categories", document! { "name": "news" });
        let id = cms.db.create(&ctx, category).await.unwrap()["id"].clone();
        let post = document! {
            "category": id.clone(),
            "other": { "en": id.clone() },
            "many": [id.clone()],
            "rows": [{ "id": "row", "inRow": id.clone() }],
        };
        cms.db
            .create(&ctx, Create::new("posts", post))
            .await
            .unwrap();
        let insert = "insert into posts default values";
        cms.db.execute(&ctx, Execute::new(insert)).await.unwrap();
        let delete = DeleteOne::new("categories").filter(field("id").equals(id));
        cms.db.delete_one(&ctx, delete).await.unwrap();
        let posts = Find::new("posts").sort("id");
        let posts = cms.db.find(&ctx, posts).await.unwrap().docs;
        assert_eq!(posts[0]["category"], Value::Null);
        assert_eq!(posts[0]["rows"][0]["inRow"], Value::Null);
        assert_eq!(posts[0]["many"], json!([]));
        assert_eq!(posts[1]["place"]["coordinates"], json!([10, 20.5]));
        assert_eq!(pushes(&cms).await, NOTHING);
    });
}

#[test]
fn stores_long_names_in_full() {
    with_database("long_names", async |db| {
        let long = "x".repeat(54);
        let long_group = "g".repeat(45);
        let long_select = format!("{}_sel", "x".repeat(48));
        let pages = Collection::new("p")
            .versions(false)
            .field(array(format!("{long}_alpha")).field(text("t")))
            .field(array(format!("{long}_beta")).field(text("t")))
            .field(select(&long_select, ["a", "b"]).has_many(true).index())
            .field(
                group(&long_group)
                    .field(relationship("author", "authors"))
                    .field(relationship("parent", "p")),
            );
        let config = Config::new("secret", db)
            .collection(pages)
            .collection(Collection::new("authors").versions(false));
        let cms = start_app(config).await.unwrap();
        let names = Execute::new(
            "select indexname as name from pg_indexes where schemaname = 'public' \
             union select conname from pg_constraint where contype = 'f'",
        );
        let names = cms.db.execute(&DbContext::default(), names).await.unwrap();
        let names = names.iter().filter_map(|row| row["name"].as_str());
        let is_cut = |name: &&str| {
            !["_idx", "_fk", "_pkey"]
                .iter()
                .any(|end| name.ends_with(end))
        };
        assert_eq!(names.filter(is_cut).collect::<Vec<_>>(), NOTHING);
        assert_eq!(pushes(&cms).await, NOTHING);
    });
}

const NOTHING: [&str; 0] = [];

async fn pushes(cms: &Cms) -> Vec<String> {
    let args = PushSchema::default();
    let pushed = cms.db.push_schema(&DbContext::default(), args).await;
    pushed.unwrap().statements
}

#[test]
fn apps_change_the_tables() {
    with_database("schema_hooks", async |db| {
        let db = db.extension("vector").after_schema_init(|schema| {
            schema
                .add_table("countries")
                .set_column(Column::new("code", ColumnKind::custom("char(2)")).primary_key())
                .set_column(Column::new("name", ColumnKind::Text).not_null())
                .add_check("countries_name", "length(name) > 1");
            schema
                .add_table("visits")
                .set_column(Column::new("country", ColumnKind::custom("char(2)")).primary_key())
                .set_column(Column::new("day", ColumnKind::custom("date")).primary_key());
            schema
                .table_mut("places")?
                .set_column(Column::new("city", ColumnKind::custom("varchar(10)")))
                .set_column(Column::new("embedding", ColumnKind::custom("vector(3)")))
                .set_column(
                    Column::new("visitors", ColumnKind::Integer)
                        .not_null()
                        .default(ColumnDefault::Sql("(1 + 1)".into())),
                )
                .set_column(
                    Column::new("country_code", ColumnKind::custom("char(2)")).references(
                        "countries",
                        "code",
                        OnDelete::Restrict,
                    ),
                )
                .set_column(
                    Column::new("label", ColumnKind::Text)
                        .generated("((city)::text || country::text)"),
                )
                .add_unique("places_city_country", ["city", "country"])
                .add_index(
                    Index::new("places_embedding", ["embedding"])
                        .method("hnsw")
                        .operator_class("vector_cosine_ops"),
                )
                .add_index(
                    Index::new("places_lower_city", ["lower((city)::text)"])
                        .filter("(visitors > 0)"),
                );
            Ok(())
        });
        let config = || {
            let places = Collection::new("places")
                .versions(false)
                .field(text("city"))
                .field(text("country"))
                .field(json("embedding"));
            Config::new("secret", db.clone()).collection(places)
        };
        let cms = start_app(config()).await.unwrap();
        let ctx = DbContext::default();
        let run = async |sql: &str| cms.db.execute(&ctx, Execute::new(sql)).await;
        let place = async |city: &str, country: &str, embedding: Value| {
            let place = document! { "city": city, "country": country, "embedding": embedding };
            cms.db.create(&ctx, Create::new("places", place)).await
        };

        let cat = place("Bern", "ch", json!([1.5, -0.4, 7.25])).await.unwrap();
        assert_eq!(cat["embedding"], json!([1.5, -0.4, 7.25]));
        assert!(cat.get("visitors").is_none());
        place("Bern", "de", json!([-5, 3, 0.5])).await.unwrap();
        place("Basel", "ch", Value::Null).await.unwrap();
        let error = place("Bern", "ch", Value::Null).await.unwrap_err();
        assert_eq!(error.status, 400, "{error:?}");
        assert!(place("Longer than ten", "ch", Value::Null).await.is_err());

        let near = Execute {
            params: vec![json!("[1.4, -0.3, 7]")],
            ..Execute::new(
                "select label, visitors from places where embedding <=> $1::vector < 0.1",
            )
        };
        let near = cms.db.execute(&ctx, near).await.unwrap();
        assert_eq!(near, [document! { "label": "Bernch", "visitors": 2 }]);

        assert!(
            run("insert into countries values ('ch', 'x')")
                .await
                .is_err()
        );
        run("insert into countries values ('ch', 'Schweiz')")
            .await
            .unwrap();
        run("update places set country_code = 'ch'").await.unwrap();
        assert!(run("delete from countries").await.is_err());
        run("insert into visits values ('ch', '2026-01-01'), ('ch', '2026-01-02')")
            .await
            .unwrap();

        assert_eq!(pushes(&cms).await, NOTHING);
    });
}

#[test]
fn stores_vectors() {
    with_database("vectors", async |db| {
        let kinds = ["vector(3)", "halfvec(3)", "sparsevec(3)", "bit(3)"];
        let db = db.extension("vector").after_schema_init(move |schema| {
            let posts = schema.table_mut("posts")?;
            for (index, kind) in kinds.into_iter().enumerate() {
                let kind = ColumnKind::custom(kind);
                posts.set_column(Column::new(format!("vector{index}"), kind));
            }
            Ok(())
        });
        let posts = Collection::new("posts")
            .versions(false)
            .field(json("vector0"))
            .field(json("vector1"))
            .field(json("vector2"))
            .field(json("vector3"));
        let config = Config::new("secret", db).collection(posts);
        let cms = start_app(config).await.unwrap();
        let ctx = DbContext::default();
        let stored = document! {
            "vector0": [1.5, -0.25, 7],
            "vector1": [1.5, -0.25, 7],
            "vector2": "{1:1.5,3:7}/3",
            "vector3": "101",
        };
        for other in [
            document! {
                "vector0": [-5, 3, 0.5],
                "vector1": [-5, 3, 0.5],
                "vector2": "{2:1}/3",
                "vector3": "010",
            },
            stored.clone(),
        ] {
            let args = Create::new("posts", other);
            cms.db.create(&ctx, args).await.unwrap();
        }
        for (name, operator, near) in [
            ("vector0", "<=>", "[1.4,-0.3,7]::vector"),
            ("vector1", "<=>", "[1.4,-0.3,7]::halfvec"),
            ("vector2", "<->", "{1:1,3:7}/3::sparsevec"),
            ("vector3", "<~>", "100::bit(3)"),
        ] {
            let (near, kind) = near.split_once("::").unwrap();
            let nearest = Execute {
                params: vec![near.into()],
                ..Execute::new(format!(
                    "select id from posts order by {name} {operator} $1::{kind} limit 1"
                ))
            };
            let nearest = cms.db.execute(&ctx, nearest).await.unwrap();
            let find = FindOne::new("posts").filter(field("id").equals(nearest[0]["id"].clone()));
            let found = cms.db.find_one(&ctx, find).await.unwrap().unwrap();
            for (key, value) in &stored {
                assert_eq!(&found[key], value, "{name}");
            }
        }
        assert_eq!(pushes(&cms).await, NOTHING);
    });
}
