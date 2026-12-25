use cargohold::{
    Access, AccessArgs, Block, Collection, CollectionAdmin, CollectionVersions, Config, Error,
    FieldAdmin, Localization, Position, Result, TypescriptConfig, array, blocks, checkbox, field,
    join, number, point, radio, relationship, select, tab, tabs, text,
};

// Not ported yet: relationships/config.ts:28
//
// ({ req: { user } }) => Boolean(user)
fn default_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("relationships/config.ts:28"))
}

fn relation() -> Collection {
    Collection::new("relation")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(
            checkbox("disableRelation")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .required(),
        )
        .versions(false)
}

fn posts() -> Collection {
    Collection::new("posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(text("description"))
        .field(number("number"))
        .field(relationship("relationField", "relation"))
        .field(blocks("blocks").block(block()))
        .field(relationship("defaultAccessRelation", "strict-access"))
        .field(relationship("chainedRelation", "chained"))
        .field(relationship("maxDepthRelation", "relation").max_depth(0))
        .field(relationship("customIdRelation", "custom-id"))
        .field(relationship("customIdNumberRelation", "custom-id-number"))
        .field(
            relationship("filteredRelation", "relation")
                .filter_options(field("disableRelation").not_equals(true)),
        )
        .versions(false)
}

fn block() -> Block {
    Block::new("block").field(relationship("relationField", "relation"))
}

fn posts_localized() -> Collection {
    Collection::new("postsLocalized")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(relationship("relationField", "relation").localized())
        .field(
            array("localizedDirectors")
                .field(relationship("director", "directors"))
                .localized(),
        )
        .versions(false)
}

fn strict_access() -> Collection {
    Collection::new("strict-access")
        .create_access(default_access)
        .delete_access(default_access)
        .read_access(default_access)
        .update_access(default_access)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(
            checkbox("disableRelation")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .required(),
        )
        .versions(false)
}

fn chained() -> Collection {
    Collection::new("chained")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("name"))
        .field(relationship("relation", "chained"))
        .versions(false)
}

fn custom_id() -> Collection {
    Collection::new("custom-id")
        .field(text("id"))
        .field(text("name"))
        .versions(false)
}

fn custom_id_number() -> Collection {
    Collection::new("custom-id-number")
        .field(number("id"))
        .field(text("name"))
        .versions(false)
}

fn screenings() -> Collection {
    Collection::new("screenings")
        .field(text("name"))
        .field(relationship("movie", "movies"))
        .versions(false)
}

fn movies() -> Collection {
    Collection::new("movies")
        .field(text("name"))
        .field(select("select", ["a", "b", "c"]).has_many(true))
        .field(point("location"))
        .field(relationship("director", "directors"))
        .field(
            array("array")
                .field(relationship("director", "directors").has_many(true))
                .field(relationship("polymorphic", ["directors"]))
                .field(text("tags").has_many(true)),
        )
        .versions(CollectionVersions::new().drafts(true))
}

fn directors() -> Collection {
    Collection::new("directors")
        .field(text("name"))
        .field(text("localized").localized())
        .field(relationship("movies", "movies").has_many(true))
        .field(relationship("movie", "movies"))
        .field(relationship("directors", "directors").has_many(true))
        .versions(false)
}

fn transitive_join_songs() -> Collection {
    Collection::new("transitive-join-songs")
        .field(text("name"))
        .field(relationship("albums", "transitive-join-albums").has_many(true))
}

fn transitive_join_albums() -> Collection {
    Collection::new("transitive-join-albums")
        .field(relationship("artist", "transitive-join-artists"))
        .field(join("song", "transitive-join-songs", "albums"))
}

fn transitive_join_artists() -> Collection {
    Collection::new("transitive-join-artists").field(join(
        "album",
        "transitive-join-albums",
        "artist",
    ))
}

fn movie_reviews() -> Collection {
    Collection::new("movieReviews")
        .field(relationship("movieReviewer", "users").required())
        .field(relationship("likes", "users").has_many(true))
        .field(
            radio(
                "visibility",
                [("followers", "followers"), ("public", "public")],
            )
            .required(),
        )
        .versions(false)
}

fn polymorphic_relationships() -> Collection {
    Collection::new("polymorphic-relationships")
        .field(relationship("polymorphic", ["movies"]))
        .field(relationship("polymorphicLocalized", ["movies"]).localized())
        .field(relationship("polymorphicMany", ["movies"]).has_many(true))
        .field(
            relationship("polymorphicManyLocalized", ["movies"])
                .has_many(true)
                .localized(),
        )
        .versions(false)
}

fn tree() -> Collection {
    Collection::new("tree")
        .field(text("text"))
        .field(relationship("parent", "tree"))
        .versions(false)
}

fn pages() -> Collection {
    Collection::new("pages")
        .field(array("menu").field(text("label")))
        .versions(false)
}

fn rels_to_pages() -> Collection {
    Collection::new("rels-to-pages")
        .field(relationship("page", "pages"))
        .versions(false)
}

fn rels_to_pages_and_custom_text_ids() -> Collection {
    Collection::new("rels-to-pages-and-custom-text-ids")
        .field(relationship(
            "rel",
            ["pages", "custom-id", "custom-id-number"],
        ))
        .versions(false)
}

fn object_writes() -> Collection {
    Collection::new("object-writes")
        .field(relationship("one", "movies"))
        .field(relationship("many", "movies").has_many(true))
        .field(relationship("onePoly", ["movies"]))
        .field(relationship("manyPoly", ["movies"]).has_many(true))
        .versions(false)
}

fn deep_nested() -> Collection {
    Collection::new("deep-nested")
        .field(tabs().tab(tab("content").field(blocks("blocks").block(test_block()))))
        .versions(false)
}

fn test_block() -> Block {
    Block::new("testBlock").field(tabs().tab(tab("meta").field(relationship("movie", "movies"))))
}

fn relations() -> Collection {
    Collection::new("relations")
        .field(relationship("item", ["items"]))
        .versions(false)
}

fn items() -> Collection {
    Collection::new("items")
        .field(select("status", ["completed", "failed", "pending"]))
        .field(join("relation", "relations", "item"))
        .versions(false)
}

fn blocks_collection() -> Collection {
    Collection::new("blocks")
        .field(blocks("blocks").block(some()))
        .versions(false)
}

fn some() -> Block {
    Block::new("some")
        .field(relationship("director", "directors"))
        .field(
            relationship("directors", "directors")
                .has_many(true)
                .localized(),
        )
}

pub fn config(config: Config) -> Config {
    config
        .collection(posts())
        .collection(posts_localized())
        .collection(relation())
        .collection(strict_access())
        .collection(chained())
        .collection(custom_id())
        .collection(custom_id_number())
        .collection(screenings())
        .collection(movies())
        .collection(directors())
        .collection(transitive_join_songs())
        .collection(transitive_join_albums())
        .collection(transitive_join_artists())
        .collection(movie_reviews())
        .collection(polymorphic_relationships())
        .collection(tree())
        .collection(pages())
        .collection(rels_to_pages())
        .collection(rels_to_pages_and_custom_text_ids())
        .collection(object_writes())
        .collection(deep_nested())
        .collection(relations())
        .collection(items())
        .collection(blocks_collection())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
