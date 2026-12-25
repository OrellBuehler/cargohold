use cargohold::{Global, Label, rich_text, tab, tabs};

// Not ported yet: rt1: editor (lexicalEditor), lexical/globals/TabsWithRichText.ts:30
// Not ported yet: rt2: editor (lexicalEditor), lexical/globals/TabsWithRichText.ts:44
pub fn tabs_with_rich_text() -> Global {
    Global::new("tabsWithRichText")
        .field(
            tabs()
                .tab(
                    tab("tab1")
                        .label(Label::languages([("en", "en tab1"), ("es", "es tab1")]))
                        .field(rich_text("rt1")),
                )
                .tab(
                    tab("tab2")
                        .label(Label::languages([("en", "en tab2"), ("es", "es tab2")]))
                        .field(rich_text("rt2")),
                ),
        )
        .versions(false)
}
