use std::env;

use cargohold::{
    AdminConfig, BaseAccess, Block, Collection, CollectionAccess, CollectionAdmin,
    CollectionVersions, Config, Global, GlobalAdmin, Labels, TypescriptConfig, Where, array,
    checkbox, collapsible, document, field, group, join, js::Js, json, number, postgres,
    relationship, row, select, text, textarea,
};

use crate::apps::access_control::{
    collections::{
        auth, blocks_field_access, differentiated_trash, disabled, hooks, owned_documents,
        read_restricted, regression_1, regression_2, restricted_trash, rich_text,
    },
    get_config,
};

fn titleblock() -> Block {
    Block::new("titleblock")
        .field(text("title"))
        .field(text("privateTitle").read_access(|_| false))
}

fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().default_columns(["id", "email"]))
        .admin_access(get_config::users_admin_access)
        .unlock_access(get_config::users_unlock_access)
        .auth(true)
        .field(
            select("roles", ["admin", "user"])
                .create_access(get_config::roles_create_access)
                .read_access(|_| false)
                .update_access(get_config::roles_update_access)
                .default_value(json!(["user"]))
                .has_many(true),
        )
        .versions(false)
}

fn public_users() -> Collection {
    Collection::new("public-users")
        .create_access(|_| true)
        .read_access(|_| true)
        .auth(true)
        .versions(false)
}

fn posts() -> Collection {
    Collection::new("posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(get_config::posts_read_access)
        .update_access(|_| false)
        .field(text("title"))
        .field(text("title2"))
        .field(
            text("restrictedField")
                .read_access(|_| false)
                .update_access(|_| false),
        )
        .field(
            group("group").field(
                text("restrictedGroupText")
                    .create_access(|_| false)
                    .read_access(|_| false)
                    .update_access(|_| false),
            ),
        )
        .field(
            row().field(
                text("restrictedRowText")
                    .create_access(|_| false)
                    .read_access(|_| false)
                    .update_access(|_| false),
            ),
        )
        .field(
            collapsible("Access").field(
                text("restrictedCollapsibleText")
                    .create_access(|_| false)
                    .read_access(|_| false)
                    .update_access(|_| false),
            ),
        )
        .field(join("relatedItems", "relation-restricted", "post"))
        .field(relationship("reference", "post-references"))
        .field(relationship("references", "post-references").has_many(true))
        .field(relationship(
            "polymorphicReference",
            ["post-references", "unrestricted"],
        ))
        .versions(false)
}

fn post_references() -> Collection {
    Collection::new("post-references")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(relationship("post", "posts").has_many(true))
        .field(relationship("singlePost", "posts").has_many(false))
        .field(text("singlePostTitle").virtual_path("singlePost.title"))
        .field(join("joinedPosts", "posts", "reference"))
        .field(join("joinedPostsMany", "posts", "references"))
        .field(join(
            "polymorphicJoinedPosts",
            ["posts", "unrestricted"],
            "reference",
        ))
        .field(join(
            "joinedPostsPolymorphicOn",
            "posts",
            "polymorphicReference",
        ))
        .versions(CollectionVersions::new().drafts(true))
}

fn unrestricted() -> Collection {
    Collection::new("unrestricted")
        .read_access(|_| true)
        .field(text("name"))
        .field(text("hiddenName").hidden())
        .field(text("restrictedName").read_access(|_| false))
        .field(relationship("reference", "post-references"))
        .field(
            group("info")
                .field(text("title"))
                .field(textarea("description")),
        )
        .field(relationship("userRestrictedDocs", "user-restricted-collection").has_many(true))
        .field(relationship(
            "userRestrictedDoc",
            "user-restricted-collection",
        ))
        .field(relationship("fullyRestrictedDocs", "fully-restricted").has_many(true))
        .field(
            relationship("restrictedUserDocs", "can-create-not-update-collection")
                .read_access(|_| false)
                .has_many(true),
        )
        .field(join(
            "restrictedRelatedItems",
            "fully-restricted",
            "unrestrictedDoc",
        ))
        .field(
            relationship("createNotUpdateDocs", "can-create-not-update-collection").has_many(true),
        )
        .versions(false)
}

fn relation_restricted() -> Collection {
    Collection::new("relation-restricted")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("name"))
        .field(number("rank").read_access(|_| false))
        .field(relationship("post", "posts"))
        .field(text("postLabel").virtual_path("post.restrictedField"))
        .field(relationship("unrestrictedDoc", "unrestricted"))
        .versions(false)
}

fn sort_default_restricted() -> Collection {
    Collection::new("sort-default-restricted")
        .read_access(|_| true)
        .default_sort("rank")
        .field(number("rank").read_access(|_| false))
}

fn fully_restricted() -> Collection {
    Collection::new("fully-restricted")
        .create_access(|_| false)
        .delete_access(|_| false)
        .read_access(|_| false)
        .update_access(|_| false)
        .field(text("name"))
        .field(text("hiddenName").hidden())
        .field(text("restrictedName").read_access(|_| false))
        .field(relationship("unrestrictedDoc", "unrestricted"))
        .versions(false)
}

fn read_only_collection() -> Collection {
    Collection::new("read-only-collection")
        .create_access(|_| false)
        .delete_access(|_| false)
        .read_access(|_| true)
        .update_access(|_| false)
        .field(text("name"))
        .versions(false)
}

fn user_restricted_collection() -> Collection {
    Collection::new("user-restricted-collection")
        .create_access(|_| true)
        .delete_access(|_| false)
        .read_access(get_config::user_restricted_collection_read_access)
        .update_access(get_config::user_restricted_collection_update_access)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .versions(false)
}

fn can_create_not_update_collection() -> Collection {
    Collection::new("can-create-not-update-collection")
        .create_access(|_| true)
        .delete_access(|_| false)
        .read_access(|_| true)
        .update_access(|_| false)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .field(text("hiddenName").hidden())
        .versions(false)
}

fn restricted_versions() -> Collection {
    Collection::new("restricted-versions")
        .read_access(get_config::restricted_versions_read_access)
        .read_versions_access(get_config::restricted_versions_read_versions_access)
        .field(text("name"))
        .field(checkbox("hidden").hidden())
        .versions(true)
}

fn restricted_versions_admin_panel() -> Collection {
    Collection::new("restricted-versions-admin-panel")
        .read_access(get_config::restricted_versions_admin_panel_read_access)
        .read_versions_access(|_| field("version.hidden").not_equals(true))
        .field(text("name"))
        .field(checkbox("hidden"))
        .versions(true)
}

fn sibling_data() -> Collection {
    Collection::new("sibling-data")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(
            array("array").field(
                row()
                    .field(checkbox("allowPublicReadability").label("Allow Public Readability"))
                    .field(text("text").read_access(get_config::public_readability_access)),
            ),
        )
        .versions(false)
}

fn rely_on_request_headers() -> Collection {
    Collection::new("rely-on-request-headers")
        .create_access(get_config::use_request_headers_access)
        .delete_access(get_config::use_request_headers_access)
        .read_access(get_config::use_request_headers_access)
        .update_access(get_config::use_request_headers_access)
        .field(text("name"))
        .versions(false)
}

fn doc_level_access() -> Collection {
    Collection::new("doc-level-access")
        .delete_access(|_| Where::all_of([field("approvedForRemoval").equals(true)]))
        .field(checkbox("approvedForRemoval").default_value(false))
        .field(
            text("approvedTitle")
                .update_access(get_config::approved_title_update_access)
                .localized(),
        )
        .field(checkbox("lockTitle").default_value(false))
        .before_delete(get_config::doc_level_access_before_delete)
        .labels(Labels::new("Doc Level Access", "Doc Level Access"))
        .versions(false)
}

fn hidden_fields() -> Collection {
    Collection::new("hidden-fields")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(
            group("partiallyHiddenGroup")
                .field(text("name"))
                .field(text("value").hidden()),
        )
        .field(
            array("partiallyHiddenArray")
                .field(text("name"))
                .field(text("value").hidden()),
        )
        .field(checkbox("hidden").hidden())
        .field(
            text("hiddenWithDefault")
                .default_value("default value")
                .hidden(),
        )
        .versions(false)
}

fn hidden_access() -> Collection {
    Collection::new("hidden-access")
        .read_access(get_config::hidden_access_read_access)
        .field(text("title").required())
        .field(checkbox("hidden").hidden())
        .versions(false)
}

fn hidden_access_count() -> Collection {
    Collection::new("hidden-access-count")
        .read_access(get_config::hidden_access_count_read_access)
        .field(text("title").required())
        .field(checkbox("hidden").hidden())
        .versions(false)
}

fn fields_and_top_access() -> Collection {
    Collection::new("fields-and-top-access")
        .read_access(|_| field("secret").equals("will-success-access-read"))
        .read_versions_access(|_| field("version.secret").equals("will-success-access-read"))
        .field(text("secret").read_access(|_| false))
        .versions(CollectionVersions::new().drafts(true))
}

fn inherited_read_versions() -> Collection {
    Collection::new("inherited-read-versions")
        .read_access(get_config::inherited_read_versions_read_access)
        .field(text("secret"))
        .versions(true)
}

fn inherited_read_versions_virtual_related() -> Collection {
    Collection::new("inherited-read-versions-virtual-related")
        .read_access(|_| true)
        .field(text("label"))
}

fn inherited_read_versions_virtual() -> Collection {
    Collection::new("inherited-read-versions-virtual")
        .read_access(|_| field("relatedLabel").equals("allowed"))
        .field(relationship(
            "related",
            "inherited-read-versions-virtual-related",
        ))
        .field(text("relatedLabel").virtual_path("related.label"))
        .versions(true)
}

fn field_restricted_update_based_on_data() -> Collection {
    Collection::new("field-restricted-update-based-on-data")
        .field(text("restricted").update_access(get_config::restricted_update_access))
        .field(checkbox("doesNothing"))
        .field(checkbox("isRestricted"))
        .versions(false)
}

fn where_cache_same() -> Collection {
    Collection::new("where-cache-same")
        .create_access(|_| true)
        .delete_access(get_config::where_cache_same_delete_access)
        .read_access(get_config::where_cache_same_read_access)
        .update_access(get_config::where_cache_same_update_access)
        .field(text("title").required())
        .field(text("userRole").required())
        .versions(false)
}

fn where_cache_unique() -> Collection {
    Collection::new("where-cache-unique")
        .create_access(|_| true)
        .delete_access(get_config::where_cache_unique_delete_access)
        .read_access(get_config::where_cache_unique_read_access)
        .update_access(get_config::where_cache_unique_update_access)
        .field(text("title").required())
        .field(text("readRole").required())
        .field(text("updateRole").required())
        .field(text("deleteRole").required())
        .versions(false)
}

fn async_parent() -> Collection {
    Collection::new("async-parent")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title").required())
        .field(
            group("parentField")
                .read_access(get_config::parent_field_read_access)
                .update_access(get_config::parent_field_update_access)
                .field(text("childField1"))
                .field(textarea("childField2"))
                .field(
                    group("nestedGroup")
                        .field(text("deepChild1"))
                        .field(number("deepChild2")),
                ),
        )
        .versions(false)
}

fn access_relation_parent() -> Collection {
    Collection::new("access-relation-parent")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(get_config::access_relation_parent_read_access)
        .update_access(|_| true)
        .field(text("title"))
        .field(text("status"))
        .field(relationship("child", "access-relation-child"))
}

fn access_relation_child() -> Collection {
    Collection::new("access-relation-child")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(get_config::access_relation_child_read_access)
        .update_access(|_| true)
        .field(text("name"))
        .field(group("nested").field(checkbox("isActive").default_value(true)))
}

fn self_referential() -> Collection {
    Collection::new("self-referential")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(get_config::self_referential_read_access)
        .update_access(|_| true)
        .field(text("label"))
        .field(checkbox("isPublic").default_value(false))
        .field(relationship("parent", "self-referential"))
}

fn inherited_read_versions_global() -> Global {
    Global::new("inherited-read-versions-global")
        .read_access(get_config::inherited_read_versions_global_read_access)
        .field(checkbox("visible"))
        .versions(true)
}

fn inherited_read_versions_virtual_global() -> Global {
    Global::new("inherited-read-versions-virtual-global")
        .read_access(|_| field("relatedLabel").equals("allowed"))
        .update_access(|_| true)
        .field(relationship(
            "related",
            "inherited-read-versions-virtual-related",
        ))
        .field(text("relatedLabel").virtual_path("related.label"))
        .versions(true)
}

fn settings() -> Global {
    Global::new("settings")
        .read_access(|_| true)
        .read_versions_access(|_| true)
        .admin(
            GlobalAdmin::new()
                .components(document! { "edit": { "SaveButton": "/TestButton.js#TestButton" } }),
        )
        .field(relationship("post", "posts"))
        .field(text("postTitle").virtual_path("post.title"))
        .field(checkbox("test").label("Allow access to test global"))
        .field(text("secret").read_access(|_| false))
        .versions(true)
}

fn test() -> Global {
    Global::new("test")
        .read_access(get_config::test_read_access)
        .versions(false)
}

fn read_only_global() -> Global {
    Global::new("read-only-global")
        .read_access(|_| true)
        .update_access(|_| false)
        .field(text("name"))
        .versions(false)
}

fn user_restricted_global() -> Global {
    Global::new("user-restricted-global")
        .read_access(|_| true)
        .update_access(get_config::user_restricted_global_update_access)
        .field(text("name"))
        .versions(false)
}

fn read_not_update_global() -> Global {
    Global::new("read-not-update-global")
        .read_access(|_| true)
        .update_access(|_| false)
        .field(text("name"))
        .versions(false)
}

// Not ported yet: db, access-control/config.postgreslogs.ts:14
pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .auto_login(false)
                .auto_login(false)
                .components(document! {
                    "views": {
                        "dashboard": { "Component": "./CustomDashboard.js#default", "path": "/" },
                    },
                })
                .user("users"),
        )
        .base_access(
            BaseAccess::new()
                .collections(CollectionAccess::default().read_versions(get_config::read_versions)),
        )
        .block(titleblock())
        .collection(users())
        .collection(public_users())
        .collection(posts())
        .collection(post_references())
        .collection(unrestricted())
        .collection(relation_restricted())
        .collection(sort_default_restricted())
        .collection(fully_restricted())
        .collection(read_only_collection())
        .collection(user_restricted_collection())
        .collection(can_create_not_update_collection())
        .collection(restricted_versions())
        .collection(restricted_versions_admin_panel())
        .collection(sibling_data())
        .collection(rely_on_request_headers())
        .collection(doc_level_access())
        .collection(hidden_fields())
        .collection(hidden_access())
        .collection(hidden_access_count())
        .collection(fields_and_top_access())
        .collection(inherited_read_versions())
        .collection(inherited_read_versions_virtual_related())
        .collection(inherited_read_versions_virtual())
        .collection(blocks_field_access::blocks_field_access())
        .collection(disabled::disabled())
        .collection(rich_text::rich_text_collection())
        .collection(regression_1::regression1())
        .collection(regression_2::regression2())
        .collection(hooks::hooks())
        .collection(auth::auth())
        .collection(owned_documents::owned_documents())
        .collection(read_restricted::read_restricted())
        .collection(differentiated_trash::differentiated_trash())
        .collection(restricted_trash::restricted_trash())
        .collection(field_restricted_update_based_on_data())
        .collection(where_cache_same())
        .collection(where_cache_unique())
        .collection(async_parent())
        .collection(access_relation_parent())
        .collection(access_relation_child())
        .collection(self_referential())
        .global(inherited_read_versions_global())
        .global(inherited_read_versions_virtual_global())
        .global(settings())
        .global(test())
        .global(read_only_global())
        .global(user_restricted_global())
        .global(read_not_update_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .db(postgres(
            env::var("POSTGRES_URL")
                .ok()
                .truthy_or(env::var("DATABASE_URL").ok())
                .truthy_or("postgres://payload:payload@localhost:5433/payload")
                .to_text(),
        ))
}
