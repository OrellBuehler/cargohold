use cargohold::{
    AdminConfig, AllowedUrl, BeforeChangeArgs, BeforeOperationArgs, Block, Collection,
    CollectionVersions, Config, Dashboard, DashboardLayout, Document, Drafts, Error, FieldAdmin,
    Localization, OperationArgs, PasteUrl, Position, Result, TypescriptConfig, Upload,
    UploadConfig, WidgetInstance, WidgetWidth, blocks, checkbox, date, document, field, group,
    json, number, relationship, select, tabs, text, textarea, unnamed_tab, upload,
};
use http::HeaderMap;

use crate::apps::uploads::collections::{
    admin_thumbnail_function, admin_thumbnail_size, admin_thumbnail_with_search_queries,
    admin_upload_control, admin_upload_file_preview, any_image_type, bulk_uploads,
    bulk_uploads_hook_error, client_upload_temp_file, custom_upload_field, file_mime_type,
    file_preview, no_files_required, relation_to_no_files_required, simple_relationship, upload1,
    upload2,
};

fn relation() -> Collection {
    Collection::new("relation")
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .field(upload("image", "media"))
        .field(upload("versionedImage", "versions"))
        .field(upload("hideFileInputOnCreate", "hide-file-input-on-create"))
        .field(upload("hasManyImage", "media").has_many(true))
        .field(upload("polymorphicUploads", ["uploads-1", "uploads-2"]).has_many(true))
        .field(tabs().tab(unnamed_tab("a").field(blocks("blocks").block(localized_media_block()))))
}

fn localized_media_block() -> Block {
    Block::new("localizedMediaBlock")
        .field(upload("media", "media").localized().required())
        .field(
            relationship("relatedMedia", "media")
                .localized()
                .has_many(true)
                .max_rows(5),
        )
}

fn audio() -> Collection {
    Collection::new("audio")
        .field(
            upload("audio", "media").filter_options(field("mimeType").is_in(json!(["audio/mpeg"]))),
        )
        .versions(false)
}

fn gif_resize() -> Collection {
    Collection::new("gif-resize")
        .upload(
            Upload::new()
                .mime_types(["image/gif"])
                .static_dir("media-gif"),
        )
        .versions(false)
}

fn filename_compound_index() -> Collection {
    Collection::new("filename-compound-index")
        .field(
            text("alt")
                .admin(FieldAdmin::new().description("Alt text to be used for compound index")),
        )
        .upload(
            Upload::new()
                .filename_compound_index(["filename", "alt"])
                .mime_types(["image/*"])
                .static_dir("media"),
        )
        .versions(false)
}

fn no_image_sizes() -> Collection {
    Collection::new("no-image-sizes")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("no-image-sizes"),
        )
        .versions(false)
}

fn object_fit() -> Collection {
    Collection::new("object-fit")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("object-fit"),
        )
        .versions(false)
}

fn with_meta_data() -> Collection {
    Collection::new("with-meta-data")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("with-meta-data"),
        )
        .versions(false)
}

fn without_meta_data() -> Collection {
    Collection::new("without-meta-data")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("without-meta-data"),
        )
        .versions(false)
}

fn with_only_jpeg_meta_data() -> Collection {
    Collection::new("with-only-jpeg-meta-data")
        .upload(Upload::new().static_dir("with-only-jpeg-meta-data"))
        .versions(false)
}

fn crop_only() -> Collection {
    Collection::new("crop-only")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("crop-only"),
        )
        .versions(false)
}

fn focal_only() -> Collection {
    Collection::new("focal-only")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("focal-only"),
        )
        .versions(false)
}

fn image_sizes_only() -> Collection {
    Collection::new("image-sizes-only")
        .upload(Upload::new().static_dir("image-sizes-only"))
        .versions(false)
}

fn focal_no_sizes() -> Collection {
    Collection::new("focal-no-sizes")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("focal-no-sizes"),
        )
        .versions(false)
}

fn media() -> Collection {
    Collection::new("media")
        .field(text("alt"))
        .field(text("localized").localized())
        .upload(Upload::new().static_dir("media").paste_url(false))
        .versions(false)
}

fn allow_list_media() -> Collection {
    Collection::new("allow-list-media")
        .upload(
            Upload::new()
                .paste_url(PasteUrl {
                    allow_list: vec![
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "127.0.0.1".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "localhost".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "[::1]".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "10.0.0.1".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "192.168.1.1".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "172.16.0.1".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "169.254.1.1".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "224.0.0.1".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "0.0.0.0".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                        AllowedUrl {
                            protocol: Some("http".into()),
                            hostname: "255.255.255.255".into(),
                            port: Some("".into()),
                            search: Some("".into()),
                            ..AllowedUrl::default()
                        },
                    ],
                })
                .static_dir("media"),
        )
        .versions(false)
}

fn skip_safe_fetch_media() -> Collection {
    Collection::new("skip-safe-fetch-media")
        .upload(Upload::new().skip_safe_fetch(true).static_dir("media"))
        .versions(false)
}

fn skip_safe_fetch_header_filter() -> Collection {
    Collection::new("skip-safe-fetch-header-filter")
        .upload(
            Upload::new()
                .skip_safe_fetch(true)
                .static_dir("media")
                .external_file_header_filter(
                    skip_safe_fetch_header_filter_external_file_header_filter,
                ),
        )
        .versions(false)
}

// Not ported yet: uploads/config.ts:638
//
// (headers) => headers
fn skip_safe_fetch_header_filter_external_file_header_filter(args: HeaderMap) -> HeaderMap {
    args
}

fn skip_allow_list_safe_fetch_media() -> Collection {
    Collection::new("skip-allow-list-safe-fetch-media")
        .upload(
            Upload::new()
                .skip_safe_fetch(vec![AllowedUrl {
                    protocol: Some("http".into()),
                    hostname: "127.0.0.1".into(),
                    port: Some("".into()),
                    search: Some("".into()),
                    ..AllowedUrl::default()
                }])
                .static_dir("media"),
        )
        .versions(false)
}

fn restrict_file_types() -> Collection {
    Collection::new("restrict-file-types")
        .upload(
            Upload::new()
                .allow_restricted_file_types(false)
                .static_dir("media"),
        )
        .versions(false)
}

fn no_restrict_file_types() -> Collection {
    Collection::new("no-restrict-file-types")
        .upload(
            Upload::new()
                .allow_restricted_file_types(true)
                .static_dir("media"),
        )
        .versions(false)
}

fn no_restrict_file_mime_types() -> Collection {
    Collection::new("no-restrict-file-mime-types")
        .upload(Upload::new().mime_types(["text/html"]).static_dir("media"))
        .versions(false)
}

fn pdf_only() -> Collection {
    Collection::new("pdf-only")
        .upload(
            Upload::new()
                .static_dir("media")
                .mime_types(["application/pdf"]),
        )
        .versions(false)
}

fn restricted_mime_types() -> Collection {
    Collection::new("restricted-mime-types")
        .upload(Upload::new().static_dir("media").mime_types(["image/png"]))
        .versions(false)
}

fn animated_type_media() -> Collection {
    Collection::new("animated-type-media")
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn enlarge() -> Collection {
    Collection::new("enlarge")
        .upload(
            Upload::new()
                .mime_types([
                    "image/png",
                    "image/jpg",
                    "image/jpeg",
                    "image/gif",
                    "image/svg+xml",
                    "audio/mpeg",
                ])
                .static_dir("media/enlarge"),
        )
        .versions(false)
}

fn without_enlarge() -> Collection {
    Collection::new("without-enlarge")
        .upload(Upload::new().static_dir("media/without-enlarge"))
        .versions(false)
}

fn reduce() -> Collection {
    Collection::new("reduce")
        .upload(
            Upload::new()
                .mime_types([
                    "image/png",
                    "image/jpg",
                    "image/jpeg",
                    "image/gif",
                    "image/svg+xml",
                    "audio/mpeg",
                ])
                .static_dir("media/reduce"),
        )
        .versions(false)
}

fn media_trim() -> Collection {
    Collection::new("media-trim")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("media-trim"),
        )
        .versions(false)
}

fn custom_file_name_media() -> Collection {
    Collection::new("custom-file-name-media")
        .upload(
            Upload::new()
                .mime_types(["image/png", "image/jpg", "image/jpeg"])
                .static_dir("custom-file-name-media"),
        )
        .versions(false)
}

fn unstored_media() -> Collection {
    Collection::new("unstored-media")
        .upload(
            Upload::new()
                .static_dir("media")
                .disable_local_storage(true),
        )
        .versions(false)
}

fn externally_served_media() -> Collection {
    Collection::new("externally-served-media")
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn optional_file() -> Collection {
    Collection::new("optional-file")
        .upload(
            Upload::new()
                .files_required_on_create(false)
                .static_dir("optional"),
        )
        .versions(false)
}

fn required_file() -> Collection {
    Collection::new("required-file")
        .upload(
            Upload::new()
                .files_required_on_create(true)
                .static_dir("required"),
        )
        .versions(false)
}

fn versions() -> Collection {
    Collection::new("versions")
        .field(text("title"))
        .upload(
            Upload::new()
                .files_required_on_create(true)
                .static_dir("versions"),
        )
        .versions(CollectionVersions::new().drafts(true))
}

fn media_with_relation_preview() -> Collection {
    Collection::new("media-with-relation-preview")
        .field(text("title"))
        .upload(
            Upload::new()
                .display_preview(true)
                .static_dir("media-with-relation-preview"),
        )
        .versions(false)
}

fn media_without_cache_tags() -> Collection {
    Collection::new("media-without-cache-tags")
        .field(text("title"))
        .upload(Upload::new().cache_tags(false).static_dir("media"))
        .versions(false)
}

fn media_without_relation_preview() -> Collection {
    Collection::new("media-without-relation-preview")
        .field(text("title"))
        .upload(Upload::new().display_preview(false).static_dir("media"))
        .versions(false)
}

fn relation_preview() -> Collection {
    Collection::new("relation-preview")
        .field(upload("imageWithPreview1", "media-with-relation-preview"))
        .field(upload("imageWithPreview2", "media-with-relation-preview").display_preview(true))
        .field(upload("imageWithoutPreview1", "media-with-relation-preview").display_preview(false))
        .field(upload(
            "imageWithoutPreview2",
            "media-without-relation-preview",
        ))
        .field(upload("imageWithPreview3", "media-without-relation-preview").display_preview(true))
        .field(
            upload("imageWithoutPreview3", "media-without-relation-preview").display_preview(false),
        )
        .versions(false)
}

fn hide_file_input_on_create() -> Collection {
    Collection::new("hide-file-input-on-create")
        .upload(
            Upload::new()
                .hide_file_input_on_create(true)
                .hide_remove_file(true)
                .static_dir("uploads"),
        )
        .before_operation(hide_file_input_on_create_before_operation)
        .field(text("title"))
        .versions(false)
}

// Not ported yet: uploads/config.ts:918
//
// ({ req, operation }) => {
//   if (operation !== 'create') {
//     return
//   }
//   const buffer = Buffer.from('This file was generated by a hook', 'utf-8')
//   req.file = {
//     name: `${new Date().toISOString()}.txt`,
//     data: buffer,
//     mimetype: 'text/plain',
//     size: buffer.length,
//   }
// }
fn hide_file_input_on_create_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("uploads/config.ts:918"))
}

fn best_fit() -> Collection {
    Collection::new("best-fit")
        .field(upload("withAdminThumbnail", "admin-thumbnail-function"))
        .field(upload("withinRange", "enlarge"))
        .field(upload("nextSmallestOutOfRange", "focal-only"))
        .field(upload("original", "focal-only"))
        .versions(false)
}

fn list_view_preview() -> Collection {
    Collection::new("list-view-preview")
        .field(text("title"))
        .field(upload("imageUpload", "media-with-relation-preview").display_preview(true))
        .field(relationship(
            "imageRelationship",
            "media-with-relation-preview",
        ))
        .versions(false)
}

fn three_dimensional() -> Collection {
    Collection::new("three-dimensional")
        .upload(
            Upload::new()
                .crop(false)
                .focal_point(false)
                .static_dir("media"),
        )
        .versions(false)
}

fn constructor_options() -> Collection {
    Collection::new("constructor-options")
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn svg_only() -> Collection {
    Collection::new("svg-only")
        .upload(
            Upload::new()
                .mime_types(["image/svg+xml"])
                .static_dir("svg-only"),
        )
        .versions(false)
}

fn media_without_delete_access() -> Collection {
    Collection::new("media-without-delete-access")
        .upload(Upload::new().static_dir("media"))
        .delete_access(|_| false)
        .versions(false)
}

fn media_without_write_access() -> Collection {
    Collection::new("media-without-write-access")
        .create_access(|_| false)
        .update_access(|_| false)
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn media_with_image_size_admin_props() -> Collection {
    Collection::new("media-with-image-size-admin-props")
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn prefix_media() -> Collection {
    Collection::new("prefix-media")
        .field(text("prefix"))
        .upload(Upload::new().static_dir("prefix-media"))
        .versions(false)
}

fn file_access_media() -> Collection {
    Collection::new("file-access-media")
        .read_access(|_| field("visibility").equals("public"))
        .field(text("prefix"))
        .field(text("requestMetadata"))
        .field(text("url").localized())
        .field(select("visibility", ["public", "restricted"]).required())
        .before_change(file_access_media_before_change)
        .upload(Upload::new().static_dir("file-access-media"))
        .versions(true)
}

// Not ported yet: uploads/config.ts:1093
//
// ({ data, req }) => ({
//   ...data,
//   requestMetadata: `${req.method}:${req.headers.get('content-type') ?? ''}:${new URL(req.url!).pathname}`,
// })
fn file_access_media_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("uploads/config.ts:1093"))
}

fn media_with_fields() -> Collection {
    Collection::new("media-with-fields")
        .field(text("title").required())
        .field(textarea("description"))
        .field(text("altText").label("Alt Text"))
        .field(text("caption"))
        .field(text("credit").label("Photo Credit"))
        .field(text("source").label("Source URL"))
        .field(select(
            "category",
            ["Nature", "Architecture", "People", "Abstract", "Technology"],
        ))
        .field(text("tags").has_many(true))
        .field(checkbox("featured").label("Featured Image"))
        .field(text("photographer").admin(FieldAdmin::new().position(Position::Sidebar)))
        .field(select("priority", ["Low", "Medium", "High"]).default_value("Medium"))
        .field(date("shootDate").label("Shoot Date"))
        .field(group("location").field(text("city")).field(text("country")))
        .field(
            group("dimensions")
                .label("Original Dimensions")
                .field(number("widthCm").label("Width (cm)"))
                .field(number("heightCm").label("Height (cm)")),
        )
        .field(
            select(
                "colorProfile",
                ["sRGB", "Adobe RGB", "ProPhoto RGB", "CMYK"],
            )
            .label("Color Profile"),
        )
        .field(select(
            "license",
            [
                "All Rights Reserved",
                "CC BY",
                "CC BY-SA",
                "CC BY-NC",
                "Public Domain",
            ],
        ))
        .field(text("licenseUrl").label("License URL"))
        .field(textarea("notes").label("Internal Notes"))
        .field(number("rating").min(1).max(5))
        .field(
            group("exifData")
                .label("EXIF Data")
                .field(text("camera"))
                .field(text("lens"))
                .field(number("iso").label("ISO"))
                .field(text("aperture"))
                .field(text("shutterSpeed").label("Shutter Speed")),
        )
        .field(checkbox("published").default_value(false))
        .upload(Upload::new().static_dir("media"))
}

// Not ported yet: upload.transformers, uploads/config.ts:1273
pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new().dashboard(Dashboard::new().default_layout(DashboardLayout::Fixed(
                vec![
                    WidgetInstance {
                        widget_slug: "welcome".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                    WidgetInstance {
                        widget_slug: "upload-dropzone".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                    WidgetInstance {
                        widget_slug: "activity".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                    WidgetInstance {
                        widget_slug: "collections".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                ],
            ))),
        )
        .localization(Localization::new(
            vec!["en".into(), "es".into(), "fr".into()],
            "en",
        ))
        .collection(relation())
        .collection(audio())
        .collection(gif_resize())
        .collection(filename_compound_index())
        .collection(no_image_sizes())
        .collection(object_fit())
        .collection(with_meta_data())
        .collection(without_meta_data())
        .collection(with_only_jpeg_meta_data())
        .collection(crop_only())
        .collection(focal_only())
        .collection(image_sizes_only())
        .collection(focal_no_sizes())
        .collection(media())
        .collection(allow_list_media())
        .collection(skip_safe_fetch_media())
        .collection(skip_safe_fetch_header_filter())
        .collection(skip_allow_list_safe_fetch_media())
        .collection(restrict_file_types())
        .collection(no_restrict_file_types())
        .collection(no_restrict_file_mime_types())
        .collection(pdf_only())
        .collection(restricted_mime_types())
        .collection(animated_type_media())
        .collection(enlarge())
        .collection(without_enlarge())
        .collection(reduce())
        .collection(media_trim())
        .collection(custom_file_name_media())
        .collection(unstored_media())
        .collection(externally_served_media())
        .collection(upload1::uploads1())
        .collection(upload2::uploads2())
        .collection(any_image_type::any_image_type_collection())
        .collection(admin_thumbnail_function::admin_thumbnail_function())
        .collection(admin_thumbnail_with_search_queries::admin_thumbnail_with_search_queries())
        .collection(admin_thumbnail_size::admin_thumbnail_size())
        .collection(admin_upload_control::admin_upload_control())
        .collection(admin_upload_file_preview::admin_upload_file_preview_single())
        .collection(admin_upload_file_preview::admin_upload_file_preview_map())
        .collection(file_preview::file_preview_collection())
        .collection(no_files_required::no_files_required())
        .collection(relation_to_no_files_required::relation_to_no_files_required())
        .collection(optional_file())
        .collection(required_file())
        .collection(versions())
        .collection(custom_upload_field::custom_upload_field_collection())
        .collection(media_with_relation_preview())
        .collection(media_without_cache_tags())
        .collection(media_without_relation_preview())
        .collection(relation_preview())
        .collection(hide_file_input_on_create())
        .collection(best_fit())
        .collection(list_view_preview())
        .collection(three_dimensional())
        .collection(constructor_options())
        .collection(bulk_uploads::bulk_uploads_collection())
        .collection(bulk_uploads_hook_error::bulk_uploads_hook_error_collection())
        .collection(client_upload_temp_file::client_upload_temp_file_collection())
        .collection(simple_relationship::simple_relationship_collection())
        .collection(file_mime_type::file_mime_type())
        .collection(svg_only())
        .collection(media_without_delete_access())
        .collection(media_without_write_access())
        .collection(media_with_image_size_admin_props())
        .collection(prefix_media())
        .collection(file_access_media())
        .collection(media_with_fields())
        .upload(
            UploadConfig::new()
                .abort_on_limit(true)
                .limits(document! { "fileSize": 2000000 }),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
