use cargohold::{Collection, CollectionVersions};

use crate::apps::field_error_states::collections::validate_drafts_on;

pub fn validate_drafts_off() -> Collection {
    Collection::new("validate-drafts-off")
        .fields(validate_drafts_on::validate_drafts_on_fields())
        .versions(CollectionVersions::new().drafts(true))
}
