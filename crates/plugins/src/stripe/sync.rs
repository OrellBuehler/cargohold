use std::sync::Arc;

use cargohold_contracts::{
    AfterDeleteArgs, BeforeChangeArgs, BeforeValidateArgs, Document, DocumentExt, Error, Operation,
    Result, Value,
};
use cargohold_js::Js;

use super::{StripeOptions, StripeSync};

type Setup = Arc<(Arc<StripeOptions>, StripeSync)>;

fn is_test() -> bool {
    std::env::var("NODE_ENV").is_ok_and(|mode| mode == "test")
}

fn is_skipped(data: &Document) -> bool {
    data.get("skipSync").is_truthy()
}

pub(super) async fn create(setup: Setup, args: BeforeValidateArgs) -> Result<Document> {
    let (options, sync) = &*setup;
    let BeforeValidateArgs {
        mut data,
        operation,
        ..
    } = args;
    if is_test() {
        data.insert("stripeID".into(), "test".into());
        return Ok(data);
    }
    if is_skipped(&data) {
        options.log(|| "Bypassing collection-level hooks.".into());
        return Ok(data);
    }
    data.insert("skipSync".into(), false.into());
    let is_create = operation == Operation::Create;
    if !is_create && data.get("stripeID").is_truthy() {
        return Ok(data);
    }
    let plural = sync.resource.plural();
    options.log(|| format!("- Creating new '{plural}' resource in Stripe..."));
    let resource = sync.to_stripe(&data);
    let stripe = options.stripe();
    match stripe.call(&sync.method("create"), [resource]).await {
        Ok(created) => {
            let id = created.get("id").to_text();
            options.log(|| {
                format!(
                    "✅ Successfully created new '{plural}' resource in Stripe with ID: '{id}'."
                )
            });
            data.insert("stripeID".into(), id.into());
            data.insert("skipSync".into(), true.into());
        }
        Err(error) if is_create => {
            return Err(Error::internal(format!(
                "Failed to create new '{plural}' resource in Stripe: {}",
                error.message
            )));
        }
        Err(error) => {
            options.log_error(|| format!("- Error creating Stripe document: {}", error.message));
        }
    }
    Ok(data)
}

pub(super) async fn update(setup: Setup, args: BeforeChangeArgs) -> Result<Document> {
    let (options, sync) = &*setup;
    let mut data = args.data;
    if !is_test() && !is_skipped(&data) && args.operation == Operation::Update {
        let id = data.text("stripeID").unwrap_or_default().to_owned();
        if id.is_empty() {
            options.log_error(|| "- There is no Stripe ID for this document, skipping.".into());
        } else {
            options.log(|| format!("- Syncing to Stripe resource with ID: '{id}'..."));
            let changed = [Value::from(&*id), sync.to_stripe(&data)];
            let updated = options.stripe().call(&sync.method("update"), changed).await;
            updated.map_err(|error| {
                let id = args.original_doc.as_deref().and_then(DocumentExt::id);
                Error::internal(format!(
                    "Failed to sync document with ID: '{}' to Stripe: {}",
                    id.map(|id| id.to_string()).unwrap_or_default(),
                    error.message
                ))
            })?;
            options.log(|| format!("✅ Successfully synced Stripe resource with ID: '{id}'."));
        }
    }
    data.insert("skipSync".into(), false.into());
    Ok(data)
}

pub(super) async fn delete(setup: Setup, args: AfterDeleteArgs) -> Result<()> {
    let (options, sync) = &*setup;
    if is_test() {
        return Ok(());
    }
    let id = args.doc.text("stripeID").unwrap_or_default();
    options.log(|| {
        format!(
            "Document with ID: '{}' in collection: '{}' has been deleted, deleting Stripe \
             document with ID: '{id}'...",
            args.id, sync.collection
        )
    });
    let stripe = options.stripe();
    let deleted = async {
        stripe.call(&sync.method("retrieve"), [id.into()]).await?;
        stripe.call(&sync.method("del"), [id.into()]).await
    };
    deleted.await.map_err(|error| {
        Error::internal(format!(
            "Failed to delete Stripe document with ID: '{id}': {}",
            error.message
        ))
    })?;
    options.log(|| format!("✅ Successfully deleted Stripe document with ID: '{id}'."));
    Ok(())
}
