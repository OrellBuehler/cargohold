use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    thread,
    time::{Duration, SystemTime},
};

use cargohold_contracts::{Error, Result, Value};

use crate::create::create;

const HELP: &str = "Usage: cargohold <command>

Commands of this tool:
  new <folder>                 Create an app.
  port <Payload app> <folder>  Create an app from a Payload app.
  dev                          Build and start the app, and again after every change of its files.
                               Changes the tables in the database to match the config.
  build                        Build the app for a server.

Every other command runs in the app of this folder:
  cargohold help                List the app's commands.
  cargohold migrate             Run pending migrations.
  cargohold generate:types      Write TypeScript types for the website.
";
pub const WATCHED: &str = "CARGOHOLD_WATCHED";
const PAUSE: Duration = Duration::from_millis(300);

fn project() -> Result<PathBuf> {
    let folder = env::current_dir()?;
    let project = folder
        .ancestors()
        .find(|folder| folder.join("Cargo.toml").exists());
    project.map(Path::to_owned).ok_or_else(|| {
        Error::internal("There is no app here. Create one with: cargohold new <folder>")
    })
}

fn build(project: &Path, options: &[&str]) -> Result<Option<PathBuf>> {
    let output = Command::new("cargo")
        .args(["build", "--message-format=json-render-diagnostics"])
        .args(options)
        .current_dir(project)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| Error::internal(format!("Cannot run cargo: {error}")))?;
    if !output.status.success() {
        return Ok(None);
    }
    let programs: Vec<_> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|message| message["executable"].as_str().map(PathBuf::from))
        .collect();
    match programs.as_slice() {
        [program] => Ok(Some(program.clone())),
        programs => Err(Error::internal(format!(
            "The project in {} has {} programs, but an app has one.",
            project.display(),
            programs.len()
        ))),
    }
}

fn files(folder: &Path, found: &mut Vec<(PathBuf, SystemTime)>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => files(&path, found),
            Ok(metadata) => {
                found.push((path, metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
            Err(_) => {}
        }
    }
}

fn watched(project: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut found = Vec::new();
    files(&project.join("src"), &mut found);
    let entries = fs::read_dir(project).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name();
        let is_setting = name == "Cargo.toml" || name.to_string_lossy().starts_with(".env");
        if is_setting && let Ok(modified) = entry.metadata().and_then(|own| own.modified()) {
            found.push((entry.path(), modified));
        }
    }
    found.sort();
    found
}

fn stop(running: Option<Child>) {
    if let Some(mut child) = running {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn dev(arguments: &[String]) -> Result<ExitCode> {
    let project = project()?;
    let mut running = None;
    loop {
        let before = watched(&project);
        if let Some(program) = build(&project, &[])? {
            stop(running.take());
            let mut command = Command::new(program);
            command.args(["start", "--development"]).args(arguments);
            command.env(WATCHED, "true").stdin(Stdio::piped());
            running = Some(command.current_dir(&project).spawn()?);
        }
        while watched(&project) == before {
            thread::sleep(PAUSE);
            if let Some(child) = &mut running
                && let Some(status) = child.try_wait()?
            {
                eprintln!("The app stopped ({status}). It starts again after the next change.");
                running = None;
            }
        }
    }
}

fn exit_code(success: bool) -> ExitCode {
    match success {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn run_in_app(arguments: &[String]) -> Result<ExitCode> {
    let project = project()?;
    let Some(program) = build(&project, &["--quiet"])? else {
        return Ok(ExitCode::FAILURE);
    };
    let status = Command::new(program)
        .args(arguments)
        .env("CARGOHOLD_PROGRAM", "cargohold")
        .status()?;
    let code = status.code().and_then(|code| u8::try_from(code).ok());
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

fn new(arguments: &[String]) -> Result<ExitCode> {
    let (folder, checkout) = match arguments {
        [folder] => (folder, None),
        [folder, option, checkout] if option == "--checkout" => (folder, Some(Path::new(checkout))),
        _ => return Err(Error::internal("Usage: cargohold new <folder>")),
    };
    let name = create(Path::new(folder), checkout)?;
    println!(
        "Created {name}. Start it with:

  cd {folder}
  docker compose up -d
  cargohold dev"
    );
    Ok(ExitCode::SUCCESS)
}

fn run(arguments: &[String]) -> Result<ExitCode> {
    match arguments.split_first() {
        None => {
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        Some((command, _)) if ["--help", "-h"].contains(&command.as_str()) => {
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        Some((command, rest)) if command == "new" => new(rest),
        #[cfg(feature = "port")]
        Some((command, rest)) if command == "port" => crate::port::port_app(rest),
        Some((command, rest)) if command == "dev" => dev(rest),
        Some((command, [])) if command == "build" => {
            let program = build(&project()?, &["--release", "--locked"])?;
            if let Some(program) = &program {
                println!("{}", program.display());
            }
            Ok(exit_code(program.is_some()))
        }
        Some(_) => run_in_app(arguments),
    }
}

pub fn run_tool() -> ExitCode {
    run(&env::args().skip(1).collect::<Vec<_>>()).unwrap_or_else(|error| {
        eprintln!("{error}");
        ExitCode::FAILURE
    })
}
