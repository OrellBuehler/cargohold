use std::sync::Arc;

use cargohold_contracts::{
    Create, DeleteById, Document, DocumentExt, Find, Id, Req, Response, Result, UpdateById, Value,
    field, json, json_response,
};
use cargohold_js::{random_uuid, read_text};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{Stripe, StripeOptions, StripeSync, StripeWebhookArgs};

pub(super) async fn receive(options: Arc<StripeOptions>, req: Req) -> Result<Response> {
    let mut status = StatusCode::OK;
    let signature = req.headers.get("stripe-signature").cloned();
    if let (Some(secret), Some(signature)) = (&options.stripe_webhooks_endpoint_secret, signature) {
        let body = read_text(&req).await?;
        let signature = signature.to_str().unwrap_or_default();
        match Stripe::construct_event(&body, signature, secret) {
            Ok(event) => {
                let stripe = options.stripe();
                tokio::spawn(run(StripeWebhookArgs {
                    event,
                    options,
                    req,
                    stripe,
                }));
            }
            Err(error) => {
                tracing::error!("Error constructing Stripe event: {}", error.message);
                status = StatusCode::BAD_REQUEST;
            }
        }
    }
    json_response(status, &json!({ "received": true }))
}

async fn run(args: StripeWebhookArgs) {
    let options = args.options.clone();
    let kind = args.event["type"].as_str().unwrap_or_default().to_owned();
    options.log(|| {
        let id = args.event["id"].as_str().unwrap_or_default();
        format!("🪝 Received Stripe '{kind}' webhook event with ID: '{id}'.")
    });
    if let Err(error) = sync(&args, &kind).await {
        options.log_error(|| format!("Error handling Stripe event '{kind}': {}", error.message));
    }
    let handlers = [
        &options.webhooks,
        &options.webhook_handlers.get(&kind).cloned(),
    ];
    for handler in handlers.into_iter().flatten() {
        if let Err(error) = handler.call(args.clone()).await {
            tracing::error!("The handler of the Stripe event '{kind}' failed: {error}");
        }
    }
}

async fn sync(args: &StripeWebhookArgs, kind: &str) -> Result<()> {
    let resource = kind.split('.').next().unwrap_or_default();
    let mut syncs = args.options.sync.iter();
    let Some(sync) = syncs.find(|sync| sync.resource.singular() == resource) else {
        return Ok(());
    };
    let action = kind.rsplit('.').next().unwrap_or_default();
    if !matches!(action, "created" | "deleted" | "updated") {
        return Ok(());
    }
    let Value::Object(object) = &args.event["data"]["object"] else {
        return Ok(());
    };
    if object.text("object") != Some(resource) {
        args.options.log(|| {
            format!("- This change occurred on a nested field of {resource}. Nested fields are not yet supported.")
        });
        return Ok(());
    }
    let id = object.text("id").unwrap_or_default();
    match action {
        "deleted" => delete(args, sync, id).await,
        _ => save(args, sync, id, object).await,
    }
}

async fn find(args: &StripeWebhookArgs, slug: &str, name: &str, value: &str) -> Result<Option<Id>> {
    let find = Find::new(slug)
        .depth(0)
        .filter(field(name).equals(value))
        .override_access(true);
    let found = args.req.cms.find_one(find).await?;
    Ok(found.and_then(|found| found.id()))
}

async fn save(
    args: &StripeWebhookArgs,
    sync: &StripeSync,
    stripe_id: &str,
    object: &Document,
) -> Result<()> {
    let slug = sync.collection.as_str();
    let cms = &args.req.cms;
    let options = &args.options;
    let has_accounts = cms.collection(slug)?.auth.is_enabled();
    let mut data = sync.of_stripe(object);
    data.insert("skipSync".into(), true.into());
    data.insert("stripeID".into(), stripe_id.into());
    let mut found = find(args, slug, "stripeID", stripe_id).await?;
    if let (None, true) = (&found, has_accounts) {
        match object.text("email") {
            Some(email) => found = find(args, slug, "email", email).await?,
            None => options.log_error(|| {
                format!("No email was provided from Stripe, cannot create new '{slug}' document.")
            }),
        }
    }
    let Some(id) = found else {
        if has_accounts {
            let password = random_uuid();
            data.insert("password".into(), password.into());
        }
        let create = Create::new(slug, data)
            .disable_verification_email(has_accounts)
            .override_access(true);
        cms.create(create).await?;
        options.log(|| {
            format!("✅ Successfully created new '{slug}' document with Stripe ID: '{stripe_id}'.")
        });
        return Ok(());
    };
    let update = UpdateById::new(slug, id.clone(), data).override_access(true);
    cms.update_by_id(update).await?;
    options.log(|| format!("✅ Successfully updated '{slug}' document with ID: '{id}'."));
    Ok(())
}

async fn delete(args: &StripeWebhookArgs, sync: &StripeSync, stripe_id: &str) -> Result<()> {
    let slug = sync.collection.as_str();
    let options = &args.options;
    let Some(id) = find(args, slug, "stripeID", stripe_id).await? else {
        options.log(|| {
            format!("- Nothing to delete, no document found with Stripe ID: '{stripe_id}'.")
        });
        return Ok(());
    };
    let delete = DeleteById::new(slug, id.clone()).override_access(true);
    args.req.cms.delete_by_id(delete).await?;
    options.log(|| format!("- ✅ Successfully deleted '{slug}' document with ID: '{id}'."));
    Ok(())
}
