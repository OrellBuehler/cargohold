use cargohold::{
    Collection, CollectionAdmin, array, checkbox, collapsible, email, group, number, relationship,
    row, tab, tabs, text, textarea, unnamed_tab,
};

pub fn read_restricted() -> Collection {
    Collection::new("read-restricted")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .admin(CollectionAdmin::new().group_by(true).default_columns([
            "restrictedTopLevel",
            "visibleTopLevel",
            "contactInfo.secretPhone",
            "contactInfo.publicPhone",
            "settings.restrictedSetting",
        ]))
        .field(text("restrictedTopLevel").read_access(|_| false))
        .field(text("visibleTopLevel"))
        .field(
            group("contactInfo")
                .field(email("email"))
                .field(text("secretPhone").read_access(|_| false))
                .field(text("publicPhone"))
                .field(text("virtualContactName").virtual_path("unrestricted.name"))
                .field(
                    text("restrictedVirtualContactInfo")
                        .virtual_path("unrestricted.name")
                        .read_access(|_| false),
                ),
        )
        .field(
            row()
                .field(text("visibleInRow"))
                .field(text("restrictedInRow").read_access(|_| false)),
        )
        .field(
            collapsible("Additional Info")
                .field(text("visibleInCollapsible"))
                .field(text("restrictedInCollapsible").read_access(|_| false)),
        )
        .field(
            array("items")
                .field(text("title"))
                .field(textarea("secretDescription").read_access(|_| false))
                .field(textarea("publicDescription")),
        )
        .field(
            tabs()
                .tab(
                    unnamed_tab("Public Tab")
                        .field(text("publicData"))
                        .field(text("secretInPublicTab").read_access(|_| false)),
                )
                .tab(
                    tab("settings")
                        .label("Settings")
                        .field(checkbox("visibleSetting"))
                        .field(checkbox("restrictedSetting").read_access(|_| false)),
                ),
        )
        .field(
            group("metadata").field(
                group("analytics")
                    .field(number("visibleMetric"))
                    .field(number("restrictedMetric").read_access(|_| false)),
            ),
        )
        .field(
            group("address").field(text("street")).field(
                row()
                    .field(text("city"))
                    .field(text("secretPostalCode").read_access(|_| false)),
            ),
        )
        .field(
            collapsible("Advanced Settings").field(
                group("advanced")
                    .field(text("visibleAdvanced"))
                    .field(text("restrictedAdvanced").read_access(|_| false)),
            ),
        )
        .field(relationship("unrestricted", "unrestricted"))
        .field(text("unrestrictedVirtualFieldName").virtual_path("unrestricted.name"))
        .field(
            group("unrestrictedVirtualGroupInfo")
                .virtual_path("unrestricted.info")
                .field(text("title"))
                .field(textarea("description")),
        )
        .field(
            text("restrictedVirtualField")
                .virtual_path("unrestricted.name")
                .read_access(|_| false),
        )
        .versions(false)
}
