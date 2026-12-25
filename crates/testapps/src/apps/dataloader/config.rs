use cargohold::{
    Collection, Config, Error, FieldHookArgs, FieldHookOutput, Labels, Result, TypescriptConfig,
    relationship, rich_text, text,
};

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title").required())
        .field(relationship("owner", "users").before_change(owner_before_change))
        .versions(false)
}

// Not ported yet: dataloader/config.ts:33
//
// ({ req: { user } }) => user?.id
fn owner_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("dataloader/config.ts:33"))
}

// Not ported yet: rich_text: editor (lexicalEditor), dataloader/config.ts:51
fn relation_a() -> Collection {
    Collection::new("relation-a")
        .field(relationship("relationship", "relation-b"))
        .field(rich_text("richText"))
        .labels(Labels::new("Relation A", "Relation As"))
        .versions(false)
}

// Not ported yet: rich_text: editor (lexicalEditor), dataloader/config.ts:71
fn relation_b() -> Collection {
    Collection::new("relation-b")
        .field(relationship("relationship", "relation-a"))
        .field(rich_text("richText"))
        .labels(Labels::new("Relation B", "Relation Bs"))
        .versions(false)
}

fn shops() -> Collection {
    Collection::new("shops")
        .read_access(|_| true)
        .field(text("name"))
        .field(relationship("items", "items").has_many(true))
        .versions(false)
}

fn items() -> Collection {
    Collection::new("items")
        .read_access(|_| true)
        .field(text("name"))
        .field(relationship("itemTags", "itemTags").has_many(true))
        .versions(false)
}

fn item_tags() -> Collection {
    Collection::new("itemTags")
        .read_access(|_| true)
        .field(text("name"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(posts())
        .collection(relation_a())
        .collection(relation_b())
        .collection(shops())
        .collection(items())
        .collection(item_tags())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
