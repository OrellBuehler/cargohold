use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::fields_relationship::collections::{
    collection1, collection2, filter_false, filter_true, mixed_media, podcast, relation_with_title,
    relation1, relation2, relationship, restricted, updated_externally, versions, video,
};

pub fn config(config: Config) -> Config {
    config
        .collection(relationship::fields_relationship())
        .collection(filter_false::relationship_filter_false())
        .collection(filter_true::relationship_filter_true())
        .collection(relation1::relation1())
        .collection(relation2::relation2())
        .collection(restricted::restricted())
        .collection(relation_with_title::relation_with_title())
        .collection(updated_externally::relationship_updated_externally())
        .collection(collection1::collection1())
        .collection(collection2::collection2())
        .collection(video::video())
        .collection(podcast::podcast())
        .collection(mixed_media::mixed_media())
        .collection(versions::versions())
        .localization(Localization::new(vec!["en".into()], "en").fallback(true))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
