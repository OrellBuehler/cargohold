use cargohold::{
    Collection, Document, Value,
    js::{Assign, Js},
    json,
};

use crate::apps::port_samples::{
    addresses, before, callers, changes, codes, copies, counters, country, everyday, failures,
    filled, formats, given, groups, growing, integers, kept, known, later, lists, makers, missing,
    moments, moves, numbers, order, packages, recursion, schemas, services, several, shared,
    stored, texts, values, waiting,
};

pub fn collections() -> Vec<Collection> {
    vec![
        addresses_collection(),
        values_collection(),
        before(),
        changes(),
        callers(),
        codes(),
        copies(),
        counters(),
        country(),
        everyday(),
        failures(),
        filled(),
        formats(),
        given(),
        groups(),
        growing(),
        integers(),
        makers(),
        missing(),
        moments(),
        moves(),
        kept(),
        known(),
        later(),
        lists(),
        order(),
        numbers_collection(),
        packages(),
        recursion(),
        schemas(),
        several(),
        services(),
        shared(),
        stored(),
        texts(),
        waiting(),
    ]
}

fn addresses_collection() -> Collection {
    Collection::new("addresses")
        .before_change(addresses::addresses_before_change)
        .before_change(addresses::addresses_before_change_2)
        .before_change(addresses::addresses_before_change_3)
        .before_change(addresses::addresses_before_change_4)
        .before_change(addresses::addresses_before_change_5)
        .before_change(addresses::addresses_before_change_6)
        .before_change(addresses::addresses_before_change_7)
        .before_change(addresses::addresses_before_change_8)
        .before_change(addresses::addresses_before_change_9)
        .before_change(addresses::addresses_before_change_10)
        .before_change(addresses::addresses_before_change_11)
        .before_change(addresses::addresses_before_change_12)
}

fn values_collection() -> Collection {
    Collection::new("values")
        .before_change(values::values_before_change)
        .before_change(values::values_before_change_2)
        .before_change(values::values_before_change_3)
        .before_change(values::values_before_change_4)
        .before_change(values::values_before_change_5)
        .before_change(values::values_before_change_6)
        .before_change(values::values_before_change_7)
        .before_change(values::values_before_change_8)
        .before_change(values::values_before_change_9)
        .before_change(values::values_before_change_10)
        .before_change(values::values_before_change_11)
        .before_change(values::values_before_change_12)
        .before_change(values::values_before_change_13)
        .before_change(values::values_before_change_14)
        .before_change(values::values_before_change_15)
        .before_change(values::values_before_change_16)
        .before_change(values::values_before_change_17)
        .before_change(values::values_before_change_18)
        .before_change(values::values_before_change_19)
        .before_change(values::values_before_change_20)
        .before_change(values::values_before_change_21)
        .before_change(values::values_before_change_22)
        .before_change(values::values_before_change_23)
        .before_change(values::values_before_change_24)
        .before_change(values::values_before_change_25)
        .before_change(values::values_before_change_26)
        .before_change(values::values_before_change_27)
        .before_change(values::values_before_change_28)
        .before_change(values::values_before_change_29)
        .before_change(values::values_before_change_30)
        .before_change(values::values_before_change_31)
        .before_change(values::values_before_change_32)
        .before_change(values::values_before_change_33)
        .before_change(values::values_before_change_34)
        .before_change(values::values_before_change_35)
        .before_change(values::values_before_change_36)
        .before_change(values::values_before_change_37)
        .before_change(values::values_before_change_38)
        .before_change(values::values_before_change_39)
        .before_change(values::values_before_change_40)
        .before_change(values::values_before_change_41)
        .before_change(values::values_before_change_42)
        .before_change(values::values_before_change_43)
        .before_change(values::values_before_change_44)
        .before_change(values::values_before_change_45)
        .before_change(values::values_before_change_46)
        .before_change(values::values_before_change_47)
        .before_change(values::values_before_change_48)
        .before_change(values::values_before_change_49)
        .before_change(values::values_before_change_50)
        .before_change(values::values_before_change_51)
        .before_change(values::values_before_change_52)
        .before_change(values::values_before_change_53)
        .before_change(values::values_before_change_54)
        .before_change(values::values_before_change_55)
        .before_change(values::values_before_change_56)
        .before_change(values::values_before_change_57)
        .before_change(values::values_before_change_58)
        .before_change(values::values_before_change_59)
}

fn before() -> Collection {
    Collection::new("before")
        .before_change(before::before_before_change)
        .before_change(before::before_before_change_2)
        .before_change(before::before_before_change_3)
        .before_change(before::before_before_change_4)
        .before_change(before::before_before_change_5)
        .before_change(before::before_before_change_6)
        .before_change(before::before_before_change_7)
        .before_change(before::before_before_change_8)
        .before_change(before::before_before_change_9)
        .before_change(before::before_before_change_10)
}

fn changes() -> Collection {
    Collection::new("changes")
        .before_change(changes::changes_before_change)
        .before_change(changes::changes_before_change_2)
        .before_change(changes::changes_before_change_3)
        .before_change(changes::changes_before_change_4)
        .before_change(changes::changes_before_change_5)
        .before_change(changes::changes_before_change_6)
        .before_change(changes::changes_before_change_7)
        .before_change(changes::changes_before_change_8)
        .before_change(changes::changes_before_change_9)
        .before_change(changes::changes_before_change_10)
        .before_change(changes::changes_before_change_11)
        .before_change(changes::changes_before_change_12)
}

fn callers() -> Collection {
    Collection::new("callers")
        .before_change(callers::callers_before_change)
        .before_change(callers::callers_before_change_2)
        .before_change(callers::callers_before_change_3)
        .before_change(callers::callers_before_change_4)
        .before_change(callers::callers_before_change_5)
        .before_change(callers::callers_before_change_6)
        .before_change(callers::callers_before_change_7)
        .before_change(callers::callers_before_change_8)
        .before_change(callers::callers_before_change_9)
        .before_change(callers::callers_before_change_10)
}

fn codes() -> Collection {
    Collection::new("codes")
        .before_change(codes::codes_before_change)
        .before_change(codes::codes_before_change_2)
        .before_change(codes::codes_before_change_3)
        .before_change(codes::codes_before_change_4)
        .before_change(codes::codes_before_change_5)
        .before_change(codes::codes_before_change_6)
        .before_change(codes::codes_before_change_7)
}

fn copies() -> Collection {
    Collection::new("copies")
        .before_change(copies::copies_before_change)
        .before_change(copies::copies_before_change_2)
        .before_change(copies::copies_before_change_3)
        .before_change(copies::copies_before_change_4)
        .before_change(copies::copies_before_change_5)
        .before_change(copies::copies_before_change_6)
        .before_change(copies::copies_before_change_7)
        .before_change(copies::copies_before_change_8)
        .before_change(copies::copies_before_change_9)
        .before_change(copies::copies_before_change_10)
        .before_change(copies::copies_before_change_11)
        .before_change(copies::copies_before_change_12)
        .before_change(copies::copies_before_change_13)
        .before_change(copies::copies_before_change_14)
        .before_change(copies::copies_before_change_15)
        .before_change(copies::copies_before_change_16)
        .before_change(copies::copies_before_change_17)
        .before_change(copies::copies_before_change_18)
        .before_change(copies::copies_before_change_19)
        .before_change(copies::copies_before_change_20)
        .before_change(copies::copies_before_change_21)
        .before_change(copies::copies_before_change_22)
        .before_change(copies::copies_before_change_23)
        .before_change(copies::copies_before_change_24)
        .before_change(copies::copies_before_change_25)
        .before_change(copies::copies_before_change_26)
        .before_change(copies::copies_before_change_27)
        .before_change(copies::copies_before_change_28)
        .before_change(copies::copies_before_change_29)
        .before_change(copies::copies_before_change_30)
}

fn counters() -> Collection {
    Collection::new("counters")
        .before_change(counters::counters_before_change)
        .before_change(counters::counters_before_change_2)
        .before_change(counters::counters_before_change_3)
        .before_change(counters::counters_before_change_4)
        .before_change(counters::counters_before_change_5)
        .before_change(counters::counters_before_change_6)
        .before_change(counters::counters_before_change_7)
        .before_change(counters::counters_before_change_8)
        .before_change(counters::counters_before_change_9)
        .before_change(counters::counters_before_change_10)
        .before_change(counters::counters_before_change_11)
}

fn country() -> Collection {
    Collection::new("country")
        .before_change(country::country_before_change)
        .before_change(country::country_before_change_2)
        .before_change(country::country_before_change_3)
        .before_change(country::country_before_change_4)
        .before_change(country::country_before_change_5)
        .before_change(country::country_before_change_6)
        .before_change(country::country_before_change_7)
        .before_change(country::country_before_change_8)
}

fn everyday() -> Collection {
    Collection::new("everyday")
        .before_change(everyday::everyday_before_change)
        .before_change(everyday::everyday_before_change_2)
        .before_change(everyday::everyday_before_change_3)
        .before_change(everyday::everyday_before_change_4)
        .before_change(everyday::everyday_before_change_5)
        .before_change(everyday::everyday_before_change_6)
        .before_change(everyday::everyday_before_change_7)
        .before_change(everyday::everyday_before_change_8)
        .before_change(everyday::everyday_before_change_9)
        .before_change(everyday::everyday_before_change_10)
        .before_change(everyday::everyday_before_change_11)
        .before_change(everyday::everyday_before_change_12)
        .before_change(everyday::everyday_before_change_13)
        .before_change(everyday::everyday_before_change_14)
        .before_change(everyday::everyday_before_change_15)
        .before_change(everyday::everyday_before_change_16)
        .before_change(everyday::everyday_before_change_17)
        .before_change(everyday::everyday_before_change_18)
        .before_change(everyday::everyday_before_change_19)
        .before_change(everyday::everyday_before_change_20)
        .before_change(everyday::everyday_before_change_21)
        .before_change(everyday::everyday_before_change_22)
        .before_change(everyday::everyday_before_change_23)
        .before_change(everyday::everyday_before_change_24)
        .before_change(everyday::everyday_before_change_25)
        .before_change(everyday::everyday_before_change_26)
        .before_change(everyday::everyday_before_change_27)
        .before_change(everyday::everyday_before_change_28)
        .before_change(everyday::everyday_before_change_29)
        .before_change(everyday::everyday_before_change_30)
        .before_change(everyday::everyday_before_change_31)
        .before_change(everyday::everyday_before_change_32)
        .before_change(everyday::everyday_before_change_33)
        .before_change(everyday::everyday_before_change_34)
        .before_change(everyday::everyday_before_change_35)
        .before_change(everyday::everyday_before_change_36)
        .before_change(everyday::everyday_before_change_37)
        .before_change(everyday::everyday_before_change_38)
        .before_change(everyday::everyday_before_change_39)
        .before_change(everyday::everyday_before_change_40)
        .before_change(everyday::everyday_before_change_41)
        .before_change(everyday::everyday_before_change_42)
        .before_change(everyday::everyday_before_change_43)
        .before_change(everyday::everyday_before_change_44)
        .before_change(everyday::everyday_before_change_45)
        .before_change(everyday::everyday_before_change_46)
        .before_change(everyday::everyday_before_change_47)
        .before_change(everyday::everyday_before_change_48)
        .before_change(everyday::everyday_before_change_49)
        .before_change(everyday::everyday_before_change_50)
        .before_change(everyday::everyday_before_change_51)
        .before_change(everyday::everyday_before_change_52)
        .before_change(everyday::everyday_before_change_53)
        .before_change(everyday::everyday_before_change_54)
        .before_change(everyday::everyday_before_change_55)
        .before_change(everyday::everyday_before_change_56)
        .before_change(everyday::everyday_before_change_57)
        .before_change(everyday::everyday_before_change_58)
        .before_change(everyday::everyday_before_change_59)
        .before_change(everyday::everyday_before_change_60)
        .before_change(everyday::everyday_before_change_61)
        .before_change(everyday::everyday_before_change_62)
        .before_change(everyday::everyday_before_change_63)
        .before_change(everyday::everyday_before_change_64)
        .before_change(everyday::everyday_before_change_65)
        .before_change(everyday::everyday_before_change_66)
}

fn failures() -> Collection {
    Collection::new("failures")
        .before_change(failures::failures_before_change)
        .before_change(failures::failures_before_change_2)
        .before_change(failures::failures_before_change_3)
        .before_change(failures::failures_before_change_4)
        .before_change(failures::failures_before_change_5)
        .before_change(failures::failures_before_change_6)
        .before_change(failures::failures_before_change_7)
        .before_change(failures::failures_before_change_8)
}

fn filled() -> Collection {
    Collection::new("filled")
        .before_change(filled::filled_before_change)
        .before_change(filled::filled_before_change_2)
        .before_change(filled::filled_before_change_3)
        .before_change(filled::filled_before_change_4)
        .before_change(filled::filled_before_change_5)
        .before_change(filled::filled_before_change_6)
}

fn formats() -> Collection {
    Collection::new("formats")
        .before_change(formats::formats_before_change)
        .before_change(formats::formats_before_change_2)
        .before_change(formats::formats_before_change_3)
        .before_change(formats::formats_before_change_4)
        .before_change(formats::formats_before_change_5)
}

fn given() -> Collection {
    Collection::new("given")
        .before_change(given::given_before_change)
        .before_change(given::given_before_change_2)
        .before_change(given::given_before_change_3)
        .before_change(given::given_before_change_4)
        .before_change(given::given_before_change_5)
        .before_change(given::given_before_change_6)
        .before_change(given::given_before_change_7)
        .before_change(given::given_before_change_8)
        .before_change(given::given_before_change_9)
        .before_change(given::given_before_change_10)
        .before_change(given::given_before_change_11)
        .before_change(given::given_before_change_12)
        .before_change(given::given_before_change_13)
        .before_change(given::given_before_change_14)
        .before_change(given::given_before_change_15)
        .before_change(given::given_before_change_16)
}

fn groups() -> Collection {
    Collection::new("groups")
        .before_change(groups::groups_before_change)
        .before_change(groups::groups_before_change_2)
        .before_change(groups::groups_before_change_3)
        .before_change(groups::groups_before_change_4)
        .before_change(groups::groups_before_change_5)
        .before_change(groups::groups_before_change_6)
}

fn growing() -> Collection {
    Collection::new("growing")
        .before_change(growing::growing_before_change)
        .before_change(growing::growing_before_change_2)
        .before_change(growing::growing_before_change_3)
        .before_change(growing::growing_before_change_4)
        .before_change(growing::growing_before_change_5)
        .before_change(growing::growing_before_change_6)
        .before_change(growing::growing_before_change_7)
        .before_change(growing::growing_before_change_8)
}

fn integers() -> Collection {
    Collection::new("integers")
        .before_change(integers::integers_before_change)
        .before_change(integers::integers_before_change_2)
        .before_change(integers::integers_before_change_3)
        .before_change(integers::integers_before_change_4)
        .before_change(integers::integers_before_change_5)
        .before_change(integers::integers_before_change_6)
        .before_change(integers::integers_before_change_7)
        .before_change(integers::integers_before_change_8)
        .before_change(integers::integers_before_change_9)
}

fn makers() -> Collection {
    Collection::new("makers")
        .before_change(makers::makers_before_change)
        .before_change(makers::makers_before_change_2)
        .before_change(makers::makers_before_change_3)
        .before_change(makers::makers_before_change_4)
        .before_change(makers::makers_before_change_5)
        .before_change(makers::makers_before_change_6)
        .before_change(makers::makers_before_change_7)
        .before_change(makers::makers_before_change_8)
        .before_change(makers::makers_before_change_9)
}

fn missing() -> Collection {
    Collection::new("missing")
        .before_change(missing::missing_before_change)
        .before_change(missing::missing_before_change_2)
        .before_change(missing::missing_before_change_3)
        .before_change(missing::missing_before_change_4)
        .before_change(missing::missing_before_change_5)
        .before_change(missing::missing_before_change_6)
        .before_change(missing::missing_before_change_7)
        .before_change(missing::missing_before_change_8)
        .before_change(missing::missing_before_change_9)
        .before_change(missing::missing_before_change_10)
        .before_change(missing::missing_before_change_11)
        .before_change(missing::missing_before_change_12)
        .before_change(missing::missing_before_change_13)
}

fn moments() -> Collection {
    Collection::new("moments")
        .before_change(moments::moments_before_change)
        .before_change(moments::moments_before_change_2)
        .before_change(moments::moments_before_change_3)
        .before_change(moments::moments_before_change_4)
        .before_change(moments::moments_before_change_5)
        .before_change(moments::moments_before_change_6)
        .before_change(moments::moments_before_change_7)
}

fn moves() -> Collection {
    Collection::new("moves")
        .before_change(moves::moves_before_change)
        .before_change(moves::moves_before_change_2)
        .before_change(moves::moves_before_change_3)
        .before_change(moves::moves_before_change_4)
        .before_change(moves::moves_before_change_5)
}

fn kept() -> Collection {
    Collection::new("kept")
        .before_change(kept::kept_before_change)
        .before_change(kept::kept_before_change_2)
        .before_change(kept::kept_before_change_3)
        .before_change(kept::kept_before_change_4)
        .before_change(kept::kept_before_change_5)
        .before_change(kept::kept_before_change_6)
        .before_change(kept::kept_before_change_7)
        .before_change(kept::kept_before_change_8)
        .before_change(kept::kept_before_change_9)
        .before_change(kept::kept_before_change_10)
        .before_change(kept::kept_before_change_11)
        .before_change(kept::kept_before_change_12)
}

fn known() -> Collection {
    Collection::new("known")
        .before_change(known::known_before_change)
        .before_change(known::known_before_change_2)
        .before_change(known::known_before_change_3)
        .before_change(known::known_before_change_4)
        .before_change(known::known_before_change_5)
        .before_change(known::known_before_change_6)
        .before_change(known::known_before_change_7)
}

fn later() -> Collection {
    Collection::new("later")
        .before_change(later::later_before_change)
        .before_change(later::later_before_change_2)
        .before_change(later::later_before_change_3)
        .before_change(later::later_before_change_4)
        .before_change(later::later_before_change_5)
        .before_change(later::later_before_change_6)
        .before_change(later::later_before_change_7)
        .before_change(later::later_before_change_8)
        .before_change(later::later_before_change_9)
        .before_change(later::later_before_change_10)
}

fn lists() -> Collection {
    Collection::new("lists")
        .before_change(lists::lists_before_change)
        .before_change(lists::lists_before_change_2)
        .before_change(lists::lists_before_change_3)
        .before_change(lists::lists_before_change_4)
        .before_change(lists::lists_before_change_5)
        .before_change(lists::lists_before_change_6)
        .before_change(lists::lists_before_change_7)
        .before_change(lists::lists_before_change_8)
        .before_change(lists::lists_before_change_9)
        .before_change(lists::lists_before_change_10)
}

fn order() -> Collection {
    Collection::new("order")
        .before_change(order::order_before_change)
        .before_change(order::order_before_change_2)
        .before_change(order::order_before_change_3)
        .before_change(order::order_before_change_4)
}

fn numbers_collection() -> Collection {
    Collection::new("numbers")
        .before_change(|_| {
            Some(
                Document::new().with(
                    "minutes",
                    json!(["12:30", "ab:cd", "7", "7:", "25:10"])
                        .list()
                        .map(|items| {
                            items
                                .iter()
                                .map(|item| numbers::minutes_of(Some(item)))
                                .collect::<Value>()
                        }),
                ),
            )
        })
        .before_change(numbers::numbers_before_change_2)
        .before_change(numbers::numbers_before_change_3)
        .before_change(numbers::numbers_before_change_4)
        .before_change(numbers::numbers_before_change_5)
        .before_change(numbers::numbers_before_change_6)
        .before_change(numbers::numbers_before_change_7)
        .before_change(numbers::numbers_before_change_8)
        .before_change(numbers::numbers_before_change_9)
        .before_change(numbers::numbers_before_change_10)
}

fn packages() -> Collection {
    Collection::new("packages")
        .before_change(packages::packages_before_change)
        .before_change(packages::packages_before_change_2)
        .before_change(packages::packages_before_change_3)
        .before_change(packages::packages_before_change_4)
        .before_change(packages::packages_before_change_5)
        .before_change(packages::packages_before_change_6)
        .before_change(packages::packages_before_change_7)
        .before_change(packages::packages_before_change_8)
        .before_change(packages::packages_before_change_9)
        .before_change(packages::packages_before_change_10)
}

fn recursion() -> Collection {
    Collection::new("recursion")
        .before_change(recursion::recursion_before_change)
        .before_change(recursion::recursion_before_change_2)
        .before_change(recursion::recursion_before_change_3)
        .before_change(recursion::recursion_before_change_4)
        .before_change(recursion::recursion_before_change_5)
        .before_change(recursion::recursion_before_change_6)
        .before_change(recursion::recursion_before_change_7)
        .before_change(recursion::recursion_before_change_8)
        .before_change(recursion::recursion_before_change_9)
        .before_change(recursion::recursion_before_change_10)
        .before_change(recursion::recursion_before_change_11)
        .before_change(recursion::recursion_before_change_12)
        .before_change(recursion::recursion_before_change_13)
        .before_change(recursion::recursion_before_change_14)
        .before_change(recursion::recursion_before_change_15)
}

fn schemas() -> Collection {
    Collection::new("schemas")
        .before_change(schemas::schemas_before_change)
        .before_change(schemas::schemas_before_change_2)
        .before_change(schemas::schemas_before_change_3)
        .before_change(schemas::schemas_before_change_4)
        .before_change(schemas::schemas_before_change_5)
        .before_change(schemas::schemas_before_change_6)
        .before_change(schemas::schemas_before_change_7)
        .before_change(schemas::schemas_before_change_8)
        .before_change(schemas::schemas_before_change_9)
        .before_change(schemas::schemas_before_change_10)
        .before_change(schemas::schemas_before_change_11)
        .before_change(schemas::schemas_before_change_12)
        .before_change(schemas::schemas_before_change_13)
        .before_change(schemas::schemas_before_change_14)
        .before_change(schemas::schemas_before_change_15)
        .before_change(schemas::schemas_before_change_16)
        .before_change(schemas::schemas_before_change_17)
        .before_change(schemas::schemas_before_change_18)
        .before_change(schemas::schemas_before_change_19)
        .before_change(schemas::schemas_before_change_20)
        .before_change(schemas::schemas_before_change_21)
        .before_change(schemas::schemas_before_change_22)
        .before_change(schemas::schemas_before_change_23)
        .before_change(schemas::schemas_before_change_24)
        .before_change(schemas::schemas_before_change_25)
        .before_change(schemas::schemas_before_change_26)
        .before_change(schemas::schemas_before_change_27)
        .before_change(schemas::schemas_before_change_28)
        .before_change(schemas::schemas_before_change_29)
        .before_change(schemas::schemas_before_change_30)
        .before_change(schemas::schemas_before_change_31)
        .before_change(schemas::schemas_before_change_32)
}

fn several() -> Collection {
    Collection::new("several")
        .before_change(several::several_before_change)
        .before_change(several::several_before_change_2)
        .before_change(several::several_before_change_3)
        .before_change(several::several_before_change_4)
        .before_change(several::several_before_change_5)
        .before_change(several::several_before_change_6)
        .before_change(several::several_before_change_7)
}

fn services() -> Collection {
    Collection::new("services")
        .before_change(services::services_before_change)
        .before_change(services::services_before_change_2)
        .before_change(services::services_before_change_3)
        .before_change(services::services_before_change_4)
        .before_change(services::services_before_change_5)
        .before_change(services::services_before_change_6)
        .before_change(services::services_before_change_7)
        .before_change(services::services_before_change_8)
        .before_change(services::services_before_change_9)
}

fn shared() -> Collection {
    Collection::new("shared")
        .before_change(shared::shared_before_change)
        .before_change(shared::shared_before_change_2)
        .before_change(shared::shared_before_change_3)
        .before_change(shared::shared_before_change_4)
        .before_change(shared::shared_before_change_5)
        .before_change(shared::shared_before_change_6)
}

fn stored() -> Collection {
    Collection::new("stored")
        .before_change(stored::stored_before_change)
        .before_change(stored::stored_before_change_2)
        .before_change(stored::stored_before_change_3)
        .before_change(stored::stored_before_change_4)
        .before_change(stored::stored_before_change_5)
        .before_change(stored::stored_before_change_6)
        .before_change(stored::stored_before_change_7)
}

fn texts() -> Collection {
    Collection::new("texts")
        .before_change(texts::texts_before_change)
        .before_change(texts::texts_before_change_2)
        .before_change(texts::texts_before_change_3)
        .before_change(texts::texts_before_change_4)
        .before_change(texts::texts_before_change_5)
        .before_change(texts::texts_before_change_6)
        .before_change(texts::texts_before_change_7)
}

fn waiting() -> Collection {
    Collection::new("waiting")
        .before_change(waiting::waiting_before_change)
        .before_change(waiting::waiting_before_change_2)
        .before_change(waiting::waiting_before_change_3)
        .before_change(waiting::waiting_before_change_4)
        .before_change(waiting::waiting_before_change_5)
        .before_change(waiting::waiting_before_change_6)
        .before_change(waiting::waiting_before_change_7)
        .before_change(waiting::waiting_before_change_8)
        .before_change(waiting::waiting_before_change_9)
        .before_change(waiting::waiting_before_change_10)
        .before_change(waiting::waiting_before_change_11)
        .before_change(waiting::waiting_before_change_12)
}
