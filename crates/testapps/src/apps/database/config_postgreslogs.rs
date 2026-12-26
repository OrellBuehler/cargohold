use std::env;

use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, CompoundIndex, Config, DbName,
    FieldAdmin, FieldHookArgs, Global, Labels, Localization, SyncFunction, TypescriptConfig, Value,
    array, blocks, checkbox, collapsible, date, field, group, join, js::Js, json, number, point,
    postgres, relationship, rich_text, row, select, tab, tabs, text, unnamed_tab,
};

use crate::apps::database::{collections::write_input, get_config};

fn content() -> Block {
    Block::new("content").field(text("label"))
}

fn row_reference() -> Block {
    Block::new("row-reference")
        .field(text("uuid"))
        .field(number("_order"))
        .field(select("colors", ["red", "blue"]).has_many(true))
}

fn row_id_storage() -> Collection {
    Collection::new("row-id-storage")
        .field(array("items").field(text("label")))
        .field(blocks("layout").block(content()))
        .field(
            array("numericItems")
                .field(number("id"))
                .field(text("label")),
        )
        .field(text("case_parent_uuid").index())
        .field(
            array("caseItems")
                .db_name("row_id_storage_Case")
                .field(text("label"))
                .field(number("_order")),
        )
        .field(blocks("referenceBlocks").block(row_reference()))
        .field(array("indexedItems").field(text("parent_uuid").index()))
}

fn versioned_row_id_storage() -> Collection {
    Collection::new("versioned-row-id-storage")
        .field(array("items").field(text("label")))
        .field(blocks("layout").block(content()))
        .field(
            array("numericItems")
                .field(number("id"))
                .field(text("label")),
        )
        .versions(true)
}

fn no_time_stamps() -> Collection {
    Collection::new("noTimeStamps")
        .field(text("title"))
        .timestamps(false)
        .versions(false)
}

fn categories() -> Collection {
    Collection::new("categories")
        .field(select(
            "_status",
            [("draft", "Draft"), ("published", "Published")],
        ))
        .field(text("title"))
        .field(relationship("simple", "simple"))
        .field(
            tabs().tab(
                tab("hideout").field(
                    tabs()
                        .label("Cameras")
                        .tab(
                            tab("camera1")
                                .field(row().field(relationship("time1Image", "posts").unique())),
                        )
                        .unique(),
                ),
            ),
        )
        .field(join("arrayWithIDs", "posts", "category"))
        .versions(CollectionVersions::new().drafts(true))
}

fn simple() -> Collection {
    Collection::new("simple")
        .authorship(false)
        .field(text("text"))
        .field(number("number"))
        .versions(false)
}

fn draft_with_array() -> Collection {
    Collection::new("draft-with-array")
        .field(
            array("items")
                .field(text("text1"))
                .field(text("text2"))
                .field(text("text3"))
                .field(text("text4"))
                .field(text("text5"))
                .field(text("text6"))
                .field(text("text7"))
                .field(text("text8")),
        )
        .field(
            array("itemsWithDefaults")
                .field(text("text1").default_value("default1"))
                .field(text("text2").default_value("default2"))
                .field(text("text3").default_value("default3"))
                .field(text("text4").default_value("default4"))
                .field(text("text5").default_value("default5"))
                .field(text("text6").default_value("default6"))
                .field(text("text7").default_value("default7"))
                .field(text("text8").default_value("default8")),
        )
        .versions(CollectionVersions::new().drafts(true))
}

fn simple_localized() -> Collection {
    Collection::new("simple-localized")
        .field(text("text").localized())
        .field(number("number"))
        .versions(false)
}

fn categories_custom_id() -> Collection {
    Collection::new("categories-custom-id")
        .field(number("id"))
        .versions(CollectionVersions::new().drafts(true))
}

fn virtual_block() -> Block {
    Block::new("virtual-block")
}

fn block_fourth() -> Block {
    Block::new("block-fourth")
        .field(text("label").localized())
        .field(select("colors", ["red", "blue"]).has_many(true))
        .field(blocks("nested").block(get_config::block_first()))
}

fn block_third() -> Block {
    Block::new("block-third")
        .field(
            blocks("virtualBlocks")
                .block(virtual_block())
                .virtual_field(),
        )
        .field(blocks("nested").block(block_fourth()))
}

fn posts() -> Collection {
    Collection::new("posts")
        .authorship(false)
        .field(text("title").required())
        .field(relationship("category", "categories"))
        .field(join(
            "linkedCategories",
            "categories",
            "hideout.camera1.time1Image",
        ))
        .field(json("categoryID").virtual_path("category.id"))
        .field(text("categoryTitle").virtual_path("category.title"))
        .field(text("categorySimpleText").virtual_path("category.simple.text"))
        .field(relationship("categories", "categories").has_many(true))
        .field(relationship("categoriesCustomID", "categories-custom-id").has_many(true))
        .field(relationship("categoryPoly", ["categories"]))
        .field(relationship("categoryPolyMany", ["categories"]).has_many(true))
        .field(relationship("categoryCustomID", "categories-custom-id"))
        .field(relationship("polymorphicRelations", ["categories", "simple"]).has_many(true))
        .field(
            relationship("localizedPolymorphicRelations", ["categories", "simple"])
                .has_many(true)
                .localized(),
        )
        .field(text("localized").localized())
        .field(text("text"))
        .field(number("number"))
        .field(number("numberDefault").default_value(1))
        .field(number("numbersHasMany").has_many(true))
        .field(date("publishDate"))
        .field(blocks("blocks").block(block_third()))
        .field(
            group("testNestedGroup")
                .field(
                    relationship(
                        "nestedLocalizedPolymorphicRelation",
                        ["categories", "simple"],
                    )
                    .has_many(true)
                    .localized(),
                )
                .field(text("nestedLocalizedText").localized())
                .field(text("nestedText1"))
                .field(text("nestedText2")),
        )
        .field(
            tabs().tab(
                tab("D1")
                    .field(
                        group("D2").field(row().field(collapsible("Collapsible2").field(
                            tabs().tab(unnamed_tab("Tab1").field(group("D3").field(
                                row().field(collapsible("Collapsible2").field(text("D4"))),
                            ))),
                        ))),
                    )
                    .label("Tab1"),
            ),
        )
        .field(
            checkbox("hasTransaction")
                .admin(FieldAdmin::new().read_only(true))
                .before_change(|args: FieldHookArgs| {
                    Some(Value::from(args.req.transaction.is_some()))
                }),
        )
        .field(
            checkbox("throwAfterChange")
                .default_value(false)
                .after_change(get_config::throw_after_change_after_change),
        )
        .field(
            array("arrayWithIDs")
                .field(text("text"))
                .field(text("textLocalized").localized())
                .field(group("details").field(text("title")).localized()),
        )
        .field(
            array("arrayWithIDsLocalized")
                .field(text("text"))
                .localized(),
        )
        .field(blocks("blocksWithIDs").block(get_config::block_first()))
        .field(group("group").field(text("text")))
        .field(tabs().tab(tab("tab").field(text("text"))))
        .before_operation(get_config::posts_before_operation)
        .versions(false)
}

fn error_on_unnamed_fields() -> Collection {
    Collection::new("error-on-unnamed-fields")
        .field(
            tabs().tab(
                unnamed_tab("UnnamedTab")
                    .field(group("groupWithinUnnamedTab").field(text("text").required())),
            ),
        )
        .versions(false)
}

fn default_values() -> Collection {
    Collection::new("default-values")
        .field(text("title"))
        .field(get_config::default_value_field())
        .field(
            array("array")
                .default_value(json!([{}]))
                .field(get_config::default_value_field()),
        )
        .field(
            group("group")
                .default_value(json!({}))
                .field(get_config::default_value_field()),
        )
        .field(
            select(
                "select",
                [
                    ("option0", "Option 0"),
                    ("option1", "Option 1"),
                    ("default", "Default"),
                ],
            )
            .default_value("default"),
        )
        .field(point("point").default_value(json!([10, 20])))
        .field(text("escape").default_value("Thanks, we're excited for you to join us."))
        .versions(false)
}

fn relation_a() -> Collection {
    Collection::new("relation-a")
        .field(text("title"))
        .field(rich_text("richText"))
        .labels(Labels::new("Relation A", "Relation As"))
        .versions(false)
}

fn relation_b() -> Collection {
    Collection::new("relation-b")
        .field(text("title"))
        .field(relationship("relationship", "relation-a"))
        .field(rich_text("richText"))
        .labels(Labels::new("Relation B", "Relation Bs"))
        .versions(false)
}

fn my_block() -> Block {
    Block::new("myBlock")
        .field(relationship("relation5", "relation-a"))
        .field(relationship("relation6", "relation-b").localized())
}

fn pg_migrations() -> Collection {
    Collection::new("pg-migrations")
        .field(relationship("relation1", "relation-a"))
        .field(
            array("myArray")
                .field(relationship("relation2", "relation-b"))
                .field(
                    array("mySubArray").field(relationship("relation3", "relation-b").localized()),
                ),
        )
        .field(group("myGroup").field(relationship("relation4", "relation-b").localized()))
        .field(blocks("myBlocks").block(my_block()))
        .versions(true)
}

fn block_second() -> Block {
    Block::new("block-second")
        .db_name("customBlocks")
        .field(text("text"))
        .field(text("localizedText").localized())
}

fn custom_schema() -> Collection {
    Collection::new("custom-schema")
        .db_name("customs")
        .field(text("text"))
        .field(text("localizedText").localized())
        .field(relationship("relationship", "relation-a").has_many(true))
        .field(
            relationship("localizedRelationship", "relation-a")
                .has_many(true)
                .localized(),
        )
        .field(
            group("metadata")
                .field(select("tags", ["a", "b", "c"]).has_many(true))
                .field(relationship("related", "relation-a").has_many(true))
                .localized(),
        )
        .field(text("localizedTexts").has_many(true).localized())
        .field(number("localizedNumbers").has_many(true).localized())
        .field(
            select("localizedSelect", ["a", "b", "c"])
                .has_many(true)
                .localized(),
        )
        .field(
            select("select", ["a", "b", "c"])
                .db_name(DbName::Function(SyncFunction::new(
                    get_config::select_db_name,
                )))
                .enum_name("selectEnum")
                .has_many(true),
        )
        .field(select("radio", ["a", "b", "c"]).enum_name("radioEnum"))
        .field(
            array("array")
                .db_name("customArrays")
                .field(text("text"))
                .field(text("localizedText").localized()),
        )
        .field(blocks("blocks").block(block_second()))
        .versions(CollectionVersions::new().drafts(true))
}

fn places() -> Collection {
    Collection::new("places")
        .field(text("country"))
        .field(text("city"))
        .versions(false)
}

fn virtual_relations() -> Collection {
    Collection::new("virtual-relations")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("postTitle"))
        .field(text("postTitle").virtual_path("post.title"))
        .field(text("postsTitles").virtual_path("posts.title"))
        .field(text("postCategoriesTitles").virtual_path("post.categories.title"))
        .field(text("postTitleHidden").hidden().virtual_path("post.title"))
        .field(text("postCategoryTitle").virtual_path("post.category.title"))
        .field(json("postCategoryID").virtual_path("post.category.id"))
        .field(number("postCategoryCustomID").virtual_path("post.categoryCustomID.id"))
        .field(json("postID").virtual_path("post.id"))
        .field(text("postLocalized").virtual_path("post.localized"))
        .field(relationship("post", "posts"))
        .field(relationship("posts", "posts").has_many(true))
        .field(relationship("customID", "custom-ids"))
        .field(text("customIDValue").virtual_path("customID.id"))
        .versions(CollectionVersions::new().drafts(true))
}

fn block_with_virtual() -> Block {
    Block::new("blockWithVirtual")
        .field(text("text"))
        .field(text("virtualField").virtual_field())
}

fn fields_persistance() -> Collection {
    Collection::new("fields-persistance")
        .field(text("text").virtual_field())
        .field(
            text("textHooked")
                .after_read(|_| json!("hooked"))
                .virtual_field(),
        )
        .field(array("array").virtual_field())
        .field(row().field(text("textWithinRow").virtual_field()))
        .field(collapsible("Colllapsible").field(text("textWithinCollapsible").virtual_field()))
        .field(tabs().tab(unnamed_tab("tab").field(text("textWithinTabs").virtual_field())))
        .field(blocks("blockWithVirtual").block(block_with_virtual()))
        .versions(false)
}

fn custom_ids() -> Collection {
    Collection::new("custom-ids")
        .field(
            text("id")
                .admin(FieldAdmin::new().read_only(true))
                .before_change(get_config::id_before_change),
        )
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn custom_id_with_uuid() -> Collection {
    Collection::new("custom-id-with-uuid")
        .field(text("id").required())
        .field(text("_uuid"))
}

fn fake_custom_ids() -> Collection {
    Collection::new("fake-custom-ids")
        .field(text("title"))
        .field(group("group").field(text("id")))
        .field(tabs().tab(tab("myTab").field(text("id"))))
        .versions(false)
}

fn relationships_migration() -> Collection {
    Collection::new("relationships-migration")
        .field(relationship("relationship", "default-values"))
        .field(relationship("relationship_2", ["default-values"]))
        .versions(true)
}

fn compound_indexes() -> Collection {
    Collection::new("compound-indexes")
        .field(text("one"))
        .field(text("two"))
        .field(text("three"))
        .field(group("group").field(text("four")))
        .index(CompoundIndex::new().fields(["one", "two"]).unique(true))
        .index(
            CompoundIndex::new()
                .fields(["three", "group.four"])
                .unique(true),
        )
        .versions(false)
}

fn aliases() -> Collection {
    Collection::new("aliases")
        .field(
            array("thisIsALongFieldNameThatCanCauseAPostgresErrorEvenThoughWeSetAShorterDBName")
                .db_name("shortname")
                .field(
                    array("nestedArray")
                        .db_name("short_nested_1")
                        .field(text("text")),
                ),
        )
        .versions(false)
}

fn cta() -> Block {
    Block::new("cta").field(text("text"))
}

fn blocks_docs() -> Collection {
    Collection::new("blocks-docs")
        .field(blocks("testBlocksLocalized").block(cta()).localized())
        .field(blocks("testBlocks").block(cta()))
        .versions(false)
}

fn unique_fields() -> Collection {
    Collection::new("unique-fields")
        .field(text("slugField").unique())
        .versions(false)
}

fn select_has_many() -> Collection {
    Collection::new("select-has-many")
        .field(
            array("rows")
                .field(select("colors", ["red", "green", "blue"]).has_many(true))
                .field(
                    array("children")
                        .field(number("id"))
                        .field(text("label").localized())
                        .field(select("colors", ["red", "blue"]).has_many(true)),
                ),
        )
        .field(select("roles", ["user", "admin", "editor"]).has_many(true))
        .field(select("food", ["apple", "bananabread", "banana"]).has_many(true))
        .versions(false)
}

fn reserved_field_names() -> Collection {
    Collection::new("reserved-field-names")
        .field(array("locales").field(text("value")))
        .field(array("numbers").field(number("drawPosition")))
        .field(array("texts").field(text("value")))
        .field(array("rels").field(text("value")))
        .versions(false)
}

fn reserved_field_name_clashes() -> Collection {
    Collection::new("reserved-field-name-clashes")
        .field(array("localizedScores").field(number("values").has_many(true).localized()))
        .field(array("numbers").field(number("drawPosition")))
        .field(array("numbersField").field(text("label")))
        .field(number("scores").has_many(true))
        .versions(CollectionVersions::new().drafts(true))
}

fn virtual_linked_tenants() -> Collection {
    Collection::new("virtual-linked-tenants")
        .field(text("slug").required())
        .versions(false)
}

fn virtual_linked_roles() -> Collection {
    Collection::new("virtual-linked-roles")
        .read_access(|_| field("tenantSlug").exists(true))
        .field(relationship("project", "virtual-linked-projects").required())
        .field(relationship("tenant", "virtual-linked-tenants").required())
        .field(text("tenantSlug").virtual_path("tenant.slug"))
        .versions(false)
}

fn virtual_linked_projects() -> Collection {
    Collection::new("virtual-linked-projects")
        .read_access(|_| true)
        .field(join("roles", "virtual-linked-roles", "project"))
        .versions(false)
}

fn row_id_storage_global() -> Global {
    Global::new("row-id-storage-global")
        .field(array("items").field(text("label")))
        .field(blocks("layout").block(content()))
        .field(
            array("numericItems")
                .field(number("id"))
                .field(text("label")),
        )
}

fn versioned_row_id_global() -> Global {
    Global::new("versioned-row-id-global")
        .field(array("items").field(text("label")))
        .field(blocks("layout").block(content()))
        .field(
            array("numericItems")
                .field(number("id"))
                .field(text("label")),
        )
        .versions(true)
}

fn header() -> Global {
    Global::new("header")
        .field(
            array("itemsLvl1")
                .db_name("header_items_lvl1")
                .field(text("label"))
                .field(
                    array("itemsLvl2")
                        .db_name("header_items_lvl2")
                        .field(text("label"))
                        .field(
                            array("itemsLvl3")
                                .db_name("header_items_lvl3")
                                .field(text("label"))
                                .field(
                                    array("itemsLvl4")
                                        .db_name("header_items_lvl4")
                                        .field(text("label")),
                                ),
                        ),
                ),
        )
        .versions(false)
}

fn global() -> Global {
    Global::new("global")
        .db_name("customGlobal")
        .field(select("choices", ["a", "b"]).has_many(true).localized())
        .field(blocks("layout").block(get_config::block_first()))
        .field(text("text"))
        .versions(true)
}

fn global_2() -> Global {
    Global::new("global-2").field(text("text")).versions(false)
}

fn global_3() -> Global {
    Global::new("global-3").field(text("text")).versions(false)
}

fn virtual_relation_global() -> Global {
    Global::new("virtual-relation-global")
        .field(text("postTitle").virtual_path("post.title"))
        .field(relationship("post", "posts"))
        .versions(false)
}

// Not ported yet: db, database/config.postgreslogs.ts:14
pub fn config(config: Config) -> Config {
    config
        .collection(row_id_storage())
        .collection(versioned_row_id_storage())
        .collection(write_input::write_input())
        .collection(no_time_stamps())
        .collection(categories())
        .collection(simple())
        .collection(draft_with_array())
        .collection(simple_localized())
        .collection(categories_custom_id())
        .collection(posts())
        .collection(error_on_unnamed_fields())
        .collection(default_values())
        .collection(relation_a())
        .collection(relation_b())
        .collection(pg_migrations())
        .collection(custom_schema())
        .collection(places())
        .collection(virtual_relations())
        .collection(fields_persistance())
        .collection(custom_ids())
        .collection(custom_id_with_uuid())
        .collection(fake_custom_ids())
        .collection(relationships_migration())
        .collection(compound_indexes())
        .collection(aliases())
        .collection(blocks_docs())
        .collection(unique_fields())
        .collection(select_has_many())
        .collection(reserved_field_names())
        .collection(reserved_field_name_clashes())
        .collection(virtual_linked_tenants())
        .collection(virtual_linked_roles())
        .collection(virtual_linked_projects())
        .global(row_id_storage_global())
        .global(versioned_row_id_global())
        .global(header())
        .global(global())
        .global(global_2())
        .global(global_3())
        .global(virtual_relation_global())
        .localization(Localization::new(
            vec!["en".into(), "es".into(), "uk".into()],
            "en",
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .db(postgres(
            env::var("POSTGRES_URL")
                .ok()
                .truthy_or(env::var("DATABASE_URL").ok())
                .truthy_or("postgres://payload:payload@localhost:5433/payload")
                .to_text(),
        ))
}
