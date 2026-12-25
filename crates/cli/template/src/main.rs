mod collections;
mod config;
mod migrations;

use std::process::ExitCode;

fn main() -> ExitCode {
    cargohold::run(config::config)
}
