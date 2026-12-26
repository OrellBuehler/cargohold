use std::env;

use cargohold::{
    AdminConfig, AdminTimezones, Collection, Config, I18nOptions, Jobs, LocaleConfig, Localization,
    TimezoneOption, TypescriptConfig,
    js::{Js, When},
    languages,
    storage::{S3Storage, s3},
};

use crate::apps::plugin_import_export::collections::{
    custom_id_pages, media, pages, posts, posts_exports_only, posts_imports_only,
    posts_no_jobs_queue, posts_with_column_map, posts_with_field_hooks, posts_with_hooks,
    posts_with_hooks_jobs, posts_with_limits, posts_with_s3, users,
};

// Not ported yet: plugin-import-export/config.ts:125
//
// ({ defaultJobsCollection }) => {
//   if (defaultJobsCollection.admin) {
//     defaultJobsCollection.admin.group = 'Jobs'
//     defaultJobsCollection.admin.hidden = false
//   }
//
//   return defaultJobsCollection
// }
fn jobs_collection_overrides(args: Collection) -> Collection {
    args
}

// Not ported yet: plugins (importExportPlugin), plugin-import-export/config.ts:145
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
