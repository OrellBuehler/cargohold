use cargohold::{FieldAdmin, Global, GlobalAdmin, GlobalVersions, Label, Position, document, text};

pub fn global() -> Global {
    Global::new("global")
        .admin(
            GlobalAdmin::new()
                .components(document! {
                    "edit": {
                        "beforeDocumentControls": [
                            "/components/BeforeDocumentControls/CustomDraftButton/index.js#CustomDraftButton",
                        ],
                    },
                    "views": {
                        "edit": {
                            "api": {
                                "actions": [
                                    "/components/actions/GlobalAPIButton/index.js#GlobalAPIButton",
                                ],
                            },
                            "default": {
                                "actions": [
                                    "/components/actions/GlobalEditButton/index.js#GlobalEditButton",
                                ],
                            },
                        },
                    },
                })
                .group("Group")
                .preview(|_| "https://payloadcms.com"),
        )
        .field(text("title"))
        .field(text("sidebarField").admin(FieldAdmin::new().position(Position::Sidebar)))
        .label(Label::languages([("en", "My Global Label")]))
        .versions(GlobalVersions::new().drafts(true))
}
