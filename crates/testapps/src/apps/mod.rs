mod collections_rest;

use cargohold::Config;

pub type App = fn(Config) -> Config;

pub const APPS: &[(&str, App)] = &[("collections-rest", collections_rest::config)];
