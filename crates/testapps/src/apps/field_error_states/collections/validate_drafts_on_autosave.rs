use cargohold::{Collection, CollectionVersions, Drafts};

use crate::apps::field_error_states::collections::validate_drafts_on;

pub fn validate_drafts_on_and_autosave() -> Collection {
    Collection::new("validate-drafts-on-autosave")
        .fields(validate_drafts_on::validate_drafts_on_fields())
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true).validate(true)))
}
