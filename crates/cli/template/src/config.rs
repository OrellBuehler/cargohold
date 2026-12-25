use std::env;

use cargohold::{AdminConfig, Config, Localization, TypescriptConfig, postgres};

use crate::{collections, migrations};

pub fn config() -> Config {
    let secret = env::var("PAYLOAD_SECRET").unwrap_or_default();
    let url = env::var("DATABASE_URL").unwrap_or_default();
    let database = postgres(url).migrations(migrations::all());
    Config::new(secret, database)
        .admin(AdminConfig::new().user("users"))
        .collection(collections::users())
        .collection(collections::media())
        .collection(collections::folders())
        .collection(collections::tags())
        .localization(Localization::new(vec!["en".into()], "en").fallback(true))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
