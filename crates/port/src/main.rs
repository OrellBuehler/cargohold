use std::{collections::BTreeMap, path::PathBuf, process::ExitCode};

use cargohold_port::{
    Result,
    output::Target,
    tool::{Port, port},
};
use serde_json::json;

const USAGE: &str = "cargohold-port <folder> [<config>...] --out <folder> [options]

Writes the config of a Payload app as Rust code.

  <folder>             the folder of the app
  <config>             the file that calls buildConfig, found through tsconfig.json by default
  --out <folder>       where the Rust modules go
  --module <path>      the path of that folder as a Rust module, crate::app by default
  --capture <name>     another function that takes the config, like buildConfig
  --data <folder>      also write each config as JSON, to compare with the Rust code
  --panel <folder>     packages/panel of Cargohold, to check the app's admin components with Bun
  --list               write a list of all configs, for several apps in one program
  --app <name>=<path>  an app for the list that is written by hand";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut captures = Vec::new();
    let mut data = None;
    let mut target = Target::new(PathBuf::new());
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("{argument} needs a value"))
        };
        match argument.as_str() {
            "--out" => target.folder = value()?.into(),
            "--module" => target.base = value()?,
            "--capture" => captures.push(value()?),
            "--data" => data = Some(value()?.into()),
            "--panel" => target.panel = Some(value()?.into()),
            "--list" => target.is_list = true,
            "--app" => {
                let app = value()?;
                let (name, path) = app.split_once('=').ok_or("--app needs <name>=<path>")?;
                target.own_apps.push((name.into(), path.into()));
            }
            "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            option if option.starts_with("--") => {
                return Err(format!("Unknown option {option}\n\n{USAGE}").into());
            }
            path => paths.push(path.into()),
        }
    }
    let [root, configs @ ..] = paths.as_slice() else {
        return Err(USAGE.into());
    };
    if target.folder.as_os_str().is_empty() {
        return Err(USAGE.into());
    }
    let ported = port(&Port {
        root: root.clone(),
        configs: configs.to_vec(),
        captures,
        data,
        target,
    })?;
    let left: BTreeMap<_, _> = ported.left.into_iter().collect();
    let summary = json!({ "counts": ported.counts, "left": left });
    println!("{} files, {summary:#}", ported.written.files);
    for item in ported.written.kept {
        println!("kept {item}");
    }
    Ok(())
}
