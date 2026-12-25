use cargohold::{Collection, CollectionVersions, date};

pub fn localized_date_fields() -> Collection {
    Collection::new("localized-date-fields")
        .versions(CollectionVersions::new().drafts(true))
        .field(date("localizedDate").localized())
        .field(date("date"))
}
