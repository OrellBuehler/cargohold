use cargohold::{
    Collection, Labels, rich_text,
    richtext::{fixed_toolbar_feature, lexical, ordered_list_feature, tree_view_feature},
};

pub fn lexical_lists_feature() -> Collection {
    Collection::new("lexical-lists-features")
        .labels(Labels::new(
            "Lexical Lists Features",
            "Lexical Lists Features",
        ))
        .field(
            rich_text("onlyOrderedList").editor(
                lexical()
                    .feature(tree_view_feature())
                    .feature(fixed_toolbar_feature())
                    .feature(ordered_list_feature()),
            ),
        )
        .versions(false)
}
