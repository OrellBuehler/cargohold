use cargohold::{
    AdminConfig, CloudCollection, CloudStorage, Config, Global, Label, LocaleConfig, Localization,
    TypescriptConfig, text,
};

use crate::apps::versions::{
    collections::{
        autosave, autosave_with_draft_button, autosave_with_draft_validate,
        autosave_with_multi_select, autosave_with_virtual, custom_ids, diff, disable_publish,
        drafts, drafts_no_read_versions, drafts_with_change_hook, drafts_with_custom_unpublish,
        drafts_with_max, drafts_with_upload, drafts_with_upload_cloud_storage,
        drafts_with_validate, error_on_unpublish, localized, media, media2, nested_array_select,
        point_versions, posts, restore_access as collections_restore_access,
        restore_access_localized, secondary_admin_users, text, users, versions, versions_disabled,
    },
    globals::{
        autosave as globals_autosave,
        autosave_with_draft_button as globals_autosave_with_draft_button,
        autosave_without_localization, disable_publish as globals_disable_publish, draft,
        draft_unlimited, draft_with_max, localized_global, max_versions, restore_access,
        simple_draft, versions_disabled as globals_versions_disabled,
    },
    mock_cloud_storage::MockCloudStorage,
};

fn restore_access_no_versions_global() -> Global {
    Global::new("restore-access-no-versions-global")
        .read_versions_access(restore_access::restore_access_global_read_versions_access)
        .update_access(restore_access::restore_access_global_update_access)
        .field(text("title").required())
}

pub fn config(config: Config) -> Config {
    let cloud = CloudCollection::new().adapter(MockCloudStorage);
    let cloud = CloudStorage::new().collection("draft-with-upload-cloud-storage", cloud);
    config
        .plugin(cloud.plugin())
        .admin(AdminConfig::new().date_format("MMMM do yyyy, h:mm:ss a"))
        .collection(disable_publish::disable_publish())
        .collection(posts::posts())
        .collection(autosave::autosave_posts())
        .collection(autosave_with_draft_button::autosave_with_draft_button_posts())
        .collection(autosave_with_virtual::autosave_with_virtual())
        .collection(autosave_with_multi_select::autosave_with_multi_select_posts())
        .collection(nested_array_select::nested_array_select())
        .collection(autosave_with_draft_validate::autosave_with_draft_validate())
        .collection(drafts::draft_posts())
        .collection(drafts_no_read_versions::drafts_no_read_versions())
        .collection(drafts_with_max::draft_with_max_posts())
        .collection(drafts_with_change_hook::draft_with_change_hook_posts())
        .collection(drafts_with_custom_unpublish::drafts_with_custom_unpublish())
        .collection(drafts_with_validate::drafts_with_validate())
        .collection(error_on_unpublish::error_on_unpublish())
        .collection(localized::localized_posts())
        .collection(versions::version_posts())
        .collection(custom_ids::custom_ids())
        .collection(diff::diff())
        .collection(text::text_collection())
        .collection(point_versions::point_versions())
        .collection(drafts_with_upload::drafts_with_upload())
        .collection(drafts_with_upload_cloud_storage::drafts_with_upload_cloud_storage())
        .collection(media::media())
        .collection(media2::media2())
        .collection(collections_restore_access::restore_access())
        .collection(restore_access_localized::restore_access_localized())
        .collection(users::users())
        .collection(secondary_admin_users::secondary_admin_users())
        .collection(versions_disabled::versions_disabled_collection())
        .global(globals_autosave::autosave_global())
        .global(autosave_without_localization::autosave_without_localization())
        .global(globals_autosave_with_draft_button::autosave_with_draft_button_global())
        .global(draft::draft_global())
        .global(draft_with_max::draft_with_max_global())
        .global(globals_disable_publish::disable_publish_global())
        .global(localized_global::localized_global())
        .global(max_versions::max_versions())
        .global(draft_unlimited::draft_unlimited_global())
        .global(simple_draft::simple_draft_global())
        .global(restore_access::restore_access_global())
        .global(restore_access_no_versions_global())
        .global(globals_versions_disabled::versions_disabled_global())
        .index_sortable_fields(true)
        .localization(Localization::new(
            vec![
                LocaleConfig::new("en", "English"),
                LocaleConfig::new(
                    "es",
                    Label::languages([("de", "Spanisch"), ("en", "Spanish"), ("es", "Español")]),
                ),
                LocaleConfig::new(
                    "de",
                    Label::languages([("de", "Deutsch"), ("en", "German"), ("es", "Alemán")]),
                ),
            ],
            "en",
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
