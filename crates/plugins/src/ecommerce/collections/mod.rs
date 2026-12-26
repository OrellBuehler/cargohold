mod addresses;
pub(super) mod carts;
mod orders;
mod products;
mod transactions;
mod variants;

use cargohold_contracts::{Collection, CollectionAdmin, Field, Label, Labels};

pub use addresses::{Country, create_addresses_collection, default_address_fields};
pub use carts::{
    CartItemMatcherArgs, CartOperation, CartResult, MergeCart, add_item, clear_cart,
    create_carts_collection, default_cart_item_matcher, merge_cart, remove_item, update_item,
};
pub use orders::create_orders_collection;
pub use products::create_products_collection;
pub use transactions::create_transactions_collection;
pub use variants::{
    create_variant_options_collection, create_variant_types_collection, create_variants_collection,
};

use super::{Currencies, EcommerceAccess, PaymentAdapter, Slugs};
use crate::options::options;

options! {
    pub struct EcommerceCollectionOptions {
        access: EcommerceAccess,
        address_fields: Vec<Field>,
        allow_guest_carts: bool,
        cart_item_matcher: fn(CartItemMatcherArgs) -> bool,
        currencies: Option<Currencies>,
        enable_variants: bool,
        inventory: Option<bool>,
        payment_methods: Vec<PaymentAdapter>,
        slugs: Slugs,
        supported_countries: Vec<Country>,
    }
}

impl EcommerceCollectionOptions {
    fn has_inventory(&self) -> bool {
        self.inventory.unwrap_or(true)
    }

    fn variants_slug(&self) -> Option<&str> {
        self.enable_variants.then_some(&self.slugs.variants)
    }
}

fn collection(slug: &str, singular: Label, plural: Label) -> Collection {
    let mut collection = Collection::new(slug)
        .admin(CollectionAdmin::new().group("Ecommerce"))
        .labels(Labels::new(singular, plural));
    collection.authorship = cargohold_contracts::Toggle::Disabled;
    collection
}

fn with_fields(collection: Collection, fields: impl IntoIterator<Item = Field>) -> Collection {
    fields.into_iter().fold(collection, Collection::field)
}
