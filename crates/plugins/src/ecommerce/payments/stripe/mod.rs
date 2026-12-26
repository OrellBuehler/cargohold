mod confirm;
mod initiate;
mod settlement;

use std::sync::Arc;

use cargohold_contracts::{
    ConditionArgs, Endpoint, FieldAdmin, FieldBuilder, Function, GroupField, IntoFunction, Req,
    Response, Result, Secret, Value, group, json, json_response, text,
};
use cargohold_js::{Js, Prop, read_text};
use http::StatusCode;
use indexmap::IndexMap;

use super::PaymentAdapter;
use crate::{options::options, stripe::Stripe};

const API_VERSION: &str = "2025-03-31.basil";
const INITIATE_API_VERSION: &str = "2025-06-30.preview";

options! {
    pub struct StripeAdapterOptions {
        api_version: Option<String>,
        group_overrides: fn(FieldBuilder<GroupField>) -> FieldBuilder<GroupField>,
        label: Option<String>,
        secret_key: Secret,
        stripe_url: Option<String>,
        webhook_handlers: IndexMap<String, Function<StripeEventArgs, ()>>,
        webhook_secret: Option<Secret>,
    }
}

#[derive(Clone, Debug)]
pub struct StripeEventArgs {
    pub event: Value,
    pub req: Req,
    pub stripe: Stripe,
}

impl StripeAdapterOptions {
    pub fn webhook<M>(
        mut self,
        event: impl Into<String>,
        handler: impl IntoFunction<StripeEventArgs, (), M>,
    ) -> Self {
        let handler = handler.into_function();
        self.webhook_handlers.insert(event.into(), handler);
        self
    }

    fn stripe(&self, api_version: &str) -> Stripe {
        let api_version = self.api_version.as_deref().unwrap_or(api_version);
        let stripe = Stripe::new(&self.secret_key).api_version(api_version);
        match &self.stripe_url {
            Some(url) => stripe.url(url),
            None => stripe,
        }
    }
}

pub fn stripe_adapter(options: StripeAdapterOptions) -> PaymentAdapter {
    let is_stripe = |args: ConditionArgs| args.data.prop("paymentMethod").is("stripe");
    let own = group("stripe")
        .admin(FieldAdmin::new().condition(is_stripe))
        .field(text("customerID").label("Stripe Customer ID"))
        .field(text("paymentIntentID").label("Stripe PaymentIntent ID"));
    let own = match &options.group_overrides {
        Some(change) => change.call(own),
        None => own,
    };
    let label = options.label.clone().filter(|label| !label.is_empty());
    let options = Arc::new(options);
    let (for_initiate, for_confirm) = (options.clone(), options.clone());
    PaymentAdapter::new(
        "stripe",
        own,
        move |args| initiate::initiate(for_initiate.clone(), args),
        move |args| confirm::confirm(for_confirm.clone(), args),
    )
    .endpoint(Endpoint::post("/webhooks", move |req| {
        receive(options.clone(), req)
    }))
    .label(label.unwrap_or_else(|| "Stripe".into()))
}

async fn receive(options: Arc<StripeAdapterOptions>, req: Req) -> Result<Response> {
    let mut status = StatusCode::OK;
    let signature = req.headers.get("stripe-signature").cloned();
    let secret = options.webhook_secret.as_deref();
    let secret = secret.filter(|secret| !secret.is_empty() && !options.secret_key.is_empty());
    if let (Some(secret), Some(signature)) = (secret, signature) {
        let body = read_text(&req).await?;
        let signature = signature.to_str().unwrap_or_default();
        match Stripe::construct_event(&body, signature, secret) {
            Ok(event) => {
                let kind = event.prop("type").to_text();
                if let Some(handler) = options.webhook_handlers.get(&kind) {
                    let stripe = options.stripe(API_VERSION);
                    handler.call(StripeEventArgs { event, req, stripe }).await?;
                }
            }
            Err(error) => {
                tracing::error!("Error constructing Stripe event: {}", error.message);
                status = StatusCode::BAD_REQUEST;
            }
        }
    }
    json_response(status, &json!({ "received": true }))
}
