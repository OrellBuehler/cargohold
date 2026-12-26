mod app;

use std::{env, process::ExitCode};

use cargohold::{Config, postgres};

fn config() -> Config {
    let secret = env::var("PAYLOAD_SECRET").unwrap_or_default();
    let url = env::var("DATABASE_URL").unwrap_or_default();
    app::config(Config::new(secret, postgres(url)))
}

fn main() -> ExitCode {
    cargohold::run(config)
}
