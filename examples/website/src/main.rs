mod app;
mod revalidate;
mod seed;

use std::process::ExitCode;

use cargohold::{Config, postgres};

fn config() -> Config {
    app::payload_config::config(Config::new("", postgres(""))).endpoint(seed::endpoint())
}

fn main() -> ExitCode {
    cargohold::run(config)
}
