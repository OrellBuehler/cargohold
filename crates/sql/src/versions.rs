use cargohold_contracts::{
    Drafts, IndexedField, RequiredPath, SanitizedCollection, SanitizedGlobal, SanitizedIndex,
};
pub use cargohold_query::{collection_version_fields, global_version_fields};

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

pub fn version_indexes(indexes: &[SanitizedIndex]) -> Vec<SanitizedIndex> {
    let nested = |path: &String| format!("version.{path}");
    indexes
        .iter()
        .map(|index| SanitizedIndex {
            fields: index
                .fields
                .iter()
                .map(|indexed| IndexedField {
                    field: indexed.field.clone(),
                    localized_path: nested(&indexed.localized_path),
                    path: nested(&indexed.path),
                    path_has_localized: indexed.path_has_localized,
                })
                .collect(),
            unique: false,
            require_exists: index
                .require_exists
                .iter()
                .map(|required| RequiredPath {
                    localized_path: nested(&required.localized_path),
                    path: nested(&required.path),
                    ..required.clone()
                })
                .collect(),
        })
        .collect()
}
