use cargohold::{Global, GlobalAdmin, GlobalVersions, document, text};

pub fn global_custom_document_controls() -> Global {
    Global::new("custom-global-document-controls")
        .admin(
            GlobalAdmin::new().components(
                document! { "edit": { "Status": "/components/Status/index.tsx#Status" } },
            ),
        )
        .field(text("title"))
        .versions(GlobalVersions::new().drafts(true))
}
