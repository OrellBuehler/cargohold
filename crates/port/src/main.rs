use std::{path::PathBuf, process::ExitCode};

use cargohold_port::{
    Result,
    emit::Emitter,
    graph::Graph,
    instrument::{Captures, instrument},
    output::{Target, edited, summary, write_data, write_modules},
    project::Project,
};
use oxc::allocator::Allocator;

const USAGE: &str = "cargohold-port <folder> <config>... --out <folder> [options]

Writes the config of a Payload app as Rust code.

  <folder>             the folder that holds the app's source
  <config>             the file that calls buildConfig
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
    let mut paths = Vec::new();
    let mut data: Option<PathBuf> = None;
    let mut captures = vec!["buildConfig".to_string()];
    let mut target = Target {
        folder: PathBuf::new(),
        base: "crate::app".into(),
        is_list: false,
        panel: None,
        own_apps: Vec::new(),
    };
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
            path => paths.push(
                PathBuf::from(path)
                    .canonicalize()
                    .map_err(|error| format!("{path}: {error}"))?,
            ),
        }
    }
    let [root, entries @ ..] = paths.as_slice() else {
        return Err(USAGE.into());
    };
    if entries.is_empty() || target.folder.as_os_str().is_empty() {
        return Err(USAGE.into());
    }

    let allocator = Allocator::default();
    let project = Project::load(&allocator, root, entries)?;
    let files = instrument(&project, &Captures(captures));
    let graph = Graph::read(root, entries, files)?;
    for config in &graph.configs {
        if let Some(error) = &config.error {
            eprintln!("{} could not be read: {error}", config.entry.display());
        }
    }
    if graph.configs.iter().all(|config| config.error.is_some()) {
        return Err("No config could be read. Install the app's packages and set the variables it needs in .env, then try again.".into());
    }
    let mut emitted = Emitter::new(&project, &graph, edited(&target)?, &target.base).emit();
    if let Some(folder) = data {
        write_data(&emitted, &folder)?;
    }
    let written = write_modules(&mut emitted, &project, &target)?;
    println!("{} files, {:#}", written.files, summary(&emitted));
    for item in written.kept {
        println!("kept {item}");
    }
    Ok(())
}
