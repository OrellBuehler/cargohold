use cargohold_contracts::{Collection, CollectionAdmin, ConditionArgs, Drafts, FieldAdmin};
use cargohold_js::{Js, Prop};

use super::{EcommerceCollectionOptions, collection, with_fields};
use crate::ecommerce::{
    fields::{inventory_field, prices_field, variants_fields},
    t,
};

pub fn create_products_collection(options: &EcommerceCollectionOptions) -> Collection {
    let access = &options.access;
    let slugs = &options.slugs;
    let currencies = options.currencies.as_ref();
    let columns = [
        currencies.map(|_| "prices"),
        options.enable_variants.then_some("variants"),
    ];
    let mut collection = collection("products", t!("product"), t!("products"))
        .create_access(access.admin())
        .delete_access(access.admin())
        .read_access(access.admin_or_published())
        .update_access(access.admin())
        .admin(
            CollectionAdmin::new()
                .default_columns(columns.into_iter().flatten())
                .group("Ecommerce"),
        )
        .trash(true)
        .drafts(Drafts::new().autosave(true));
    if options.has_inventory() {
        let has_no_variants = |args: ConditionArgs| !args.data.prop("enableVariants").is_truthy();
        let admin = FieldAdmin::new().condition(has_no_variants);
        collection = collection.field(inventory_field().admin(admin));
    }
    if options.enable_variants {
        let fields = variants_fields(&slugs.variants, &slugs.variant_types);
        collection = with_fields(collection, fields);
    }
    match currencies {
        Some(currencies) => collection.field(prices_field(currencies, None)),
        None => collection,
    }
}
