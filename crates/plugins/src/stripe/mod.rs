mod client;
mod rest;
mod sync;
mod webhooks;

use std::sync::Arc;

use cargohold_contracts::{
    AfterDeleteArgs, BeforeChangeArgs, BeforeValidateArgs, Collection, Config, Document, Endpoint,
    Error, FieldAdmin, FieldComponents, Function, IntoFunction, Plugin, Position, Req, Result,
    Secret, Value, checkbox, text, ui,
};
use indexmap::IndexMap;

pub use client::Stripe;

use crate::options::options;

options! {
    pub struct StripeOptions {
        is_test_key: Option<bool>,
        logs: bool,
        rest: Option<StripeRest>,
        stripe_secret_key: Secret,
        stripe_url: Option<String>,
        stripe_webhooks_endpoint_secret: Option<Secret>,
        sync: Vec<StripeSync>,
        webhook_handlers: IndexMap<String, Function<StripeWebhookArgs, ()>>,
        webhooks: async fn(StripeWebhookArgs) -> (),
    }
}

options! {
    pub struct StripeRest {
        access: async fn(Req) -> bool,
        allowed_methods: Vec<String>,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripeResource {
    Customers,
    Products,
}

impl StripeResource {
    pub fn plural(self) -> &'static str {
        match self {
            Self::Customers => "customers",
            Self::Products => "products",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            Self::Customers => "customer",
            Self::Products => "product",
        }
    }
}

#[derive(Clone, Debug)]
pub struct StripeSync {
    pub collection: String,
    pub fields: Vec<(String, String)>,
    pub resource: StripeResource,
}

impl StripeSync {
    pub fn new(collection: impl Into<String>, resource: StripeResource) -> Self {
        Self {
            collection: collection.into(),
            fields: Vec::new(),
            resource,
        }
    }

    pub fn field(mut self, path: impl Into<String>, stripe_property: impl Into<String>) -> Self {
        self.fields.push((path.into(), stripe_property.into()));
        self
    }

    fn to_stripe(&self, data: &Document) -> Value {
        let fields = self.fields.iter().cloned();
        Value::Object(client::synced(data, fields))
    }

    fn of_stripe(&self, data: &Document) -> Document {
        let fields = self.fields.iter().cloned();
        client::synced(data, fields.map(|(path, property)| (property, path)))
    }

    fn method(&self, name: &str) -> String {
        format!("{}.{name}", self.resource.plural())
    }
}

#[derive(Clone, Debug)]
pub struct StripeWebhookArgs {
    pub event: Value,
    pub options: Arc<StripeOptions>,
    pub req: Req,
    pub stripe: Stripe,
}

impl StripeOptions {
    pub fn webhook<M>(
        mut self,
        event: impl Into<String>,
        handler: impl IntoFunction<StripeWebhookArgs, (), M>,
    ) -> Self {
        let handler = handler.into_function();
        self.webhook_handlers.insert(event.into(), handler);
        self
    }

    pub fn stripe(&self) -> Stripe {
        let stripe = Stripe::new(&self.stripe_secret_key);
        match &self.stripe_url {
            Some(url) => stripe.url(url),
            None => stripe,
        }
    }

    fn log(&self, message: impl FnOnce() -> String) {
        if self.logs {
            tracing::info!("{}", message());
        }
    }

    fn log_error(&self, message: impl FnOnce() -> String) {
        if self.logs {
            tracing::error!("{}", message());
        }
    }
}

pub fn stripe_plugin(options: StripeOptions) -> Plugin {
    let options = Arc::new(options);
    Plugin::new(move |mut config: Config| {
        let own = options.clone();
        let webhooks = move |req: Req| webhooks::receive(own.clone(), req);
        config = config.endpoint(Endpoint::post("/stripe/webhooks", webhooks));
        if let Some(rest) = &options.rest {
            check_methods(&rest.allowed_methods)?;
            let own = options.clone();
            let rest = move |req: Req| rest::call(own.clone(), req);
            config = config.endpoint(Endpoint::post("/stripe/rest", rest));
        }
        for collection in &mut config.collections {
            let mut syncs = options.sync.iter();
            if let Some(sync) = syncs.find(|sync| sync.collection == collection.slug) {
                add_fields(collection, &options, sync);
                add_hooks(collection, &options, sync);
            }
        }
        Ok::<_, Error>(config)
    })
    .slug("@payloadcms/plugin-stripe")
}

fn check_methods(methods: &[String]) -> Result<()> {
    let is_wrong = |method: &String| method.trim().is_empty() || method.contains('*');
    if methods.is_empty() || methods.iter().any(is_wrong) {
        return Err(Error::configuration(
            "Error",
            "The Stripe REST endpoint now requires an object with a non-empty allowedMethods \
             array of exact method names.",
        ));
    }
    Ok(())
}

fn add_fields(collection: &mut Collection, options: &StripeOptions, sync: &StripeSync) {
    let sidebar = || FieldAdmin::new().position(Position::Sidebar);
    let mut custom = Document::new();
    if let Some(is_test_key) = options.is_test_key {
        custom.insert("isTestKey".into(), is_test_key.into());
    }
    custom.insert("nameOfIDField".into(), "stripeID".into());
    custom.insert("stripeResourceType".into(), sync.resource.plural().into());
    collection.fields.extend([
        text("stripeID")
            .create_access(|_| false)
            .update_access(|_| false)
            .admin(sidebar().read_only(true))
            .label("Stripe ID")
            .save_to_jwt()
            .into(),
        checkbox("skipSync")
            .create_access(|_| false)
            .update_access(|_| false)
            .admin(sidebar().read_only(true))
            .label("Skip Sync")
            .into(),
        ui("docUrl")
            .admin(
                sidebar()
                    .components(FieldComponents {
                        field: Some("@payloadcms/plugin-stripe/client#LinkToDoc".into()),
                        ..FieldComponents::default()
                    })
                    .custom(custom),
            )
            .into(),
    ]);
}

fn add_hooks(collection: &mut Collection, options: &Arc<StripeOptions>, sync: &StripeSync) {
    let own = Arc::new((options.clone(), sync.clone()));
    let hooks = &mut collection.hooks;
    let setup = own.clone();
    let delete = Function::new(move |args: AfterDeleteArgs| sync::delete(setup.clone(), args));
    hooks.after_delete.push(delete);
    let setup = own.clone();
    let update = Function::new(move |args: BeforeChangeArgs| sync::update(setup.clone(), args));
    hooks.before_change.push(update);
    let create = Function::new(move |args: BeforeValidateArgs| sync::create(own.clone(), args));
    hooks.before_validate.push(create);
}
