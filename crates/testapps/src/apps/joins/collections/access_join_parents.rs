use cargohold::{Collection, group, join};

pub fn access_join_parents() -> Collection {
    Collection::new("access-join-parents")
        .trash(true)
        .field(join(
            "children",
            ["access-join-articles", "access-join-notes"],
            "parent",
        ))
        .field(join("articles", "access-join-articles", "parent"))
        .field(
            group("join_group")
                .field(join(
                    "children",
                    ["access-join-articles", "access-join-notes"],
                    "parent",
                ))
                .field(join("articles", "access-join-articles", "parent")),
        )
}
