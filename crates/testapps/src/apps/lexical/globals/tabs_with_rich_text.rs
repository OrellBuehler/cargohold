use cargohold::{Global, Label, rich_text, richtext::lexical, tab, tabs};

pub fn tabs_with_rich_text() -> Global {
    Global::new("tabsWithRichText")
        .field(
            tabs()
                .tab(
                    tab("tab1")
                        .label(Label::languages([("en", "en tab1"), ("es", "es tab1")]))
                        .field(rich_text("rt1").editor(lexical())),
                )
                .tab(
                    tab("tab2")
                        .label(Label::languages([("en", "en tab2"), ("es", "es tab2")]))
                        .field(rich_text("rt2").editor(lexical())),
                ),
        )
        .versions(false)
}
