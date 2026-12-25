use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, array, group, row, tab, tabs, text, unnamed_tab,
};

pub fn tabs_collection() -> Collection {
    Collection::new("tabs")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(text("noLabelText").without_label())
        .field(
            tabs().tab(
                unnamed_tab("Tabs Tabs Array")
                    .field(
                        tabs().tab(
                            tab("tabTab")
                                .field(text("tabText"))
                                .field(array("tabTabArray").field(text("tabTabArrayText"))),
                        ),
                    )
                    .field(
                        group("noLabelGroup").without_label().field(
                            row().field(
                                text("rowText")
                                    .label("Row Text")
                                    .admin(FieldAdmin::new().width("50%")),
                            ),
                        ),
                    ),
            ),
        )
        .versions(false)
}
