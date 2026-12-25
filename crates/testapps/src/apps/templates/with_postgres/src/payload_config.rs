use std::env;

use cargohold::{AdminConfig, Config, TypescriptConfig, postgres, richtext::lexical};

use crate::apps::templates::with_postgres::src::{
    collections::{media, users},
    migrations,
};

// Not ported yet: upload.transformers, src/payload.config.ts:34
pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users::users())
        .collection(media::media())
        .editor(lexical())
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default())
            .migrations(migrations::all())
            .migration_dir("src/apps/templates/with_postgres/src/migrations"))
}
