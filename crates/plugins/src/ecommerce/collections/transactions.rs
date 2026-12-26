use cargohold_contracts::{
    Collection, CollectionAdmin, email, relationship, select, tabs, unnamed_tab,
};

use super::{EcommerceCollectionOptions, addresses::address_group, collection, orders::items_tab};
use crate::ecommerce::{
    fields::{amount_row, customer_field, in_sidebar, status_field},
    t,
};

pub fn create_transactions_collection(options: &EcommerceCollectionOptions) -> Collection {
    let slugs = &options.slugs;
    let methods = &options.payment_methods;
    let admin = || options.access.admin();
    let mut details = items_tab(options, t!("transactionDetails"));
    if !methods.is_empty() {
        let labels = methods.iter().map(|method| {
            let label = method.label.as_ref().unwrap_or(&method.name);
            (method.name.as_str(), label.as_str())
        });
        details = details.field(select("paymentMethod", labels).label(t!("paymentMethod")));
        for method in methods {
            details = details.field(method.group.clone());
        }
    }
    let address = address_group(
        "billingAddress",
        t!("billingAddress"),
        &options.address_fields,
    );
    let collection = collection("transactions", t!("transaction"), t!("transactions"))
        .create_access(admin())
        .delete_access(admin())
        .read_access(admin())
        .update_access(admin())
        .admin(
            CollectionAdmin::new()
                .default_columns(["createdAt", "customer", "order", "amount", "status"])
                .description(t!("transactionsCollectionDescription"))
                .group("Ecommerce"),
        )
        .field(
            tabs()
                .tab(details)
                .tab(unnamed_tab(t!("billing")).fields(address)),
        )
        .field(status_field().admin(in_sidebar()))
        .field(customer_field(&slugs.customers))
        .field(
            email("customerEmail")
                .admin(in_sidebar())
                .label(t!("customerEmail")),
        )
        .field(
            relationship("order", slugs.orders.as_str())
                .admin(in_sidebar())
                .label(t!("order")),
        )
        .field(relationship("cart", slugs.carts.as_str()).admin(in_sidebar()));
    match &options.currencies {
        Some(currencies) => collection.field(amount_row(currencies)),
        None => collection,
    }
}
