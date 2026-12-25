use std::sync::Arc;

use cargohold_panel::AdminPanel;

pub use cargohold_app::{default_timezones, sanitize};
pub use cargohold_contracts::*;
pub use cargohold_db_postgres::{Postgres, postgres};
pub use cargohold_http::{Server, Tls, handle, log_to_stderr, read_data, serve};
pub use cargohold_js as js;
pub use cargohold_local_api::{AuthResult, LocalApi};
pub use cargohold_panel::PanelFiles;
pub use cargohold_translations as languages;

pub async fn start(config: Config) -> Result<Cms> {
    if config.settings.secret.is_empty() {
        return Err(Error::configuration(
            "InvalidConfiguration",
            "missing secret key. A secret key is needed to secure Cargohold.",
        ));
    }
    let (config, db) = sanitize(config).await?;
    let config = Arc::new(config);
    let db = db.connect(config.clone()).await?;
    let kv = match &config.kv {
        Some(kv) => kv.connect(db.clone()).await?,
        None => KvAdapter::connect(&Memory, db.clone()).await?,
    };
    let cms = Cms::new(CmsParts {
        email: config.email.clone(),
        config,
        db,
        kv,
        operations: Operations {
            read: Arc::new(cargohold_ops_read::Reads),
            write: Arc::new(cargohold_ops_write::Writes),
            globals: Arc::new(cargohold_versions::Globals),
            auth: Arc::new(cargohold_auth::Logins),
            fields: Arc::new(cargohold_hooks::Fields),
            panel: Arc::new(AdminPanel::new(PanelFiles::from_env()?)),
            data_loader: || Arc::new(cargohold_hooks::Loader::default()),
            ..Operations::default()
        },
    });
    if let Some(on_init) = &cms.config.on_init {
        on_init.call(cms.clone()).await?;
    }
    for hook in &cms.config.hooks.after_init {
        hook.call(cms.clone()).await?;
    }
    Ok(cms)
}
