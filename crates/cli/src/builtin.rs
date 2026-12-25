use std::{env, fs, process, sync::Arc};

use cargohold_app::generate_types;
use cargohold_contracts::{
    CommandArgs, CommandOutput, Error, HandleSchedules, Result, RunJobs, Value,
    db::{CreateMigration, Migrate, Prompt},
    json,
};
use cargohold_local_api::LocalApi;

use crate::{MigrationStep, Project, data, prompt::Terminal};

fn pretty(value: &Value) -> Result<String> {
    Ok(serde_json::to_string_pretty(value)?)
}

fn write_types(args: &CommandArgs, project: &dyn Project) -> Result<Value> {
    args.print("Compiling TS types for Collections and Globals...");
    let config = args.config();
    let path = env::var("PAYLOAD_TS_OUTPUT_PATH")
        .ok()
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| config.typescript.output_file.clone());
    let types = generate_types(&config, project.adapter().default_id_type())?;
    write_output(args, "Types", &path, &types)
}

pub fn write_output(args: &CommandArgs, what: &str, path: &str, text: &str) -> Result<Value> {
    let path = std::path::absolute(path)?;
    let is_new = fs::read_to_string(&path).ok().as_deref() != Some(text);
    if is_new {
        fs::write(&path, text)
            .map_err(|error| Error::internal(format!("{error}, open '{}'", path.display())))?;
        args.print(format!("{what} written to {}", path.display()));
    }
    Ok(json!({ "outputFile": path, "written": is_new }))
}

fn version_of(program: &str) -> String {
    let output = process::Command::new(program).arg("--version").output();
    match output {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().into()
        }
        _ => "N/A".into(),
    }
}

fn memory() -> Option<u64> {
    let information = fs::read_to_string("/proc/meminfo").ok()?;
    let total = information
        .lines()
        .find(|line| line.starts_with("MemTotal:"))?;
    let kilobytes: u64 = total.split_whitespace().nth(1)?.parse().ok()?;
    Some(kilobytes.div_ceil(1024))
}

fn info(args: &CommandArgs) -> Value {
    let system = fs::read_to_string("/proc/sys/kernel/version").unwrap_or_default();
    let cores = std::thread::available_parallelism().ok();
    let result = json!({
        "binaries": { "cargo": version_of("cargo"), "rustc": version_of("rustc") },
        "operatingSystem": {
            "architecture": env::consts::ARCH,
            "availableCPUCores": cores,
            "availableMemoryMB": memory(),
            "platform": env::consts::OS,
            "version": system.trim(),
        },
        "packages": [{ "name": "cargohold", "version": env!("CARGO_PKG_VERSION") }],
    });
    if args.is_json {
        return result;
    }
    let show = |value: &Value| match value {
        Value::Null => "N/A".into(),
        Value::String(text) => text.clone(),
        value => value.to_string(),
    };
    let (binaries, system) = (&result["binaries"], &result["operatingSystem"]);
    args.print(format!(
        "
Binaries:
  Cargo: {}
  Rust: {}
Relevant Packages:
  cargohold: {}
Operating System:
  Platform: {}
  Arch: {}
  Version: {}
  Available memory (MB): {}
  Available CPU cores: {}
",
        show(&binaries["cargo"]),
        show(&binaries["rustc"]),
        env!("CARGO_PKG_VERSION"),
        show(&system["platform"]),
        show(&system["architecture"]),
        show(&system["version"]),
        show(&system["availableMemoryMB"]),
        show(&system["availableCPUCores"]),
    ));
    result
}

fn done(args: &CommandArgs, is_cancelled: bool) {
    if !args.is_json {
        args.print(if is_cancelled { "Cancelled." } else { "Done." });
    }
}

fn prompt(args: &CommandArgs) -> Option<Arc<dyn Prompt>> {
    (!args.is_json && Terminal::is_available()).then(|| Arc::new(Terminal) as Arc<dyn Prompt>)
}

async fn create_migration(args: &CommandArgs, project: &dyn Project) -> Result<Value> {
    let text = |name: &str| {
        args.args
            .get(name)
            .and_then(Value::as_str)
            .map(String::from)
    };
    let flag = |name: &str| args.args.get(name) == Some(&Value::Bool(true));
    let create = CreateMigration {
        migration_name: text("migrationName"),
        file: text("file"),
        force_accept_warning: flag("forceAcceptWarning"),
        skip_empty: flag("skipEmpty"),
        prompt: prompt(args),
    };
    let adapter = project.adapter();
    let created = adapter.create_migration(args.config(), create);
    let created = created
        .await
        .map_err(|error| Error::internal(format!("Error creating migration: {}", error.message)))?;
    done(args, !created.created);
    Ok(serde_json::to_value(created)?)
}

async fn migrate(step: MigrationStep, args: &CommandArgs, project: &dyn Project) -> Result<Value> {
    let force_accept_warning = args.args.get("forceAcceptWarning") == Some(&Value::Bool(true));
    let result = project
        .migrate(
            step,
            Migrate {
                force_accept_warning,
                prompt: prompt(args),
            },
        )
        .await?;
    done(args, result.cancelled);
    Ok(serde_json::to_value(result)?)
}

async fn migration_status(args: &CommandArgs, project: &dyn Project) -> Result<Value> {
    let migrations = project.migration_status().await?;
    if !migrations.is_empty() && !args.is_json {
        let names = migrations.iter().map(|migration| migration.name.len());
        let width = names.max().unwrap_or_default().max("Name".len());
        args.print(format!("{:width$}  Batch  Ran", "Name"));
        for migration in &migrations {
            let batch = migration.batch.map(|batch| batch.to_string());
            args.print(format!(
                "{:width$}  {:5}  {}",
                migration.name,
                batch.unwrap_or_default(),
                if migration.ran { "Yes" } else { "No" }
            ));
        }
    }
    done(args, false);
    Ok(serde_json::to_value(migrations)?)
}

async fn run_jobs(args: &CommandArgs) -> Result<()> {
    let cms = args.cms().await?;
    if args.args.get("handleSchedules") == Some(&Value::Bool(true)) {
        let schedules = args.args.clone().into();
        let schedules: HandleSchedules = serde_json::from_value(schedules)?;
        cms.handle_schedules(schedules).await?;
    }
    let jobs: RunJobs = serde_json::from_value(args.args.clone().into())?;
    cms.run(jobs.override_access(true)).await?;
    Ok(())
}

pub(crate) async fn call(
    name: &str,
    args: &CommandArgs,
    project: &dyn Project,
) -> Result<CommandOutput> {
    let result = match name {
        "generate:types" => write_types(args, project)?,
        "info" => info(args),
        "jobs:handle-schedules" => {
            let schedules: HandleSchedules = serde_json::from_value(args.args.clone().into())?;
            args.cms().await?.handle_schedules(schedules).await?;
            return Ok(CommandOutput::default());
        }
        "jobs:run" => {
            run_jobs(args).await?;
            return Ok(CommandOutput::default());
        }
        "migrate" => migrate(MigrationStep::Run, args, project).await?,
        "migrate:create" => create_migration(args, project).await?,
        "migrate:down" => migrate(MigrationStep::Down, args, project).await?,
        "migrate:fresh" => migrate(MigrationStep::Fresh, args, project).await?,
        "migrate:refresh" => migrate(MigrationStep::Refresh, args, project).await?,
        "migrate:reset" => migrate(MigrationStep::Reset, args, project).await?,
        "migrate:status" => migration_status(args, project).await?,
        name => {
            let output = data::call(name, args).await?;
            if let (false, Some(result)) = (args.is_json, &output.result) {
                args.print(pretty(result)?);
            }
            return Ok(output);
        }
    };
    Ok(result.into())
}
