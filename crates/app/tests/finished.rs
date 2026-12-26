use std::sync::Arc;

use cargohold_app::{generate_types, sanitize};
use cargohold_contracts::{
    Collection, Config, Document, DocumentExt, FieldKind, IdType, Memory, Plugin, PostProcessArgs,
    Relation, SanitizedConfig, SyncFunction, TypescriptConfig, document, join, number,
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

fn options<'a>(config: &'a mut Config, slug: &str) -> &'a mut Document {
    let mut plugins = config.plugins.iter_mut();
    let plugin = plugins.find(|plugin| plugin.slug.as_deref() == Some(slug));
    &mut plugin.unwrap().options
}

#[test]
fn a_plugin_changes_the_options_of_another() {
    let reader = Plugin::new(|mut config: Config| {
        let slug = options(&mut config, "reader").text("collection").unwrap();
        let slug = slug.to_owned();
        config.collection(Collection::new(slug))
    });
    let writer = Plugin::new(|mut config: Config| {
        options(&mut config, "reader").insert("collection".into(), "written".into());
        config
    });
    let config = finish(
        Config::new("secret", Memory)
            .plugin(
                reader
                    .slug("reader")
                    .order(10)
                    .options(document! { "collection": "given" }),
            )
            .plugin(writer.slug("writer").order(1)),
    );
    assert_eq!(config.collections[0].slug, "written");
}

#[derive(Clone)]
struct Slugs(Vec<&'static str>);

#[test]
fn a_plugin_changes_the_typed_options_of_another() {
    let reader = Plugin::new(|config: Config| {
        let Slugs(slugs) = config.plugin_options::<Slugs>().unwrap().clone();
        config.collections(slugs.into_iter().map(Collection::new))
    });
    let writer = Plugin::new(|mut config: Config| {
        config
            .plugin_options_mut::<Slugs>()
            .unwrap()
            .0
            .push("written");
        config
    });
    let config = finish(
        Config::new("secret", Memory)
            .plugin(reader.order(10).typed_options(Slugs(vec!["given"])))
            .plugin(writer.order(1)),
    );
    assert_eq!(config.collections[0].slug, "given");
    assert_eq!(config.collections[1].slug, "written");
}

#[test]
fn types_go_through_the_functions_of_the_app() {
    let prepend = |line: &'static str| {
        SyncFunction::new(move |args: PostProcessArgs| format!("{line}\n{}", args.compiled_types))
    };
    let typescript = TypescriptConfig::new()
        .post_process(vec![prepend("type First = 1"), prepend("type Second = 2")]);
    let config = finish(
        Config::new("secret", Memory)
            .collection(Collection::new("users").auth(true))
            .typescript(typescript),
    );
    let types = generate_types(&Arc::new(config), IdType::Number).unwrap();
    assert!(types.starts_with("type Second = 2\ntype First = 1\n"));
    assert!(types.contains("export interface Config"));
}
