mod app;
mod guest_orders;
mod seed;

use std::process::ExitCode;

use cargohold::{Config, postgres};

fn config() -> Config {
    let config = app::payload_config::config(Config::new("", postgres("")));
    let endpoints = guest_orders::endpoints();
    endpoints
        .into_iter()
        .fold(config, Config::endpoint)
        .endpoint(seed::endpoint())
}

fn main() -> ExitCode {
    cargohold::run(config)
}
