use cargohold::{Collection, GraphqlCollection, text};

use crate::apps::graphql::fields;

pub fn hidden_fields() -> Collection {
    Collection::new("hidden-fields")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .fields(fields::hidden_fields())
        .versions(false)
        .graphql(GraphqlCollection {
            singular_name: Some("HiddenFields".into()),
            ..GraphqlCollection::default()
        })
}

pub fn all_hidden() -> Collection {
    Collection::new("all-hidden")
        .authorship(false)
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("secret").hidden().default_value("internal"))
        .graphql(GraphqlCollection {
            singular_name: Some("AllHidden".into()),
            ..GraphqlCollection::default()
        })
        .timestamps(false)
        .versions(false)
}
