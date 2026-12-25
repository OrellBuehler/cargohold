use std::sync::Arc;

use cargohold_contracts::db::{DbContext, Migrate, PushSchema};
use cargohold_panel::AdminPanel;

pub use cargohold_app::{default_timezones, sanitize};
pub use cargohold_contracts::*;
pub use cargohold_db_postgres::{IdColumn, Postgres, postgres};
pub use cargohold_files::file_at;
pub use cargohold_http::{Server, Tls, handle, log_to_stderr, read_data, serve};
pub use cargohold_js as js;
pub use cargohold_local_api::{AuthResult, LocalApi};
pub use cargohold_migrate::{
    migrate, migrate_down, migrate_fresh, migrate_refresh, migrate_reset, migrate_status,
};
pub use cargohold_panel::PanelFiles;
pub use cargohold_richtext as richtext;
pub use cargohold_services::{
    ConsoleEmail, DatabaseKv, JobQueue, RedisKv, ResendEmail, RunnableJobs, SmtpEmail, Step, Tick,
    auto_run, console_email, count_runnable_or_active_jobs, database_kv, redis_kv, resend_email,
    smtp_email, steps,
};
pub use cargohold_translations as languages;

pub mod sql {
    pub use cargohold_db_postgres::{
        Column, ColumnDefault, ColumnKind, Comparison, ForeignKey, Index, OnDelete, Operand,
        OperatorHandler, Reference, Schema, Sql, Table, postgres_unaccent,
    };
}

#[derive(Clone, Debug)]
pub enum Start {
    Production,
    Development(PushSchema),
    Command,
}

pub async fn start(config: Config) -> Result<Cms> {
    start_with(config, Start::Production).await
}

pub async fn start_with(config: Config, mode: Start) -> Result<Cms> {
    if config.settings.secret.is_empty() {
        return Err(Error::configuration(
            "InvalidConfiguration",
            "missing secret key. A secret key is needed to secure Cargohold.",
        ));
    }
    let (mut config, db) = sanitize(config).await?;
    let graphql = cargohold_graphql::endpoints(&config);
    config.settings.endpoints.splice(0..0, graphql);
    let config = Arc::new(config);
    let db = db.connect(config.clone()).await?;
    let runs_hooks = !matches!(mode, Start::Command);
    let runs_migrations = matches!(mode, Start::Production) && db.migrations().run_on_start;
    if let Start::Development(push) = mode
        && (push.drop_database || db.migrations().push_in_development)
        && db.push_schema(&DbContext::default(), push).await?.cancelled
    {
        return Err(Error::internal(
            "The tables of the database were not changed, so the app did not start.",
        ));
    }
    let kv = match &config.kv {
        Some(kv) => kv.connect(db.clone()).await?,
        None => database_kv().connect(db.clone()).await?,
    };
    let email = match &config.email {
        Some(email) => email.clone(),
        None => Email(Arc::new(console_email())),
    };
    let cms = Cms::new(CmsParts {
        email: Some(email),
        config,
        db,
        kv,
        operations: Operations {
            read: Arc::new(cargohold_ops_read::Reads),
            write: Arc::new(cargohold_ops_write::Writes),
            versions: Arc::new(cargohold_versions::Versions),
            globals: Arc::new(cargohold_versions::Globals),
            auth: Arc::new(cargohold_auth::Logins),
            files: Arc::new(cargohold_files::Files),
            fields: Arc::new(cargohold_hooks::Fields),
            jobs: Arc::new(JobQueue::default()),
            panel: Arc::new(AdminPanel::new(PanelFiles::from_env()?)),
            data_loader: || Arc::new(cargohold_hooks::Loader::default()),
            ..Operations::default()
        },
    });
    if runs_migrations && migrate(&cms, Migrate::default()).await?.cancelled {
        return Err(Error::internal(
            "The database was changed in development mode, so its migrations did not run and the \
             app did not start.",
        ));
    }
    if !runs_hooks {
        return Ok(cms);
    }
    check_email(&cms);
    if let Some(on_init) = &cms.config.on_init {
        on_init.call(cms.clone()).await?;
    }
    for hook in &cms.config.hooks.after_init {
        hook.call(cms.clone()).await?;
    }
    if let Some(crons) = &cms.config.jobs.auto_run {
        let tick = Tick::new(cms.clone());
        auto_run(&cms, crons, move || tick.clone()).await?;
    }
    Ok(cms)
}

fn check_email(cms: &Cms) {
    let Some(email) = cms.email.clone() else {
        return;
    };
    tokio::spawn(async move {
        if let Err(error) = email.verify().await {
            tracing::error!("Email cannot be sent: {error}");
        }
    });
}
