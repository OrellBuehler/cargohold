use std::env;

use cargohold::{
    AdminConfig, Collection, CollectionAdmin, CollectionSpecific, Config, FieldAdmin,
    FieldComponents, Hierarchy, LocaleConfig, Localization, Operator, Position, Postgres,
    TypescriptConfig, checkbox, document, field, join, json, postgres, relationship,
    sql::{Comparison, Operand, OperatorHandler, Sql, postgres_unaccent},
    text,
};

use crate::apps::joins::collections::{
    access_join_articles, access_join_notes, access_join_parents, categories, categories_versions,
    hidden_posts, operator_handler_joins, posts, self_joins, singular, uploads, versions,
};

fn users() -> Collection {
    Collection::new("users")
        .auth(true)
        .field(join("posts", "posts", "author"))
        .versions(false)
}

fn localized_posts() -> Collection {
    Collection::new("localized-posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").localized())
        .field(relationship("category", "localized-categories").localized())
        .versions(false)
}

fn localized_categories() -> Collection {
    Collection::new("localized-categories")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(join("relatedPosts", "localized-posts", "category").localized())
        .versions(false)
}

fn restricted_categories() -> Collection {
    Collection::new("restricted-categories")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(
            join("restrictedPosts", "posts", "category")
                .filter(field("restrictedField").equals("restricted")),
        )
        .versions(false)
}

fn categories_join_restricted() -> Collection {
    Collection::new("categories-join-restricted")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(join(
            "collectionRestrictedJoin",
            "collection-restricted",
            "category",
        ))
        .versions(false)
}

fn restricted_posts() -> Collection {
    Collection::new("restricted-posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(
            text("restrictedField")
                .read_access(|_| false)
                .update_access(|_| false),
        )
        .field(relationship("category", "restricted-categories"))
        .versions(false)
}

fn collection_restricted() -> Collection {
    Collection::new("collection-restricted")
        .create_access(|_| false)
        .read_access(|_| field("canRead").equals(true))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(checkbox("canRead").default_value(false))
        .field(relationship("category", "categories-join-restricted"))
        .versions(false)
}

fn depth_joins_1() -> Collection {
    Collection::new("depth-joins-1")
        .field(relationship("rel", "depth-joins-2"))
        .field(join("joins", "depth-joins-3", "rel").max_depth(2))
        .versions(false)
}

fn depth_joins_2() -> Collection {
    Collection::new("depth-joins-2")
        .field(join("joins", "depth-joins-1", "rel").max_depth(2))
        .versions(false)
}

fn depth_joins_3() -> Collection {
    Collection::new("depth-joins-3")
        .field(relationship("rel", "depth-joins-1"))
        .versions(false)
}

fn multiple_collections_parents() -> Collection {
    Collection::new("multiple-collections-parents")
        .read_access(|_| true)
        .field(
            join(
                "children",
                ["multiple-collections-1", "multiple-collections-2"],
                "parent",
            )
            .admin(FieldAdmin::new().default_columns(["title", "name", "description"])),
        )
        .versions(false)
}

fn multiple_collections_has_many_parents() -> Collection {
    Collection::new("multiple-collections-has-many-parents")
        .read_access(|_| true)
        .field(join(
            "children",
            ["multiple-collections-1", "multiple-collections-2"],
            "hasManyParents",
        ))
        .versions(false)
}

fn multiple_collections_1() -> Collection {
    Collection::new("multiple-collections-1")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(relationship("parent", "multiple-collections-parents"))
        .field(
            relationship("hasManyParents", "multiple-collections-has-many-parents").has_many(true),
        )
        .field(text("title"))
        .field(text("name"))
        .versions(false)
}

fn multiple_collections_2() -> Collection {
    Collection::new("multiple-collections-2")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(relationship("parent", "multiple-collections-parents"))
        .field(
            relationship("hasManyParents", "multiple-collections-has-many-parents").has_many(true),
        )
        .field(text("title"))
        .field(text("description"))
        .versions(false)
}

fn folders() -> Collection {
    Collection::new("folders")
        .admin(
            CollectionAdmin::new()
                .group("Joins Test")
                .use_as_title("name"),
        )
        .field(text("name"))
        .folders(Hierarchy::new().collection_specific(CollectionSpecific {
            field_name: Some("folderType".into()),
        }))
        .versions(false)
}

fn example_pages() -> Collection {
    Collection::new("example-pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .field(text("title"))
        .field(text("name"))
        .versions(false)
}

fn example_posts() -> Collection {
    Collection::new("example-posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .field(text("title"))
        .field(text("description"))
        .versions(false)
}

fn folder_poly1() -> Collection {
    Collection::new("folderPoly1")
        .field(text("folderPoly1Title"))
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .versions(false)
}

fn folder_poly2() -> Collection {
    Collection::new("folderPoly2")
        .field(text("folderPoly2Title"))
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .versions(false)
}

fn lower(operand: Sql) -> Sql {
    let mut sql = Sql::from("lower(");
    sql.append(operand).push(")");
    sql
}

fn case_insensitive_custom_field(comparison: &Comparison<'_>) -> (Sql, Operand) {
    let (column, value) = (comparison.column.clone(), comparison.value.clone());
    let setting = comparison.field.custom.get("useCaseInsensitiveComparison");
    if setting == Some(&true.into()) {
        (lower(column), Operand::Sql(lower(value.sql())))
    } else {
        (column, value)
    }
}

fn empty_in_availability(comparison: &Comparison<'_>) -> (Sql, Operand) {
    let is_empty = matches!(&comparison.value, Operand::Value(value) if *value == json!([]));
    let value = if is_empty && comparison.field.name.as_deref() == Some("availability") {
        Operand::Value(json!(["available"]))
    } else {
        comparison.value.clone()
    };
    (comparison.column.clone(), value)
}

fn system_id_constraint(comparison: &Comparison<'_>) -> (Sql, Operand) {
    if comparison.field.name.as_deref() == Some("id") {
        let value = Operand::Value("same-value".into());
        (Sql::from("'same-value'"), value)
    } else {
        (comparison.column.clone(), comparison.value.clone())
    }
}

fn database() -> Postgres {
    let case_insensitive = OperatorHandler::transform(
        "case-insensitive-custom-field",
        [Operator::NotEquals],
        case_insensitive_custom_field,
    );
    let empty_in = OperatorHandler::transform(
        "empty-in-availability",
        [Operator::In],
        empty_in_availability,
    );
    let url = env::var("POSTGRES_URL")
        .or_else(|_| env::var("DATABASE_URL"))
        .unwrap_or_else(|_| "postgres://payload:payload@localhost:5433/payload".into());
    postgres(url)
        .extension("unaccent")
        .operator_handler(postgres_unaccent())
        .operator_handler(case_insensitive.field_types(["text"]))
        .operator_handler(empty_in.field_types(["text"]))
        .operator_handler(OperatorHandler::transform(
            "system-id-constraint",
            [Operator::NotEquals],
            system_id_constraint,
        ))
}

pub fn config(config: Config) -> Config {
    config
        .db(database())
        .admin(AdminConfig::new().user("users"))
        .collection(access_join_articles::access_join_articles())
        .collection(access_join_notes::access_join_notes())
        .collection(access_join_parents::access_join_parents())
        .collection(operator_handler_joins::operator_handler_join_articles())
        .collection(operator_handler_joins::operator_handler_join_notes())
        .collection(operator_handler_joins::operator_handler_join_parents())
        .collection(users())
        .collection(posts::posts())
        .collection(categories::categories())
        .collection(hidden_posts::hidden_posts())
        .collection(uploads::uploads())
        .collection(versions::versions())
        .collection(categories_versions::categories_versions())
        .collection(singular::singular())
        .collection(self_joins::self_joins())
        .collection(localized_posts())
        .collection(localized_categories())
        .collection(restricted_categories())
        .collection(categories_join_restricted())
        .collection(restricted_posts())
        .collection(collection_restricted())
        .collection(depth_joins_1())
        .collection(depth_joins_2())
        .collection(depth_joins_3())
        .collection(multiple_collections_parents())
        .collection(multiple_collections_has_many_parents())
        .collection(multiple_collections_1())
        .collection(multiple_collections_2())
        .collection(folders())
        .collection(example_pages())
        .collection(example_posts())
        .collection(folder_poly1())
        .collection(folder_poly2())
        .localization(Localization::new(
            vec![
                LocaleConfig::new("en", "(en)"),
                LocaleConfig::new("es", "(es)"),
            ],
            "en",
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
