use cargohold::Collection;

pub fn disable_bulk_edit() -> Collection {
    Collection::new("disable-bulk-edit")
        .disable_bulk_edit(true)
        .versions(false)
}
