use cargohold::{FieldAdmin, Global, checkbox, email, text, textarea};

pub fn site_settings() -> Global {
    Global::new("site-settings")
        .field(
            text("siteName")
                .required()
                .admin(FieldAdmin::new().description("The name of the site")),
        )
        .field(
            textarea("siteDescription")
                .admin(FieldAdmin::new().description("A brief description of the site")),
        )
        .field(
            checkbox("maintenanceMode")
                .default_value(false)
                .admin(FieldAdmin::new().description("Enable or disable maintenance mode")),
        )
        .field(
            email("contactEmail")
                .admin(FieldAdmin::new().description("Contact email address for the site")),
        )
        .versions(true)
}
