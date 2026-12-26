pub mod closure;
pub mod components;
pub mod emit;
pub mod graph;
pub mod instrument;
pub mod json;
pub mod merge;
pub mod migrations;
pub mod module;
pub mod output;
pub mod packages;
pub mod project;
pub mod rust;
pub mod shapes;
pub mod tool;
pub mod translate;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T, E = Error> = std::result::Result<T, E>;
