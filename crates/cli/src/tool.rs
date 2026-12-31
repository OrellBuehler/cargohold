use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    thread,
    time::{Duration, SystemTime},
};

use cargohold_contracts::{Error, Result, Value};

use crate::{
    create::create,
    panel::{PANEL_DIR, Panel, own_files},
};

const HELP: &str = "Usage: cargohold <command>

Commands of this tool:
  new <folder>                 Create an app.
  port <Payload app> <folder>  Create an app from a Payload app.
  dev                          Build and start the app, and again after every change of its files.
                               Changes the tables in the database to match the config.
  build [options for cargo]    Build the app for a server, with its admin panel.
                               --features otel,sentry builds monitoring in.
  panel                        Build the admin panel only, into target/cargohold-panel/dist.
  --version                    Show the version of this tool.

Every other command runs in the app of this folder:
  cargohold help                List the app's commands.
  cargohold migrate             Run pending migrations.
  cargohold generate:types      Write TypeScript types for the website.
";
const NEW: &str = "Usage: cargohold new <folder>";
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

fn build(project: &Path, options: &[&str], panel: Option<PathBuf>) -> Result<Option<PathBuf>> {
    let output = Command::new("cargo")
        .args(["build", "--message-format=json-render-diagnostics"])
        .args(options)
        .envs(panel.map(|panel| (PANEL_DIR, panel)))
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
    let mut panel = Vec::new();
    own_files(&project.join("panel"), &mut panel);
    found.extend(panel.into_iter().filter_map(|path| {
        let modified = path.metadata().and_then(|own| own.modified()).ok()?;
        Some((path, modified))
    }));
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

fn dev(arguments: &[String], panel: Panel) -> Result<ExitCode> {
    let project = project()?;
    let mut running = None;
    loop {
        let before = watched(&project);
        let panel = panel
            .prepare(&project)
            .inspect_err(|error| eprintln!("{error}"))
            .ok();
        if let Some(program) = build(&project, &[], None)? {
            stop(running.take());
            let mut command = Command::new(program);
            command.args(["start", "--development"]).args(arguments);
            command.env(WATCHED, "true").stdin(Stdio::piped());
            command.envs(panel.map(|panel| (PANEL_DIR, panel)));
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

fn has_own_lock(project: &Path) -> bool {
    let lock = fs::read_to_string(project.join("Cargo.lock"));
    !lock.is_ok_and(|lock| lock.contains("name = \"cargohold-testapps\""))
}

fn exit_code(success: bool) -> ExitCode {
    match success {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn run_in_app(arguments: &[String], panel: Panel) -> Result<ExitCode> {
    let project = project()?;
    let Some(program) = build(&project, &["--quiet"], None)? else {
        return Ok(ExitCode::FAILURE);
    };
    let starts = arguments.first().is_some_and(|command| command == "start");
    let panel = starts.then(|| panel.prepare(&project)).transpose()?;
    let status = Command::new(program)
        .args(arguments)
        .env("CARGOHOLD_PROGRAM", "cargohold")
        .envs(panel.map(|panel| (PANEL_DIR, panel)))
        .status()?;
    let code = status.code().and_then(|code| u8::try_from(code).ok());
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

fn new(arguments: &[String]) -> Result<ExitCode> {
    let (folder, checkout) = match arguments {
        [folder] => (folder, None),
        [folder, option, checkout] if option == "--checkout" => (folder, Some(Path::new(checkout))),
        _ => return Err(Error::internal(NEW)),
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

fn help(arguments: &[String]) -> Option<&'static str> {
    let is_help = |argument: &String| ["--help", "-h"].contains(&argument.as_str());
    let Some((command, rest)) = arguments.split_first() else {
        return Some(HELP);
    };
    if is_help(command) {
        return Some(HELP);
    }
    let help = match command.as_str() {
        "build" | "dev" | "panel" => HELP,
        "new" => NEW,
        #[cfg(feature = "port")]
        "port" => crate::port::USAGE,
        _ => return None,
    };
    rest.iter().any(is_help).then_some(help)
}

fn version(source: &str) -> String {
    let mut parts = Path::new(source)
        .iter()
        .skip_while(|part| *part != "checkouts");
    let commit = parts
        .nth(2)
        .map(|commit| format!(" ({})", commit.to_string_lossy()));
    format!(
        "cargohold {}{}",
        env!("CARGO_PKG_VERSION"),
        commit.unwrap_or_default()
    )
}

fn run(arguments: &[String], panel: Panel) -> Result<ExitCode> {
    if let Some(help) = help(arguments) {
        println!("{}", help.trim_end());
        return Ok(ExitCode::SUCCESS);
    }
    match arguments.split_first() {
        Some((command, _)) if ["--version", "-V"].contains(&command.as_str()) => {
            println!("{}", version(env!("CARGO_MANIFEST_DIR")));
            Ok(ExitCode::SUCCESS)
        }
        Some((command, rest)) if command == "new" => new(rest),
        #[cfg(feature = "port")]
        Some((command, rest)) if command == "port" => crate::port::port_app(rest),
        Some((command, rest)) if command == "dev" => dev(rest, panel),
        Some((command, rest)) if command == "build" => {
            let project = project()?;
            let panel = panel.prepare(&project)?;
            let mut options = vec!["--release"];
            if has_own_lock(&project) {
                options.push("--locked");
            }
            options.extend(rest.iter().map(String::as_str));
            let program = build(&project, &options, Some(panel))?;
            if let Some(program) = &program {
                println!("{}", program.display());
            }
            Ok(exit_code(program.is_some()))
        }
        Some((command, [])) if command == "panel" => {
            println!("{}", panel.prepare(&project()?)?.display());
            Ok(ExitCode::SUCCESS)
        }
        _ => run_in_app(arguments, panel),
    }
}

pub fn run_tool(panel: Panel) -> ExitCode {
    run(&env::args().skip(1).collect::<Vec<_>>(), panel).unwrap_or_else(|error| {
        eprintln!("{}", error.message);
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_of_the_tool_have_a_help() {
        let help = |line: &str| help(&line.split(' ').map(String::from).collect::<Vec<_>>());
        assert_eq!(help("--help"), Some(HELP));
        assert_eq!(help("new -h"), Some(NEW));
        assert_eq!(help("dev --help"), Some(HELP));
        assert_eq!(help("new shop"), None);
        assert_eq!(help("migrate --help"), None);
    }

    #[test]
    fn an_installed_tool_names_its_commit() {
        let version = |source: &str| version(source).replace(env!("CARGO_PKG_VERSION"), "1.2.3");
        let installed = "/home/a/.cargo/git/checkouts/cargohold-1f2e/19eef29/crates/cli";
        assert_eq!(version(installed), "cargohold 1.2.3 (19eef29)");
        assert_eq!(version("/home/a/cargohold/crates/cli"), "cargohold 1.2.3");
    }

    #[test]
    fn the_lock_of_cargohold_is_not_the_one_of_the_app() {
        let project = env::temp_dir().join(format!("cargohold-lock-{}", std::process::id()));
        fs::create_dir_all(&project).expect("folder");
        for (package, is_own) in [("cargohold-testapps", false), ("app", true)] {
            let lock = format!("[[package]]\nname = \"{package}\"\n");
            fs::write(project.join("Cargo.lock"), lock).expect("write");
            assert_eq!(has_own_lock(&project), is_own);
        }
        fs::remove_dir_all(project).expect("remove");
    }
}
