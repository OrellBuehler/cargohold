use std::{
    env,
    future::poll_fn,
    io,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    path::Path,
    process::{self, ExitCode},
    sync::Arc,
    task::Poll,
    thread,
};

use async_trait::async_trait;
use cargohold_app::generate_rust_types;
use cargohold_cli::{MigrationStep, Program, Project, write_output};
use cargohold_contracts::{
    Cms, Command, CommandArgs, CommandRuntime, Config, Db, DocumentExt, Error, IdType, PRINTED,
    Result, SanitizedConfig, Value,
    db::{DatabaseAdapter, Migrate, MigrationResult, MigrationStatus, PushSchema},
    json,
};
use cargohold_graphql::print_schema;
use cargohold_http::{Server, Tls};
use cargohold_migrate::{
    migrate, migrate_down, migrate_fresh, migrate_refresh, migrate_reset, migrate_status,
};
use cargohold_monitoring::Monitoring;
use indexmap::IndexMap;
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
    sync::OnceCell,
};
use tracing::{error, warn};

use crate::{Start, connect, finish, handle, start_crons};

struct App {
    config: Arc<SanitizedConfig>,
    db: Db,
    cms: OnceCell<Cms>,
    monitoring: Monitoring,
}

impl App {
    async fn start(&self, mode: Start) -> Result<Cms> {
        let start = || async {
            let cms = connect(self.config.clone(), self.db.clone(), mode).await?;
            self.monitoring.watch(&cms.db);
            Ok(cms)
        };
        self.cms.get_or_try_init(start).await.cloned()
    }
}

#[async_trait]
impl CommandRuntime for App {
    fn config(&self) -> Arc<SanitizedConfig> {
        self.config.clone()
    }

    async fn cms(&self) -> Result<Cms> {
        self.start(Start::Production).await
    }
}

#[async_trait]
impl Project for App {
    fn adapter(&self) -> Arc<dyn DatabaseAdapter> {
        self.db.0.clone()
    }

    async fn migrate(&self, step: MigrationStep, args: Migrate) -> Result<MigrationResult> {
        let cms = self.start(Start::Command).await?;
        match step {
            MigrationStep::Run => migrate(&cms, args).await,
            MigrationStep::Down => migrate_down(&cms).await,
            MigrationStep::Fresh => migrate_fresh(&cms, args).await,
            MigrationStep::Refresh => migrate_refresh(&cms).await,
            MigrationStep::Reset => migrate_reset(&cms).await,
        }
    }

    async fn migration_status(&self) -> Result<Vec<MigrationStatus>> {
        migrate_status(&self.start(Start::Command).await?).await
    }
}

fn start_command() -> Command {
    let text = |description: &str| json!({ "type": "string", "description": description });
    Command::new("Serve the app over HTTP.")
        .help_group("Core commands")
        .optional(
            "port",
            json!({
                "type": "integer",
                "minimum": 0,
                "maximum": u16::MAX,
                "description": "The port to listen on. Defaults to PORT, then 3000.",
            }),
        )
        .optional(
            "hostname",
            json!({
                "type": "string",
                "default": "0.0.0.0",
                "description": "The address to listen on.",
            }),
        )
        .optional(
            "certificate",
            text("PEM file with the certificates for HTTPS."),
        )
        .optional("key", text("PEM file with the private key for HTTPS."))
        .optional(
            "development",
            json!({
                "type": "boolean",
                "default": false,
                "description": "Change the tables to match the config without migrations.",
            }),
        )
}

fn rust_types_command(id_type: IdType) -> Command {
    Command::new("Generate Rust types from the config.")
        .help_group("Core commands")
        .optional(
            "outputFile",
            json!({
                "type": "string",
                "default": "src/generated_types.rs",
                "description": "The file to write the types to.",
            }),
        )
        .handler(move |args: CommandArgs| async move { write_rust_types(&args, id_type) })
}

fn write_rust_types(args: &CommandArgs, id_type: IdType) -> Result<Value> {
    let path = args.args.text("outputFile").unwrap_or_default();
    let types = generate_rust_types(&args.config(), id_type)?;
    write_output(args, "Types", path, &types)
}

fn graphql_command(db: Db) -> Command {
    Command::new("Write the GraphQL schema of the app.")
        .help_group("Core commands")
        .handler(move |args: CommandArgs| {
            let schema = write_schema(&args, &db);
            async move { schema }
        })
}

fn write_schema(args: &CommandArgs, db: &Db) -> Result<Value> {
    let config = args.config();
    let path = env::var("PAYLOAD_GRAPHQL_SCHEMA_PATH")
        .ok()
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| config.graphql.schema_output_file.clone());
    let schema = print_schema(&config, db.default_id_type(), db.allow_id_on_create())?;
    write_output(args, "Schema", &path, &schema)
}

async fn serve(app: &App, args: CommandArgs) -> Result<()> {
    let text = |name: &str| args.args.get(name).and_then(Value::as_str);
    let tls = match (text("certificate"), text("key")) {
        (Some(certificate), Some(key)) => Some(Tls::from_files(certificate, key)?),
        (None, None) => None,
        _ => return Err(Error::internal("HTTPS needs both a certificate and a key.")),
    };
    let port = match args.args.get("port").and_then(Value::as_u64) {
        Some(port) => u16::try_from(port)?,
        None => env::var("PORT").map_or(Ok(3000), |port| port.parse())?,
    };
    let mode = match args.args.get("development") {
        Some(Value::Bool(true)) => Start::Development(PushSchema::default()),
        _ => Start::Production,
    };
    let cms = app.start(mode).await?;
    start_crons(&cms).await?;
    let listener = TcpListener::bind((text("hostname").unwrap_or("0.0.0.0"), port)).await?;
    let address = listener.local_addr()?;
    let scheme = if tls.is_some() { "https" } else { "http" };
    eprintln!("Listening on {scheme}://{address}");
    let server = match tls {
        Some(tls) => Server::default().tls(tls),
        None => Server::default(),
    };
    let handler = move |request| {
        let cms = cms.clone();
        async move { handle(&cms, request).await }
    };
    server.serve(listener, handler, stop_signal()?).await
}

fn stop_signal() -> Result<impl Future<Output = ()>> {
    let mut signals = [
        signal(SignalKind::terminate())?,
        signal(SignalKind::interrupt())?,
    ];
    if env::var_os(cargohold_cli::WATCHED).is_some() {
        thread::spawn(|| {
            let _ = io::copy(&mut io::stdin(), &mut io::sink());
            process::exit(0);
        });
    }
    Ok(poll_fn(move |cx| {
        let is_stopped = signals
            .iter_mut()
            .any(|signal| signal.poll_recv(cx).is_ready());
        if is_stopped {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }))
}

fn check_sentry(config: &Config) {
    let has_plugin = config
        .plugins
        .iter()
        .any(|plugin| plugin.slug.as_deref() == Some("@payloadcms/plugin-sentry"));
    if !cfg!(feature = "sentry") && !has_plugin && env::var_os("SENTRY_DSN").is_some() {
        warn!("no errors are sent to Sentry: this program was built without the feature `sentry`");
    }
}

async fn run_app(
    mut program: Program,
    config: Config,
    arguments: &[String],
    monitoring: Monitoring,
) -> Result<u8> {
    check_sentry(&config);
    let (config, db) = finish(config).await?;
    let app = Arc::new(App {
        config: Arc::new(config),
        db,
        cms: OnceCell::new(),
        monitoring,
    });
    let server = app.clone();
    let start = start_command().handler(move |args: CommandArgs| {
        let app = server.clone();
        async move {
            serve(&app, args)
                .await
                .inspect_err(|error| report_error("the server stopped", error))
        }
    });
    program.commands.insert("start".into(), start);
    let compare = cargohold_compare::command(app.db.default_id_type(), app.db.allow_id_on_create());
    for (name, command) in [
        ("compare", compare),
        ("generate:graphQLSchema", graphql_command(app.db.clone())),
        (
            "generate:rust-types",
            rust_types_command(app.db.default_id_type()),
        ),
    ] {
        program.commands.insert(name.into(), command);
    }
    let exit_code = cargohold_cli::run(&program, app.clone(), arguments).await;
    if let Some(cms) = app.cms.get() {
        cms.db.disconnect().await?;
    }
    Ok(exit_code)
}

fn report_error(what: &str, error: &Error) {
    error!(
        target: PRINTED,
        { "exception.message" = error.message, "exception.type" = &*error.name },
        "{what}: {error}",
    );
}

fn execute(program: Program, config: impl FnOnce() -> Config, arguments: &[String]) -> Result<u8> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let monitoring = {
        let _runtime = runtime.enter();
        Monitoring::start()
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        runtime.block_on(run_app(program, config(), arguments, monitoring.clone()))
    }));
    if let Ok(Err(error)) = &result {
        report_error("the app did not start", error);
    }
    runtime.block_on(monitoring.stop());
    result.unwrap_or_else(|panic| resume_unwind(panic))
}

fn execute_or_report(
    program: Program,
    config: impl FnOnce() -> Config,
    arguments: &[String],
) -> ExitCode {
    execute(program, config, arguments).map_or_else(
        |error| {
            cargohold_cli::report(error, arguments);
            ExitCode::FAILURE
        },
        ExitCode::from,
    )
}

pub fn run_command(program: Program, config: Config, arguments: &[String]) -> ExitCode {
    execute_or_report(program, || config, arguments)
}

pub fn run(config: impl FnOnce() -> Config) -> ExitCode {
    match cargohold_cli::load_env() {
        Ok(None) => {}
        Ok(Some(exit_code)) => return exit_code,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    }
    let mut arguments = env::args();
    let path = arguments.next().unwrap_or_default();
    let name = Path::new(&path).file_stem().unwrap_or_default();
    let name = name.to_string_lossy().into_owned();
    let program = Program {
        name: env::var("CARGOHOLD_PROGRAM").unwrap_or(name),
        description: "Serve, manage and operate this Cargohold project.".into(),
        commands: IndexMap::new(),
    };
    execute_or_report(program, config, &arguments.collect::<Vec<_>>())
}
