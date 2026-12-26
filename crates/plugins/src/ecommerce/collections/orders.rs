use cargohold_contracts::{
    Collection, CollectionAdmin, FieldBuilder, TabField, email, relationship, select, tabs,
    unnamed_tab,
};

use super::{EcommerceCollectionOptions, addresses::address_group, collection};
use crate::ecommerce::{
    fields::{amount_row, customer_field, in_sidebar, items_field},
    t,
};

pub fn create_orders_collection(options: &EcommerceCollectionOptions) -> Collection {
    let access = &options.access;
    let slugs = &options.slugs;
    let mut transactions = relationship("transactions", slugs.transactions.as_str())
        .admin(in_sidebar())
        .has_many(true)
        .label(t!("transactions"));
    transactions.base.access = access.admin_only_field();
    let status = [
        ("processing", t!("processing")),
        ("completed", t!("completed")),
        ("cancelled", t!("cancelled")),
        ("refunded", t!("refunded")),
    ];
    let address = address_group(
        "shippingAddress",
        t!("shippingAddress"),
        &options.address_fields,
    );
    let collection = collection("orders", t!("order"), t!("orders"))
        .create_access(access.admin())
        .delete_access(access.admin())
        .read_access(access.admin_or_owner())
        .update_access(access.admin())
        .admin(
            CollectionAdmin::new()
                .description(t!("ordersCollectionDescription"))
                .group("Ecommerce")
                .use_as_title("createdAt"),
        )
        .field(
            tabs()
                .tab(items_tab(options, t!("orderDetails")))
                .tab(unnamed_tab(t!("shipping")).fields(address)),
        )
        .field(customer_field(&slugs.customers))
        .field(
            email("customerEmail")
                .admin(in_sidebar())
                .label(t!("customerEmail")),
        )
        .field(transactions)
        .field(
            select("status", status)
                .admin(in_sidebar())
                .default_value("processing")
                .interface_name("OrderStatus")
                .label(t!("status")),
        );
    match &options.currencies {
        Some(currencies) => collection.field(amount_row(currencies)),
        None => collection,
    }
}

pub(super) fn items_tab(
    options: &EcommerceCollectionOptions,
    label: cargohold_contracts::Label,
) -> FieldBuilder<TabField> {
    unnamed_tab(label).field(items_field(
        &options.slugs.products,
        options.variants_slug(),
    ))
}
