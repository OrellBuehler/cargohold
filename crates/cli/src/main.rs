use std::process::ExitCode;

use cargohold_cli::{Panel, run_tool};

const PANEL: Panel = Panel {
    built: include!(concat!(env!("OUT_DIR"), "/built.rs")),
    source: include!(concat!(env!("OUT_DIR"), "/source.rs")),
};

fn main() -> ExitCode {
    run_tool(PANEL)
}
