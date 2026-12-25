use cargohold::{Config, TypescriptConfig};

// Not ported yet: email (nodemailerAdapter), email-nodemailer/config.ts:21
pub fn config(config: Config) -> Config {
    config.typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
