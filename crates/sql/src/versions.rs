use cargohold_contracts::{Drafts, SanitizedCollection, SanitizedGlobal};
pub use cargohold_query::{collection_version_fields, global_version_fields, version_indexes};

pub fn collection_drafts(collection: &SanitizedCollection) -> Option<&Drafts> {
    collection
        .versions
        .get()
        .and_then(|versions| versions.drafts.get())
}

pub fn global_drafts(global: &SanitizedGlobal) -> Option<&Drafts> {
    global
        .versions
        .get()
        .and_then(|versions| versions.drafts.get())
}
