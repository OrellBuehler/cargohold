use cargohold::{Config, TypescriptConfig};

use crate::apps::field_error_states::{
    collections::{
        error_fields, prev_value, prev_value_relation, tab_error_reset, upload,
        validate_drafts_off, validate_drafts_on, validate_drafts_on_autosave,
    },
    globals::validate_drafts_on as globals_validate_drafts_on,
};

pub fn config(config: Config) -> Config {
    config
        .collection(error_fields::error_fields_collection())
        .collection(upload::uploads())
        .collection(validate_drafts_on::validate_drafts_on())
        .collection(validate_drafts_off::validate_drafts_off())
        .collection(validate_drafts_on_autosave::validate_drafts_on_and_autosave())
        .collection(prev_value::prev_value())
        .collection(prev_value_relation::prev_value_relation())
        .collection(tab_error_reset::tab_error_reset())
        .global(globals_validate_drafts_on::global_validate_drafts_on())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
