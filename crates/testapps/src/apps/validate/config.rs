use cargohold::{
    AdminConfig, AutoLogin, Collection, Config, Error, FilterLocalesArgs, Jobs, LocaleConfig,
    Localization, Result, Task, TaskArgs, TaskOutput, Upload, UploadConfig, text,
};

use crate::apps::{
    types::config,
    validate::{blocks, collections, collections::input_schema, globals},
};

// Not ported yet: validate/config.ts:31
//
// () => ({ output: {} })
fn validation_write_guard_probe_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("validate/config.ts:31"))
}

// Not ported yet: validate/config.ts:39
//
// ({ locales, req }) => {
//   localeFilterOperationEvents.push(req.operation)
//   const availableLocaleCodes = req.context.availableLocaleCodes as string[] | undefined
//
//   if (
//     req.context.excludeNonEnglishValidationLocales === true &&
//     req.operation === 'validate'
//   ) {
//     return locales.filter(({ code }) => code === 'en')
//   }
//
//   return availableLocaleCodes
//     ? locales.filter(({ code }) => availableLocaleCodes.includes(code))
//     : locales
// }
fn filter_available_locales(_: FilterLocalesArgs) -> Result<Vec<LocaleConfig>> {
    Err(Error::not_implemented("validate/config.ts:39"))
}

fn validation_write_targets() -> Collection {
    Collection::new("validation-write-targets")
        .field(text("title").required())
        .versions(true)
}

fn validation_uploads() -> Collection {
    Collection::new("validation-uploads")
        .upload(Upload::new().static_dir("validation-uploads"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(AutoLogin {
            email: Some("dev@payloadcms.com".into()),
            password: Some("test".into()),
            ..AutoLogin::default()
        }))
        .block(blocks::default_draft_validation_block())
        .collection(collections::validation_collection())
        .collection(collections::validation_fallback_collection())
        .collection(collections::validation_where_collection())
        .collection(collections::publish_collection())
        .collection(collections::default_draft_publish_collection())
        .collection(collections::default_draft_publish_upload_collection())
        .collection(collections::validation_custom_buttons_collection())
        .collection(collections::validation_denied_collection())
        .collection(collections::validation_non_localized_collection())
        .collection(config::users())
        .collection(collections::validation_auth_collection())
        .collection(collections::validation_custom_id_collection())
        .collection(collections::validation_empty_collection())
        .collection(collections::validation_unique_collection())
        .collection(validation_write_targets())
        .collection(validation_uploads())
        .collection(input_schema::input_schema_collection())
        .globals(globals::validation_globals())
        .jobs(Jobs::new().delete_job_on_complete(false).tasks([
            Task::new("validationWriteGuardProbe").handler(validation_write_guard_probe_handler),
        ]))
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("en", "English"),
                    LocaleConfig::new("es", "Spanish"),
                    LocaleConfig::new("de", "German").fallback_locale(["en"]),
                    LocaleConfig::new("fr", "French"),
                ],
                "en",
            )
            .filter_available_locales(filter_available_locales),
        )
        .upload(
            UploadConfig::new()
                .temp_file_dir("validation-temp-files")
                .use_temp_files(true),
        )
}
