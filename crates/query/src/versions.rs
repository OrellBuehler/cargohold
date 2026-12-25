use cargohold_contracts::{
    Drafts, FieldAdmin, FlattenedField, SanitizedCollection, SanitizedConfig, SanitizedGlobal,
    checkbox, date, group, relationship, select,
};

fn hidden() -> FieldAdmin {
    FieldAdmin::new().disabled(true)
}

pub fn collection_version_fields(
    config: &SanitizedConfig,
    collection: &SanitizedCollection,
) -> Vec<FlattenedField> {
    let parent = relationship("parent", collection.slug.as_str()).index();
    let mut fields = vec![FlattenedField::new(parent)];
    let version = version_field(&collection.fields, &collection.flattened_fields);
    let drafts = collection
        .versions
        .get()
        .and_then(|versions| versions.drafts.get());
    fields.extend(shared_fields(config, version, drafts));
    fields
}

pub fn global_version_fields(
    config: &SanitizedConfig,
    global: &SanitizedGlobal,
) -> Vec<FlattenedField> {
    let version = version_field(&global.fields, &global.flattened_fields);
    let drafts = global
        .versions
        .get()
        .and_then(|versions| versions.drafts.get());
    shared_fields(config, version, drafts)
}

fn version_field(
    fields: &[cargohold_contracts::Field],
    flattened: &[FlattenedField],
) -> FlattenedField {
    let own = fields
        .iter()
        .filter(|field| field.name() != Some("id"))
        .cloned();
    let mut version = FlattenedField::new(group("version").fields(own));
    version.fields = flattened
        .iter()
        .filter(|field| field.name() != Some("id"))
        .cloned()
        .collect();
    version
}

fn shared_fields(
    config: &SanitizedConfig,
    version: FlattenedField,
    drafts: Option<&Drafts>,
) -> Vec<FlattenedField> {
    let mut fields = vec![
        version,
        FlattenedField::new(date("createdAt").admin(hidden()).index()),
        FlattenedField::new(date("updatedAt").admin(hidden()).index()),
    ];
    let Some(drafts) = drafts else {
        return fields;
    };
    if let Some(localization) = &config.localization {
        let codes = localization
            .locales
            .iter()
            .map(|locale| locale.code.as_str());
        fields.push(FlattenedField::new(
            select("publishedLocale", codes).admin(hidden()).index(),
        ));
    }
    fields.push(FlattenedField::new(
        checkbox("latest").admin(hidden()).index(),
    ));
    if drafts.autosave.is_enabled() {
        fields.push(FlattenedField::new(checkbox("autosave").index()));
    }
    fields
}
