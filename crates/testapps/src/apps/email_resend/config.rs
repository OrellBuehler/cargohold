use cargohold::{Config, TypescriptConfig};

// Not ported yet: email (resendAdapter), email-resend/config.ts:22
pub fn config(config: Config) -> Config {
    config.typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
