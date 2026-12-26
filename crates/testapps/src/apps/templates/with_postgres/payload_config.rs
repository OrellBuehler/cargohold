use std::env;

use cargohold::{
    AdminConfig, Config, TypescriptConfig, UploadConfig, postgres, richtext::lexical,
    sharp_transformer,
};

use crate::apps::templates::with_postgres::{
    collections::{media, users},
    migrations,
};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users::users())
        .collection(media::media())
        .editor(lexical())
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([sharp_transformer()]))
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default())
            .migrations(migrations::all())
            .migration_dir("src/apps/templates/with_postgres/migrations"))
        .upload(UploadConfig::new().transformers([sharp_transformer()]))
}
