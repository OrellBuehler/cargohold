use cargohold::{Collection, array, tab, tabs, text, unnamed_tab};

pub fn tabs_fields2() -> Collection {
    Collection::new("tabs-fields-2")
        .field(
            array("arrayWithTabs").field(
                tabs()
                    .label("tabs")
                    .tab(unnamed_tab("tab1").field(text("text")))
                    .tab(tab("tab2").field(text("text2"))),
            ),
        )
        .versions(false)
}
