use std::sync::LazyLock;

use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, Collator, Js, Prop, Take, join_lists},
    json,
};

fn names() -> &'static Value {
    static NAMES: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "z", "Zürich", "zurich", "Ärger", "a", "B", "ß", "ss", "10", "9", "-x", "_y", "ø", "o",
        ])
    });
    &NAMES
}

fn words() -> &'static Value {
    static WORDS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "co-op", "coop", "CO-OP", "co op", "co'op", "Co", "cö", "", " a", "a b", "ab", "a-b",
        ])
    });
    &WORDS
}

fn signs() -> &'static Value {
    static SIGNS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "東京", "Ж", "а", "α", "1st", "½", "€5", "$5", "#1", "@me", "😀", "é", "é", "Å", "æ",
        ])
    });
    &SIGNS
}

pub fn order_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data
        .rearrange_at(&["tags"], |list| list.sorted(|a, b| a.locale_compare(b)));
    args.data.rearrange_at(&["items"], |list| {
        list.sorted(|a, b| {
            a.prop("name")
                .locale_compare(b.prop("name"))
                .truthy_or(b.prop("price").to_number() - a.prop("price").to_number())
                .kept_number()
                .to_number()
        })
    });
    Some(args.data)
}

pub fn order_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = join_lists([args.data.prop("tags").cloned()]).sorted(|one, two| {
        Collator::new("de")
            .numeric()
            .sensitivity("base")
            .compare(one, two)
    });
    args.data.assign("tags", value);
    let value = Collator::new("de")
        .numeric()
        .sensitivity("base")
        .compare(args.data.prop("name"), "O 2");
    args.data.assign("order", value);
    Some(args.data)
}

pub fn order_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("tags").sorted(|a, b| {
        Collator::new(args.data.prop("locale").defined_or("de"))
            .numeric()
            .compare(b, a)
    });
    args.data.assign("tags", value);
    let value = Collator::default()
        .sensitivity("accent")
        .compare(args.data.prop("name"), "m")
        > 0.0;
    args.data.assign("isLast", value);
    Some(args.data)
}

pub fn order_before_change_4(_: BeforeChangeArgs) -> Option<Document> {
    let all = join_lists([names().to_json(), words().to_json(), signs().to_json()]);
    Some(
        Document::new()
            .with(
                "cases",
                join_lists([all.to_json()])
                    .sorted(|one, two| Collator::new("fr").sensitivity("case").compare(one, two)),
            )
            .with(
                "danish",
                join_lists([all.to_json()])
                    .sorted(|one_2, two_2| Collator::new("da").compare(one_2, two_2)),
            )
            .with(
                "plain",
                join_lists([all.to_json()]).sorted(|a, b| a.locale_compare(b)),
            )
            .with(
                "swedish",
                join_lists([all.to_json()])
                    .sorted(|one_3, two_3| Collator::new("sv").compare(one_3, two_3)),
            ),
    )
}
