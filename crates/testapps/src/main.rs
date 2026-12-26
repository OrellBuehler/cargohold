mod apps;
mod calls;
mod control;
mod database;
mod defaults;
mod editors;
mod markdown;
mod recorded;
mod wire;

use std::{
    env,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    thread,
    time::Instant,
};

use cargohold::{
    Config, DatabaseAdapter, Db, Error, IdColumn, MongoDb, Program, Result, SanitizedConfig, Start,
    Value, auto_run, db::PushSchema, json, log_to_stderr, mongodb, postgres, run_command, serve,
    sqlite, start_with,
};
use cargohold_replay::replay;
use tokio::{net::TcpListener, sync::oneshot};

use crate::{
    apps::App,
    control::{Running, control},
    defaults::with_defaults,
    editors::describe_editors,
    markdown::convert_markdown,
    recorded::finish_recorded,
};

const NOT_PORTED: u8 = 3;

#[derive(Default)]
struct Options {
    app: String,
    command: Option<Vec<String>>,
    port: u16,
    is_definition: bool,
    is_markdown: bool,
    print_config: bool,
    recordings: Option<PathBuf>,
    stop_with_stdin: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let mut options = Options::default();
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| Error::internal(format!("{argument} needs a value")))
        };
        match argument.as_str() {
            "--list" => {
                let names: Vec<_> = apps::APPS.iter().map(|(name, _)| name).collect();
                println!("{}", json!(names));
                return Ok(ExitCode::SUCCESS);
            }
            "--sanitize" => {
                finish_recorded()?;
                return Ok(ExitCode::SUCCESS);
            }
            "--cli" => {
                options.command = Some(arguments.by_ref().skip(1).collect());
            }
            "--definition" => options.is_definition = true,
            "--markdown" => options.is_markdown = true,
            "--replay" => options.recordings = Some(value()?.into()),
            "--port" => options.port = value()?.parse()?,
            "--dir" => env::set_current_dir(value()?)?,
            "--config" => options.print_config = true,
            "--stop-with-stdin" => options.stop_with_stdin = true,
            name if !name.starts_with('-') && options.app.is_empty() => options.app = name.into(),
            unknown => return Err(Error::internal(format!("Unknown argument {unknown}"))),
        }
    }
    if let Some(recordings) = &options.recordings {
        return tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(replay_apps(recordings, &options.app));
    }
    if options.is_definition && options.app.is_empty() {
        println!("{}", json!(read_config()?));
        return Ok(ExitCode::SUCCESS);
    }
    let Some((_, app)) = apps::APPS.iter().find(|(name, _)| *name == options.app) else {
        eprintln!("The app {:?} is not ported yet", options.app);
        return Ok(ExitCode::from(NOT_PORTED));
    };
    if options.is_definition {
        println!("{}", json!(app(Config::new("TEST_SECRET", postgres("")))));
        return Ok(ExitCode::SUCCESS);
    }
    if options.is_markdown {
        let config = app(Config::new("TEST_SECRET", postgres("")));
        println!("{}", convert_markdown(with_defaults(&options.app, config))?);
        return Ok(ExitCode::SUCCESS);
    }
    if options.print_config {
        let config = app(Config::new("TEST_SECRET", postgres("")));
        println!("{}", finish(with_defaults(&options.app, config))?);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(arguments) = &options.command {
        let url = env::var("DATABASE_URL").unwrap_or_default();
        let config = with_database(*app, url);
        let program = Program {
            name: "payload".into(),
            description: "Manage and operate a local Payload project.".into(),
            commands: Default::default(),
        };
        return Ok(run_command(
            program,
            with_defaults(&options.app, config),
            arguments,
        ));
    }
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve_app(&options, *app))?;
    Ok(ExitCode::SUCCESS)
}

async fn replay_apps(recordings: &Path, only: &str) -> Result<ExitCode> {
    let mut differences = 0;
    for (name, app) in apps::APPS {
        let file = recordings.join(format!("{name}.jsonl"));
        if (only.is_empty() || only == *name) && file.exists() {
            let config = with_defaults(name, app(Config::new("TEST_SECRET", postgres(""))));
            match replay(config, &file).await {
                Ok(report) => {
                    differences += report.differences();
                    println!("{name}: {report}");
                }
                Err(error) => println!("{name}: {error}\n"),
            }
        }
    }
    Ok(match differences {
        0 => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    })
}

fn finish(config: Config) -> Result<Value> {
    let finished = tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(cargohold::sanitize(config));
    Ok(match finished {
        Ok((config, db)) => {
            let mut answer = describe(&config, &db);
            answer["editors"] = describe_editors(&config).into();
            answer
        }
        Err(error) => json!({ "error": error.to_string() }),
    })
}

fn describe(config: &SanitizedConfig, db: &Db) -> Value {
    let (id_type, allow_id) = (db.default_id_type(), db.allow_id_on_create());
    match cargohold_graphql::print_schema(config, id_type, allow_id) {
        Ok(schema) => json!({ "finished": config, "schema": schema }),
        Err(error) => json!({ "finished": config, "schemaError": error.message }),
    }
}

fn read_config() -> Result<Config> {
    let mut data = String::new();
    std::io::stdin().read_to_string(&mut data)?;
    Ok(serde_json::from_str(&data)?)
}

fn with_database(app: App, url: String) -> Config {
    match env::var("PAYLOAD_DATABASE").unwrap_or_default().as_str() {
        "mongodb" => on(app, mongo(url)),
        "sqlite" => on(app, sqlite(url).auto_increment(true)),
        "sqlite-uuid" => on(app, sqlite(url).id_type(IdColumn::Uuid)),
        "sqlite-uuidv7" => on(app, sqlite(url).id_type(IdColumn::UuidV7)),
        _ => app(Config::new("TEST_SECRET", postgres(url))),
    }
}

fn drops_database() -> bool {
    env::var("PAYLOAD_DROP_DATABASE").is_ok_and(|value| value == "true")
}

fn mongo(url: String) -> MongoDb {
    // Indexes of the previous app can be in the way until the database is dropped
    mongodb(url).ensure_indexes(!drops_database())
}

fn on(app: App, database: impl DatabaseAdapter + Clone + 'static) -> Config {
    app(Config::new("TEST_SECRET", database.clone())).db(database)
}

async fn serve_app(options: &Options, app: App) -> Result<()> {
    log_to_stderr();
    let started = Instant::now();
    let url = env::var("DATABASE_URL").map_err(|_| Error::internal("DATABASE_URL is not set"))?;
    let mode = match drops_database() {
        true => Start::Development(PushSchema {
            drop_database: true,
            ..PushSchema::default()
        }),
        false => Start::Production,
    };
    let db = mongo(url.clone());
    let mut config = with_defaults(&options.app, with_database(app, url));
    let crons = config.settings.jobs.auto_run.take();
    let cms = start_with(config, mode).await?;
    let running = Arc::new(Running::new(&cms, db));
    if let Some(crons) = &crons {
        let running = running.clone();
        auto_run(&cms, crons, move || running.tick()).await?;
    }

    let listener = TcpListener::bind(("127.0.0.1", options.port)).await?;
    let ready = json!({
        "event": "ready",
        "app": options.app,
        "url": format!("http://{}", listener.local_addr()?),
        "startupMs": started.elapsed().as_millis() as u64,
    });
    println!("{ready}");
    std::io::stdout().flush()?;

    let (stop, stopped) = oneshot::channel::<()>();
    let mut keep_running = None;
    if options.stop_with_stdin {
        thread::spawn(move || {
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
            let _ = stop.send(());
        });
    } else {
        keep_running = Some(stop);
    }
    let handler = move |request| {
        let running = running.clone();
        async move { control(&running, request).await }
    };
    serve(listener, handler, async {
        let _ = stopped.await;
    })
    .await?;
    drop(keep_running);
    cms.db.disconnect().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converted_functions_answer_like_the_original() -> Result<()> {
        let (_, app) = apps::APPS
            .iter()
            .find(|(name, _)| *name == "port-samples")
            .unwrap();
        let config = app(Config::new("TEST_SECRET", postgres("")));
        let answers = concat!(env!("CARGO_MANIFEST_DIR"), "/../port/samples/answers.jsonl");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        let report = runtime.block_on(replay(config, Path::new(answers)))?;
        assert_eq!(report.differences(), 0, "{report}");
        Ok(())
    }
}
