use cargohold::{Collection, array, group, tab, tabs, text, unnamed_tab};

pub fn disabled() -> Collection {
    Collection::new("disabled")
        .field(group("group").field(text("text").update_access(|_| false)))
        .field(
            tabs()
                .tab(tab("namedTab").field(text("text").update_access(|_| false)))
                .tab(unnamed_tab("unnamedTab").field(text("unnamedTab").update_access(|_| false))),
        )
        .field(array("array").field(text("text").update_access(|_| false)))
        .versions(false)
}
