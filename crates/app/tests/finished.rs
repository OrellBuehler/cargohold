use cargohold_app::sanitize;
use cargohold_contracts::{
    Collection, Config, FieldKind, IdType, Memory, Plugin, Relation, SanitizedConfig, join, number,
    relationship, text,
};

fn finish(config: Config) -> SanitizedConfig {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(sanitize(config)).unwrap().0
}

fn names<'a>(config: &'a SanitizedConfig, slug: &str) -> Vec<&'a str> {
    let collection = config.collections.iter().find(|one| one.slug == slug);
    let fields = &collection.unwrap().flattened_fields;
    fields.iter().filter_map(|field| field.name()).collect()
}

#[test]
fn collections_get_their_defaults() {
    let config = finish(
        Config::new("secret", Memory)
            .collection(Collection::new("posts").field(text("title")))
            .collection(
                Collection::new("events")
                    .authorship(false)
                    .timestamps(false)
                    .versions(false)
                    .field(number("id")),
            )
            .plugin(Plugin::new(|config: Config| {
                config.collection(Collection::new("users").auth(true))
            })),
    );
    assert_eq!(config.admin.user.as_deref(), Some("users"));
    assert_eq!(
        names(&config, "posts"),
        ["title", "createdBy", "updatedBy", "updatedAt", "createdAt"]
    );
    assert_eq!(names(&config, "events"), ["id"]);
    assert!(names(&config, "users").contains(&"resetPasswordToken"));
    let id_type = |slug: &str| config.collection(slug).unwrap().custom_id_type;
    assert_eq!(id_type("events"), Some(IdType::Number));
    assert_eq!(id_type("posts"), None);
}

#[test]
fn plugins_run_in_their_order() {
    let add = |slug: &'static str, order: i64| {
        Plugin::new(move |config: Config| config.collection(Collection::new(slug))).order(order)
    };
    let config = finish(
        Config::new("secret", Memory)
            .plugin(add("third", 5))
            .plugin(add("first", -1))
            .plugin(add("second", 0)),
    );
    let slugs: Vec<_> = config.collections[..3]
        .iter()
        .map(|collection| collection.slug.as_str())
        .collect();
    assert_eq!(slugs, ["first", "second", "third"]);
}

#[test]
fn a_join_takes_over_its_target() {
    let config = finish(
        Config::new("secret", Memory)
            .collection(
                Collection::new("authors").field(join("posts", "posts", "authors").orderable(true)),
            )
            .collection(
                Collection::new("posts").field(relationship("authors", "authors").has_many(true)),
            ),
    );
    let authors = config.collection("authors").unwrap();
    let join = &authors.joins["posts"][0];
    assert_eq!(join.join_path, "posts");
    assert!(matches!(&join.field.kind, FieldKind::Join(kind) if kind.has_many == Some(true)));
    assert_eq!(names(&config, "posts")[0], "_posts_posts_order");
    let target = join.target_field.as_ref().unwrap();
    assert!(target.index && target.relation_to() == Some(&Relation::One("authors".into())));
}
