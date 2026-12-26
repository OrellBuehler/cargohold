use std::env;

use cargohold::{
    AdminConfig, AdminTimezones, Collection, Config, Document, I18nOptions, Jobs, LocaleConfig,
    Localization, TimezoneOption, TypescriptConfig, Value,
    js::{Assign, Js, Prop, When, entries, list_of},
    languages,
    plugins::import_export::{
        ExportBatchArgs, ExportOptions, Format, ImportBatchArgs, ImportExportCollection,
        ImportExportOptions, ImportOptions, Limit, LimitArgs, VersionStatus, import_export_plugin,
    },
    storage::{S3Storage, s3},
    text,
};

use crate::apps::plugin_import_export::{
    collections::{
        custom_id_pages, media, pages, posts, posts_exports_only, posts_imports_only,
        posts_no_jobs_queue, posts_with_column_map, posts_with_field_hooks, posts_with_hooks,
        posts_with_hooks_jobs, posts_with_limits, posts_with_s3, users,
    },
    hook_spies,
};

fn payload_jobs_overrides(mut collection: Collection) -> Collection {
    collection.admin = collection.admin.group("Jobs").hidden(false);
    collection
}

fn exports_overrides(mut collection: Collection) -> Collection {
    collection.admin = collection.admin.group("System");
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-export".into();
    collection.admin = collection.admin.group("Posts");
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-import".into();
    collection.admin = collection.admin.group("Posts");
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_no_jobs_queue_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-no-jobs-queue-export".into();
    collection.admin = collection.admin.group("Posts No Jobs Queue");
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_with_s3_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-s3-export".into();
    collection.admin = collection.admin.group("S3 Tests");
    collection
}

fn posts_with_s3_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-s3-import".into();
    collection.admin = collection.admin.group("S3 Tests");
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).skip_safe_fetch(true);
    }
    collection
}

fn limit(args: LimitArgs) -> i64 {
    if args.req.user.prop("limit").is_truthy() {
        return args.req.user.prop("limit").to_number() as i64;
    }
    5
}

fn posts_with_limits_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-limits-export".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_with_limits_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-limits-import".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_with_hooks_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-hooks-export".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
        .field(text("batchRef"))
        .field(text("previewLimit"))
        .field(text("draft"))
        .field(text("userCollection"))
        .field(text("userID"))
}

fn posts_with_hooks_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-hooks-import".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
        .field(text("batchRef"))
        .field(text("previewLimit"))
        .field(text("fileData"))
        .field(text("format"))
}

fn posts_with_hooks_jobs_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-hooks-jobs-export".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
        .field(text("batchRef"))
        .field(text("previewLimit"))
        .field(text("draft"))
        .field(text("userCollection"))
        .field(text("userID"))
}

fn posts_with_hooks_jobs_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-hooks-jobs-import".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
        .field(text("batchRef"))
        .field(text("previewLimit"))
        .field(text("fileData"))
        .field(text("format"))
}

fn posts_with_field_hooks_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-field-hooks-export".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn posts_with_field_hooks_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-field-hooks-import".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn before(args: ExportBatchArgs) -> Vec<Document> {
    list_of({
        let mut items = Vec::new();
        for row in &args.data {
            let mut renamed = Document::new();
            for item in entries(row).list().into_iter().flatten() {
                renamed.assign(
                    &posts_with_column_map::export_rename_map()
                        .prop(&item.prop(0).to_text())
                        .defined_or(item.prop(0))
                        .to_text(),
                    item.prop(1),
                );
            }
            items.push(renamed.to_json().unwrap_or_default());
        }
        Value::Array(items)
    })
}

fn posts_with_column_map_export_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-column-map-export".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

fn before_2(args: ImportBatchArgs) -> Vec<Document> {
    list_of({
        let mut items = Vec::new();
        for doc in &args.data {
            let mut renamed = Document::new();
            for item in entries(doc).list().into_iter().flatten() {
                let payload_key = posts_with_column_map::import_rename_map()
                    .prop(&item.prop(0).to_text())
                    .cloned();
                if payload_key.is_truthy() {
                    renamed.assign(&payload_key.to_text(), item.prop(1));
                }
            }
            items.push(renamed.to_json().unwrap_or_default());
        }
        Value::Array(items)
    })
}

fn posts_with_column_map_import_overrides(mut collection: Collection) -> Collection {
    collection.slug = "posts-with-column-map-import".into();
    if let Some(upload) = collection.upload.get_mut() {
        *upload = std::mem::take(upload).static_dir("uploads");
    }
    collection
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().timezones(AdminTimezones {
            supported_timezones: vec![
                TimezoneOption {
                    label: "(UTC-11:00) Midway Island, Samoa".into(),
                    value: "Pacific/Midway".into(),
                },
                TimezoneOption {
                    label: "(UTC-11:00) Niue".into(),
                    value: "Pacific/Niue".into(),
                },
                TimezoneOption {
                    label: "(UTC-10:00) Hawaii".into(),
                    value: "Pacific/Honolulu".into(),
                },
                TimezoneOption {
                    label: "(UTC-10:00) Cook Islands".into(),
                    value: "Pacific/Rarotonga".into(),
                },
                TimezoneOption {
                    label: "(UTC-09:00) Alaska".into(),
                    value: "America/Anchorage".into(),
                },
                TimezoneOption {
                    label: "(UTC-09:00) Gambier Islands".into(),
                    value: "Pacific/Gambier".into(),
                },
                TimezoneOption {
                    label: "(UTC-08:00) Pacific Time (US & Canada)".into(),
                    value: "America/Los_Angeles".into(),
                },
                TimezoneOption {
                    label: "(UTC-08:00) Tijuana, Baja California".into(),
                    value: "America/Tijuana".into(),
                },
                TimezoneOption {
                    label: "(UTC-07:00) Mountain Time (US & Canada)".into(),
                    value: "America/Denver".into(),
                },
                TimezoneOption {
                    label: "(UTC-07:00) Arizona (No DST)".into(),
                    value: "America/Phoenix".into(),
                },
                TimezoneOption {
                    label: "(UTC-06:00) Central Time (US & Canada)".into(),
                    value: "America/Chicago".into(),
                },
                TimezoneOption {
                    label: "(UTC-06:00) Central America".into(),
                    value: "America/Guatemala".into(),
                },
                TimezoneOption {
                    label: "(UTC-05:00) Eastern Time (US & Canada)".into(),
                    value: "America/New_York".into(),
                },
                TimezoneOption {
                    label: "(UTC-05:00) Bogota, Lima, Quito".into(),
                    value: "America/Bogota".into(),
                },
                TimezoneOption {
                    label: "(UTC-04:00) Caracas".into(),
                    value: "America/Caracas".into(),
                },
                TimezoneOption {
                    label: "(UTC-04:00) Santiago".into(),
                    value: "America/Santiago".into(),
                },
                TimezoneOption {
                    label: "(UTC-03:00) Buenos Aires".into(),
                    value: "America/Buenos_Aires".into(),
                },
                TimezoneOption {
                    label: "(UTC-03:00) Brasilia".into(),
                    value: "America/Sao_Paulo".into(),
                },
                TimezoneOption {
                    label: "(UTC-02:00) South Georgia".into(),
                    value: "Atlantic/South_Georgia".into(),
                },
                TimezoneOption {
                    label: "(UTC-01:00) Azores".into(),
                    value: "Atlantic/Azores".into(),
                },
                TimezoneOption {
                    label: "(UTC-01:00) Cape Verde".into(),
                    value: "Atlantic/Cape_Verde".into(),
                },
                TimezoneOption {
                    label: "(UTC+00:00) London (GMT)".into(),
                    value: "Europe/London".into(),
                },
                TimezoneOption {
                    label: "(UTC+01:00) Berlin, Paris".into(),
                    value: "Europe/Berlin".into(),
                },
                TimezoneOption {
                    label: "(UTC+01:00) Lagos".into(),
                    value: "Africa/Lagos".into(),
                },
                TimezoneOption {
                    label: "(UTC+02:00) Athens, Bucharest".into(),
                    value: "Europe/Athens".into(),
                },
                TimezoneOption {
                    label: "(UTC+02:00) Cairo".into(),
                    value: "Africa/Cairo".into(),
                },
                TimezoneOption {
                    label: "(UTC+03:00) Moscow, St. Petersburg".into(),
                    value: "Europe/Moscow".into(),
                },
                TimezoneOption {
                    label: "(UTC+03:00) Riyadh".into(),
                    value: "Asia/Riyadh".into(),
                },
                TimezoneOption {
                    label: "(UTC+04:00) Dubai".into(),
                    value: "Asia/Dubai".into(),
                },
                TimezoneOption {
                    label: "(UTC+04:00) Baku".into(),
                    value: "Asia/Baku".into(),
                },
                TimezoneOption {
                    label: "(UTC+05:00) Islamabad, Karachi".into(),
                    value: "Asia/Karachi".into(),
                },
                TimezoneOption {
                    label: "(UTC+05:00) Tashkent".into(),
                    value: "Asia/Tashkent".into(),
                },
                TimezoneOption {
                    label: "(UTC+05:30) Chennai, Kolkata, Mumbai, New Delhi".into(),
                    value: "Asia/Calcutta".into(),
                },
                TimezoneOption {
                    label: "(UTC+06:00) Dhaka".into(),
                    value: "Asia/Dhaka".into(),
                },
                TimezoneOption {
                    label: "(UTC+06:00) Almaty".into(),
                    value: "Asia/Almaty".into(),
                },
                TimezoneOption {
                    label: "(UTC+07:00) Jakarta".into(),
                    value: "Asia/Jakarta".into(),
                },
                TimezoneOption {
                    label: "(UTC+07:00) Bangkok".into(),
                    value: "Asia/Bangkok".into(),
                },
                TimezoneOption {
                    label: "(UTC+08:00) Beijing, Shanghai".into(),
                    value: "Asia/Shanghai".into(),
                },
                TimezoneOption {
                    label: "(UTC+08:00) Singapore".into(),
                    value: "Asia/Singapore".into(),
                },
                TimezoneOption {
                    label: "(UTC+09:00) Tokyo, Osaka, Sapporo".into(),
                    value: "Asia/Tokyo".into(),
                },
                TimezoneOption {
                    label: "(UTC+09:00) Seoul".into(),
                    value: "Asia/Seoul".into(),
                },
                TimezoneOption {
                    label: "(UTC+10:00) Brisbane".into(),
                    value: "Australia/Brisbane".into(),
                },
                TimezoneOption {
                    label: "(UTC+10:00) Sydney, Melbourne".into(),
                    value: "Australia/Sydney".into(),
                },
                TimezoneOption {
                    label: "(UTC+10:00) Guam, Port Moresby".into(),
                    value: "Pacific/Guam".into(),
                },
                TimezoneOption {
                    label: "(UTC+11:00) New Caledonia".into(),
                    value: "Pacific/Noumea".into(),
                },
                TimezoneOption {
                    label: "(UTC+12:00) Auckland, Wellington".into(),
                    value: "Pacific/Auckland".into(),
                },
                TimezoneOption {
                    label: "(UTC+12:00) Fiji".into(),
                    value: "Pacific/Fiji".into(),
                },
                TimezoneOption {
                    label: "UTC".into(),
                    value: "UTC".into(),
                },
            ],
            ..AdminTimezones::default()
        }))
        .collection(users::users())
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(posts_exports_only::posts_exports_only())
        .collection(posts_imports_only::posts_imports_only())
        .collection(posts_no_jobs_queue::posts_no_jobs_queue())
        .collection(posts_with_limits::posts_with_limits())
        .collection(posts_with_s3::posts_with_s3())
        .collection(posts_with_hooks::posts_with_hooks())
        .collection(posts_with_hooks_jobs::posts_with_hooks_jobs())
        .collection(posts_with_field_hooks::posts_with_field_hooks())
        .collection(posts_with_column_map::posts_with_column_map())
        .collection(media::media())
        .collection(custom_id_pages::custom_id_pages())
        .i18n(I18nOptions {
            fallback_language: "en".into(),
            supported_languages: [languages::en(), languages::es(), languages::he()].into(),
            ..I18nOptions::default()
        })
        .jobs(Jobs::new().jobs_collection_overrides(payload_jobs_overrides))
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("en", "English"),
                    LocaleConfig::new("es", "Spanish"),
                    LocaleConfig::new("de", "German"),
                    LocaleConfig::new("he", "Hebrew").rtl(true),
                ],
                "en",
            )
            .fallback(true),
        )
        .plugin(import_export_plugin(
            ImportExportOptions::new()
                .collections([
                    ImportExportCollection::new("pages")
                        .export(ExportOptions::new().override_collection(exports_overrides))
                        .import(ImportOptions::new().override_collection(exports_overrides)),
                    ImportExportCollection::new("posts")
                        .export(
                            ExportOptions::new()
                                .disable_jobs_queue(true)
                                .override_collection(posts_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .disable_jobs_queue(true)
                                .override_collection(posts_import_overrides),
                        ),
                    ImportExportCollection::new("posts-exports-only")
                        .export(ExportOptions::new().format(Format::Csv))
                        .import(false),
                    ImportExportCollection::new("posts-imports-only")
                        .export(false)
                        .import(
                            ImportOptions::new()
                                .default_version_status(VersionStatus::Draft)
                                .disable_jobs_queue(true),
                        ),
                    ImportExportCollection::new("posts-no-jobs-queue")
                        .export(
                            ExportOptions::new()
                                .disable_jobs_queue(true)
                                .disable_save(true)
                                .format(Format::Csv)
                                .override_collection(posts_no_jobs_queue_export_overrides),
                        )
                        .import(ImportOptions::new().disable_jobs_queue(true)),
                    ImportExportCollection::new("posts-with-s3")
                        .export(
                            ExportOptions::new()
                                .override_collection(posts_with_s3_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .override_collection(posts_with_s3_import_overrides),
                        ),
                    ImportExportCollection::new("posts-with-limits")
                        .export(
                            ExportOptions::new()
                                .disable_jobs_queue(true)
                                .limit(Limit::function(limit))
                                .override_collection(posts_with_limits_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .disable_jobs_queue(true)
                                .limit(5)
                                .override_collection(posts_with_limits_import_overrides),
                        ),
                    ImportExportCollection::new("media"),
                    ImportExportCollection::new("custom-id-pages"),
                    ImportExportCollection::new("posts-with-hooks")
                        .export(
                            ExportOptions::new()
                                .batch_size(2)
                                .disable_jobs_queue(true)
                                .after(hook_spies::export_after_hook)
                                .before(hook_spies::export_before_hook)
                                .override_collection(posts_with_hooks_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .batch_size(2)
                                .disable_jobs_queue(true)
                                .after(hook_spies::import_after_hook)
                                .before(hook_spies::import_before_hook)
                                .override_collection(posts_with_hooks_import_overrides),
                        ),
                    ImportExportCollection::new("posts-with-hooks-jobs")
                        .export(
                            ExportOptions::new()
                                .batch_size(2)
                                .after(hook_spies::export_after_hook)
                                .before(hook_spies::export_before_hook)
                                .override_collection(posts_with_hooks_jobs_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .batch_size(2)
                                .after(hook_spies::import_after_hook)
                                .before(hook_spies::import_before_hook)
                                .override_collection(posts_with_hooks_jobs_import_overrides),
                        ),
                    ImportExportCollection::new("posts-with-field-hooks")
                        .export(
                            ExportOptions::new()
                                .disable_jobs_queue(true)
                                .override_collection(posts_with_field_hooks_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .disable_jobs_queue(true)
                                .override_collection(posts_with_field_hooks_import_overrides),
                        ),
                    ImportExportCollection::new("posts-with-column-map")
                        .export(
                            ExportOptions::new()
                                .disable_jobs_queue(true)
                                .before(before)
                                .override_collection(posts_with_column_map_export_overrides),
                        )
                        .import(
                            ImportOptions::new()
                                .disable_jobs_queue(true)
                                .before(before_2)
                                .override_collection(posts_with_column_map_import_overrides),
                        ),
                ])
                .debug(true),
        ))
        .storage([S3Storage::new(env::var("S3_BUCKET").unwrap_or_default())
            .collection("posts-with-s3-export", true)
            .collection("posts-with-s3-import", true)
            .config(
                s3::S3Config::new()
                    .credentials(s3::Credentials::new(
                        env::var("S3_ACCESS_KEY_ID").unwrap_or_default(),
                        env::var("S3_SECRET_ACCESS_KEY").unwrap_or_default(),
                    ))
                    .when_some(env::var("S3_ENDPOINT").ok(), |options, value| {
                        options.endpoint(value)
                    })
                    .force_path_style(env::var("S3_FORCE_PATH_STYLE").ok().is("true"))
                    .region("us-east-1"),
            )])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
