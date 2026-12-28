mod dsn;
mod env;
mod log;
#[cfg(feature = "otel")]
mod otel;
#[cfg(any(feature = "otel", feature = "sentry"))]
mod outage;
#[cfg(any(feature = "otel", feature = "sentry"))]
mod panics;
#[cfg(feature = "sentry")]
mod sentry;

use std::sync::Arc;

use cargohold_contracts::db::Database;
use tracing::warn;
use tracing_subscriber::{Layer, Registry, layer::SubscriberExt, util::SubscriberInitExt};

pub use dsn::Dsn;
#[cfg(feature = "otel")]
pub use {opentelemetry::trace::FutureExt, otel::remote_trace};

type BoxedLayer = Box<dyn Layer<Registry> + Send + Sync>;

pub fn log_to_stderr() {
    let layers: Vec<_> = log::layer().into_iter().collect();
    let _ = tracing_subscriber::registry().with(layers).try_init();
}

#[derive(Clone, Debug, Default)]
#[must_use = "call `stop` before the program ends to send what is left"]
pub struct Monitoring {
    #[cfg(feature = "otel")]
    otel: otel::Providers,
    #[cfg(feature = "sentry")]
    sentry: Option<sentry::Sender>,
}

impl Monitoring {
    pub fn start() -> Self {
        #[cfg_attr(not(any(feature = "otel", feature = "sentry")), expect(unused_mut))]
        let mut monitoring = Self::default();
        let mut problems = Vec::new();
        let mut layers = Vec::new();
        #[cfg(feature = "otel")]
        {
            monitoring.otel = otel::Providers::from_env(&mut problems);
            layers.extend(monitoring.otel.layers());
        }
        #[cfg(not(feature = "otel"))]
        for signal in ["TRACES", "METRICS", "LOGS"] {
            if env::is_exported(signal, &mut problems) {
                problems.push(format!(
                    "no {} are sent: this program was built without the feature `otel`",
                    signal.to_lowercase()
                ));
            }
        }
        #[cfg(feature = "sentry")]
        if let Some((layer, sender)) = sentry::from_env(&mut problems) {
            monitoring.sentry = Some(sender);
            layers.push(layer);
        }
        let is_on = !layers.is_empty();
        #[cfg(any(feature = "otel", feature = "sentry"))]
        if is_on {
            panics::report();
        }
        layers.extend(log::layer());
        let started = tracing_subscriber::registry().with(layers).try_init();
        if is_on && started.is_err() {
            problems.push("another log was set up before, so nothing is monitored".into());
        }
        for problem in problems {
            warn!("{problem}");
        }
        monitoring
    }

    pub fn watch(&self, db: &Arc<dyn Database>) {
        #[cfg(feature = "otel")]
        self.otel.watch(db);
        #[cfg(not(feature = "otel"))]
        let _ = db;
    }

    pub async fn stop(&self) {
        #[cfg(feature = "sentry")]
        if let Some(sentry) = &self.sentry {
            sentry.flush().await;
        }
        #[cfg(feature = "otel")]
        self.otel.stop().await;
    }
}
