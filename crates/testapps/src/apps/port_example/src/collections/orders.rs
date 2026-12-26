use cargohold::{Collection, array, json, number, relationship, select, text};

use crate::apps::port_example::src::hooks::{
    add_total, announce_order, count_orders, log_state, merge_items, queue_sync,
};

pub fn orders() -> Collection {
    Collection::new("orders")
        .field(
            text("number")
                .before_validate(count_orders::count_orders)
                .unique(),
        )
        .field(relationship("customer", "customers"))
        .field(select("state", ["open", "paid", "sent"]).default_value("open"))
        .field(
            array("items")
                .field(text("title"))
                .field(number("price"))
                .field(number("quantity")),
        )
        .field(number("total"))
        .field(text("payment"))
        .field(json("log"))
        .after_change(announce_order::announce_order)
        .after_change(queue_sync::queue_sync)
        .before_change(merge_items::merge_items)
        .before_change(add_total::add_total)
        .before_change(log_state::log_state)
}
