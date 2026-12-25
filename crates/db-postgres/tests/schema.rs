mod common;

use cargohold::{
    Collection, Config, Localization, Value, array,
    db::{Create, DbContext, DeleteOne, Execute, Find},
    document, field, json, point, relationship, select, text,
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
    });
}
