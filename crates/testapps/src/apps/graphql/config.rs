use cargohold::{
    Collection, Config, FieldHookArgs, Global, GlobalVersions, GraphqlConfig, GraphqlField,
    GraphqlGlobal, GraphqlRuleArgs, GraphqlRuleError, TypescriptConfig, Value, array, blocks,
    js::{Js, Prop},
    relationship, text,
};

use crate::apps::graphql::{blocks::content_block, collections, fields};

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title").label("Title"))
        .field(text("hyphenated-name"))
        .field(
            relationship("relationToSelf", "posts").graphql(GraphqlField {
                complexity: Some(801),
            }),
        )
        .field(blocks("contentBlockField").block(content_block::content_block()))
        .versions(false)
}

fn virtual_fields() -> Collection {
    Collection::new("virtual-fields")
        .field(relationship("post", "posts"))
        .field(text("requiredTitle").required())
        .field(
            text("virtualComputed")
                .after_read(|args: FieldHookArgs| {
                    Some(Value::from(format!(
                        "computed-{}",
                        args.data.prop("requiredTitle").defined_or("").to_text()
                    )))
                })
                .required()
                .virtual_field(),
        )
        .field(
            text("virtualFromRelation")
                .required()
                .virtual_path("post.title"),
        )
        .versions(false)
}

fn hidden_global() -> Global {
    Global::new("hidden-global")
        .read_access(|_| true)
        .update_access(|_| true)
        .fields(fields::hidden_fields())
        .graphql(GraphqlGlobal {
            name: Some("HiddenGlobal".into()),
            ..GraphqlGlobal::default()
        })
        .versions(false)
}

fn all_hidden_global() -> Global {
    Global::new("all-hidden-global")
        .authorship(false)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("secret").hidden().default_value("internal"))
        .graphql(GraphqlGlobal {
            name: Some("AllHiddenGlobal".into()),
            ..GraphqlGlobal::default()
        })
        .versions(false)
}

fn home() -> Global {
    Global::new("home")
        .field(
            array("topPosts")
                .field(relationship("post", "posts").required())
                .field(text("caption"))
                .required(),
        )
        .versions(GlobalVersions::new().drafts(true))
}

fn validation_rules(args: GraphqlRuleArgs) -> Vec<GraphqlRuleError> {
    args.fields
        .iter()
        .filter(|field| matches!(field.name.as_str(), "__schema" | "__type"))
        .map(|field| GraphqlRuleError {
            message:
                "GraphQL introspection is not allowed, but the query contained __schema or __type"
                    .into(),
            position: Some(field.position),
        })
        .collect()
}

pub fn config(config: Config) -> Config {
    config
        .collection(collections::hidden_fields())
        .collection(collections::all_hidden())
        .collection(posts())
        .collection(virtual_fields())
        .global(hidden_global())
        .global(all_hidden_global())
        .global(home())
        .graphql(
            GraphqlConfig::new()
                .max_complexity(800)
                .validation_rules(validation_rules),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
