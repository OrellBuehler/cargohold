use cargohold::{
    AdminConfig, AdminTimezones, Collection, Config, Document, I18nOptions, Jobs, LocaleConfig,
    Localization, SkipSafeFetch, TimezoneOption, Toggle, TypescriptConfig, Value,
    js::{Js, Prop},
    languages,
    plugins::import_export::{
        ExportBatchArgs, ExportOptions, Format, ImportBatchArgs, ImportExportCollection,
        ImportExportOptions, ImportOptions, Limit, LimitArgs, VersionStatus, import_export_plugin,
    },
    text,
};

use crate::apps::{
    helpers::shared::storage_emulators::s3_storage,
    plugin_import_export::collections::{
        custom_id_pages, media, pages, posts, posts_exports_only, posts_imports_only,
        posts_no_jobs_queue,
        posts_with_column_map::{self, EXPORT_RENAME_MAP},
        posts_with_field_hooks, posts_with_hooks, posts_with_hooks_jobs, posts_with_limits,
        posts_with_s3, users,
    },
};

fn jobs_collection_overrides(mut jobs: Collection) -> Collection {
    jobs.admin.group = Some("Jobs".into());
    jobs.admin.hidden = Some(false.into());
    jobs
}

fn in_uploads(slug: &'static str) -> impl Fn(Collection) -> Collection {
    move |mut collection| {
        collection.slug = slug.into();
        if let Toggle::Enabled(upload) = &mut collection.upload {
            upload.static_dir = Some("uploads".into());
        }
        collection
    }
}

fn in_group(slug: &'static str, group: &'static str) -> impl Fn(Collection) -> Collection {
    move |mut collection| {
        collection.admin.group = Some(group.into());
        in_uploads(slug)(collection)
    }
}

fn with_test_fields(slug: &'static str) -> impl Fn(Collection) -> Collection {
    move |collection| {
        let own: &[&str] = match slug.ends_with("-export") {
            true => &["draft", "userCollection", "userID"],
            false => &["fileData", "format"],
        };
        let names = ["batchRef", "previewLimit"].iter().chain(own);
        names.fold(in_uploads(slug)(collection), |collection, name| {
            collection.field(text(*name))
        })
    }
}

fn export_before(args: ExportBatchArgs) -> Vec<Document> {
    let batch_ref = args.export_doc.prop("batchRef");
    let batch_ref = batch_ref.filter(|batch_ref| batch_ref.is_truthy());
    let mut rows = args.data;
    for row in &mut rows {
        row.shift_remove("secret");
        if let Some(batch_ref) = batch_ref {
            row.insert("batchRef".into(), batch_ref.clone());
        }
    }
    rows
}

fn import_before(args: ImportBatchArgs) -> Vec<Document> {
    let batch_ref = args.import_doc.prop("batchRef");
    let suffix = match batch_ref.filter(|batch_ref| batch_ref.is_truthy()) {
        Some(batch_ref) => format!("_imported_{}", batch_ref.to_text()),
        None => "_imported".into(),
    };
    let mut docs = args.data;
    for doc in &mut docs {
        if let Some(Value::String(title)) = doc.get_mut("title") {
            title.push_str(&suffix);
        }
    }
    docs
}

fn with_hooks(names: [&'static str; 2]) -> (ExportOptions, ImportOptions) {
    let [export, import] = names;
    let export = ExportOptions::new()
        .batch_size(2)
        .before(export_before)
        .after(|_| ())
        .override_collection(with_test_fields(export));
    let import = ImportOptions::new()
        .batch_size(2)
        .before(import_before)
        .after(|_| ())
        .override_collection(with_test_fields(import));
    (export, import)
}

fn rename_for_export(args: ExportBatchArgs) -> Vec<Document> {
    let renamed = |name: String| {
        let known = EXPORT_RENAME_MAP.iter().find(|(from, _)| *from == name);
        known.map_or(name, |(_, to)| (*to).into())
    };
    let rows = args.data.into_iter();
    rows.map(|row| {
        row.into_iter()
            .map(|(name, value)| (renamed(name), value))
            .collect()
    })
    .collect()
}

fn rename_for_import(args: ImportBatchArgs) -> Vec<Document> {
    let known = |(name, value): (String, Value)| {
        let (to, _) = EXPORT_RENAME_MAP.iter().find(|(_, from)| *from == name)?;
        Some(((*to).into(), value))
    };
    let docs = args.data.into_iter();
    docs.map(|doc| doc.into_iter().filter_map(known).collect())
        .collect()
}

fn own_limit(args: LimitArgs) -> i64 {
    let limit = args.req.user.prop("limit").and_then(Value::as_i64);
    limit.filter(|limit| *limit != 0).unwrap_or(5)
}

fn import_export_options() -> ImportExportOptions {
    let export = ExportOptions::new;
    let import = ImportOptions::new;
    let now = || {
        (
            export().disable_jobs_queue(true),
            import().disable_jobs_queue(true),
        )
    };
    let collection = |slug: &str, (export, import): (ExportOptions, ImportOptions)| {
        ImportExportCollection::new(slug)
            .export(export)
            .import(import)
    };
    let with_hooks_now = {
        let names = ["posts-with-hooks-export", "posts-with-hooks-import"];
        let (export, import) = with_hooks(names);
        (
            export.disable_jobs_queue(true),
            import.disable_jobs_queue(true),
        )
    };
    let own = |(export, import): (ExportOptions, ImportOptions), names: [&'static str; 2]| {
        (
            export.override_collection(in_uploads(names[0])),
            import.override_collection(in_uploads(names[1])),
        )
    };
    let s3 = |slug: &'static str| {
        move |mut collection: Collection| {
            collection.slug = slug.into();
            collection.admin.group = Some("S3 Tests".into());
            collection
        }
    };
    let (export_with_limit, import_with_limit) = now();
    let (renamed_export, renamed_import) = now();
    ImportExportOptions::new()
        .collections([
            collection(
                "pages",
                (
                    export().override_collection(in_group("exports", "System")),
                    import().override_collection(in_group("imports", "System")),
                ),
            ),
            collection(
                "posts",
                (
                    now()
                        .0
                        .override_collection(in_group("posts-export", "Posts")),
                    now()
                        .1
                        .override_collection(in_group("posts-import", "Posts")),
                ),
            ),
            ImportExportCollection::new("posts-exports-only")
                .export(export().format(Format::Csv))
                .import(false),
            ImportExportCollection::new("posts-imports-only")
                .export(false)
                .import(now().1.default_version_status(VersionStatus::Draft)),
            collection(
                "posts-no-jobs-queue",
                (
                    now()
                        .0
                        .disable_save(true)
                        .format(Format::Csv)
                        .override_collection(in_group(
                            "posts-no-jobs-queue-export",
                            "Posts No Jobs Queue",
                        )),
                    now().1,
                ),
            ),
            collection(
                "posts-with-s3",
                (
                    export().override_collection(s3("posts-with-s3-export")),
                    import().override_collection(move |collection| {
                        let mut collection = s3("posts-with-s3-import")(collection);
                        if let Toggle::Enabled(upload) = &mut collection.upload {
                            upload.skip_safe_fetch = Some(SkipSafeFetch::Always(true));
                        }
                        collection
                    }),
                ),
            ),
            collection(
                "posts-with-limits",
                own(
                    (
                        export_with_limit.limit(Limit::function(own_limit)),
                        import_with_limit.limit(5),
                    ),
                    ["posts-with-limits-export", "posts-with-limits-import"],
                ),
            ),
            "media".into(),
            "custom-id-pages".into(),
            collection("posts-with-hooks", with_hooks_now),
            collection(
                "posts-with-hooks-jobs",
                with_hooks([
                    "posts-with-hooks-jobs-export",
                    "posts-with-hooks-jobs-import",
                ]),
            ),
            collection(
                "posts-with-field-hooks",
                own(
                    now(),
                    [
                        "posts-with-field-hooks-export",
                        "posts-with-field-hooks-import",
                    ],
                ),
            ),
            collection(
                "posts-with-column-map",
                own(
                    (
                        renamed_export.before(rename_for_export),
                        renamed_import.before(rename_for_import),
                    ),
                    [
                        "posts-with-column-map-export",
                        "posts-with-column-map-import",
                    ],
                ),
            ),
        ])
        .debug(true)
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
        .jobs(Jobs::new().jobs_collection_overrides(jobs_collection_overrides))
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
        .plugin(import_export_plugin(import_export_options()))
        .storage([s3_storage()
            .collection("posts-with-s3-export", true)
            .collection("posts-with-s3-import", true)])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
