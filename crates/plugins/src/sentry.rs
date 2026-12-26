use std::{
    env,
    sync::{Arc, LazyLock},
};

use cargohold_contracts::{
    AfterErrorArgs, Config, Document, Error, Plugin, Req, Result, Value, document, json,
};
use cargohold_js::{Fetch, Header, Prop, fetch, now_ms, random_hex};
use tokio::sync::Semaphore;
use url::Url;

use crate::options::options;

const PROVIDER: &str = "@payloadcms/plugin-sentry/client#AdminErrorBoundary";

static WAITING: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(64)));

options! {
    pub struct SentryOptions {
        capture_errors: Vec<i32>,
        capture_exception: fn(CaptureExceptionArgs) -> String,
        context: async fn(SentryContextArgs) -> Document,
        debug: bool,
        dsn: Option<String>,
        enabled: Option<bool>,
    }
}

#[derive(Clone, Debug)]
pub struct CaptureExceptionArgs {
    pub context: Document,
    pub error: Arc<Error>,
}

#[derive(Clone, Debug)]
pub struct SentryContextArgs {
    pub args: AfterErrorArgs,
    pub default_context: Document,
}

pub fn sentry_plugin(mut options: SentryOptions) -> Plugin {
    if let (None, Some(dsn)) = (&options.capture_exception, &options.dsn) {
        match Dsn::parse(dsn) {
            Some(dsn) => options = options.capture_exception(move |args| dsn.capture(&args)),
            None => tracing::error!("The Sentry DSN is not valid, no errors are sent"),
        }
    }
    let options = Arc::new(options);
    Plugin::new(move |mut config: Config| {
        if options.enabled == Some(false) || options.capture_exception.is_none() {
            return config;
        }
        let admin = std::mem::take(&mut config.settings.admin);
        config.settings.admin = admin.add_component("providers", PROVIDER);
        let options = options.clone();
        config.after_error(move |args: AfterErrorArgs| {
            let options = options.clone();
            async move { after_error(&options, args).await }
        })
    })
    .slug("@payloadcms/plugin-sentry")
}

async fn after_error(options: &SentryOptions, args: AfterErrorArgs) -> Result<()> {
    let error = args.error.clone();
    let status = i32::from(error.status.as_u16());
    let Some(capture) = &options.capture_exception else {
        return Ok(());
    };
    if status < 500 && !options.capture_errors.contains(&status) {
        return Ok(());
    }
    let mut context = default_context(&args);
    if let Some(change) = &options.context {
        let args = SentryContextArgs {
            args,
            default_context: context,
        };
        context = change.call(args).await?;
    }
    let message = error.message.clone();
    let id = capture.call(CaptureExceptionArgs { context, error });
    if options.debug {
        tracing::info!("Captured exception {id} to Sentry, error msg: {message}");
    }
    Ok(())
}

fn default_context(args: &AfterErrorArgs) -> Document {
    let mut extra = Document::new();
    if let Some(collection) = &args.collection {
        extra.insert("errorCollectionSlug".into(), collection.slug.clone().into());
    }
    let mut context = document! { "extra": extra };
    if let Some(user) = user(&args.req) {
        context.insert("user".into(), user.into());
    }
    context
}

fn user(req: &Req) -> Option<Document> {
    let user = req.user.as_ref()?;
    let ip = req.headers.header("X-Forwarded-For").map(Value::from);
    let values = [
        ("id", user.prop("id").cloned()),
        ("collection", Some(user.collection().into())),
        ("email", user.prop("email").cloned()),
        ("ip_address", ip),
        ("username", user.prop("username").cloned()),
    ];
    let values = values.into_iter().filter_map(|(name, value)| {
        let value = value.filter(|value| !value.is_null())?;
        Some((name.to_owned(), value))
    });
    Some(values.collect())
}

struct Dsn {
    dsn: String,
    key: String,
    url: String,
}

impl Dsn {
    fn parse(dsn: &str) -> Option<Self> {
        let mut url = Url::parse(dsn).ok()?;
        let key = url.username().to_owned();
        let (folder, project) = url.path().trim_end_matches('/').rsplit_once('/')?;
        if key.is_empty() || project.is_empty() || !url.has_host() {
            return None;
        }
        let path = format!("{folder}/api/{project}/envelope/");
        url.set_username("").ok()?;
        url.set_password(None).ok()?;
        url.set_path(&path);
        Some(Self {
            dsn: dsn.into(),
            key,
            url: url.into(),
        })
    }

    fn capture(&self, args: &CaptureExceptionArgs) -> String {
        let id = random_hex(16);
        let event = event(&id, args).to_string();
        let header = json!({ "dsn": self.dsn, "event_id": id });
        let item = json!({ "length": event.len(), "type": "event" });
        let auth = format!(
            "Sentry sentry_version=7, sentry_client=cargohold/{}, sentry_key={}",
            env!("CARGO_PKG_VERSION"),
            self.key
        );
        let request = Fetch::new(&self.url)
            .method("POST")
            .set("Content-Type", "application/x-sentry-envelope")
            .set("X-Sentry-Auth", auth)
            .timeout(30_000)
            .body(format!("{header}\n{item}\n{event}\n"));
        if let Ok(place) = WAITING.clone().try_acquire_owned() {
            tokio::spawn(async move {
                let problem = match fetch(request).await {
                    Ok(answer) if answer.is_ok() => None,
                    Ok(answer) => Some(format!("Sentry answered with status {}", answer.status)),
                    Err(error) => Some(error.message.clone()),
                };
                if let Some(problem) = problem {
                    tracing::warn!("An error did not reach Sentry: {problem}");
                }
                drop(place);
            });
        }
        id
    }
}

fn event(id: &str, args: &CaptureExceptionArgs) -> Value {
    let CaptureExceptionArgs { context, error } = args;
    let mut event = document! { "level": "error" };
    event.extend(context.clone());
    let exception = json!({ "type": error.name, "value": error.message });
    event.extend(document! {
        "event_id": id,
        "exception": { "values": [exception] },
        "platform": "native",
        "timestamp": now_ms() / 1000.0,
    });
    for (name, variable) in [
        ("environment", "SENTRY_ENVIRONMENT"),
        ("release", "SENTRY_RELEASE"),
        ("server_name", "SENTRY_NAME"),
    ] {
        if let (None, Ok(value)) = (event.get(name), env::var(variable)) {
            event.insert(name.into(), value.into());
        }
    }
    event.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_go_to_the_project_in_the_dsn() {
        let dsn = Dsn::parse("https://key@errors.example.com/some/folder/42").unwrap();
        assert_eq!(dsn.key, "key");
        assert_eq!(
            dsn.url,
            "https://errors.example.com/some/folder/api/42/envelope/"
        );
        let url = |dsn: &str| Dsn::parse(dsn).map(|dsn| dsn.url);
        let expected = "http://localhost:9000/api/1/envelope/";
        assert_eq!(url("http://key:old@localhost:9000/1").unwrap(), expected);
        assert_eq!(url("https://example.com/1"), None);
        assert_eq!(url("https://key@example.com"), None);
        assert_eq!(url("nothing"), None);
    }
}
