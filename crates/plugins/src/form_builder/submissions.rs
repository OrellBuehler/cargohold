use std::sync::Arc;

use cargohold_contracts::{
    AccessArgs, AfterChangeArgs, BeforeChangeArgs, Collection, CollectionAdmin, Field, FieldAdmin,
    FindById, Operation, Req, ValidateArgs, array, group, number, relationship, text, textarea,
    upload,
};
use cargohold_js::Js;
use cargohold_local_api::LocalApi;

use super::{FormBuilderOptions, emails::send_emails, t, uploads::handle_uploads};

pub(super) fn is_admin_user(req: &Req) -> bool {
    let user = req.user.as_ref();
    user.is_some_and(|user| req.cms.config.admin.user.as_deref() == Some(user.collection()))
}

pub(super) fn submissions(options: &Arc<FormBuilderOptions>, forms: &str) -> Collection {
    let form_exists = {
        let forms = forms.to_owned();
        move |args: ValidateArgs| {
            let form = FindById::new(forms.as_str(), args.value.to_id())
                .override_access(true)
                .req(&args.req);
            async move {
                let form = args.req.cms.find_by_id(form).await;
                form.is_err().then(|| {
                    "Cannot create this submission because this form does not exist.".to_owned()
                })
            }
        }
    };
    let has_value = |args: ValidateArgs| {
        let is_missing = args.value.is_undefined();
        is_missing.then(|| "This field is required.".to_owned())
    };

    let mut collection = Collection::new("form-submissions")
        .admin(CollectionAdmin::new().enable_rich_text_relationship(false))
        .create_access(|_| true)
        .read_access(|args: AccessArgs| is_admin_user(&args.req))
        .update_access(|_| false)
        .field(relationship("form", forms).required().validate(form_exists))
        .field(
            array("submissionData")
                .field(text("field").required())
                .field(textarea("value").required().validate(has_value)),
        );

    if !options.upload_collections.is_empty() {
        collection = collection.field(
            array("submissionUploads")
                .field(text("field").required())
                .field(
                    upload("value", options.upload_collections.clone())
                        .has_many(true)
                        .required(),
                ),
        );
        let (options, forms) = (options.clone(), forms.to_owned());
        collection = collection.before_change(move |args: BeforeChangeArgs| {
            let (options, forms) = (options.clone(), forms.clone());
            async move { handle_uploads(&options, &forms, args).await }
        });
    }
    if options.has("payment") {
        collection = collection.field(payment());
    }
    let handle_payment = options.handle_payment.clone();
    collection = collection.before_change(move |args: BeforeChangeArgs| {
        let handle_payment = handle_payment.clone();
        async move {
            match (args.operation, handle_payment) {
                (Operation::Create, Some(handle_payment)) => handle_payment.call(args).await,
                _ => Ok(None),
            }
        }
    });
    let (own, forms) = (options.clone(), forms.to_owned());
    collection = collection.after_change(move |args: AfterChangeArgs| {
        let (options, forms) = (own.clone(), forms.clone());
        async move {
            if args.operation == Operation::Create {
                send_emails(&options, &forms, args).await;
            }
        }
    });
    match &options.form_submission_overrides {
        Some(change) => change.call(collection),
        None => collection,
    }
}

fn payment() -> Field {
    group("payment")
        .field(text("field").label(t!("field")))
        .field(text("status").label(t!("paymentStatus")))
        .field(number("amount").admin(FieldAdmin::new().description(t!("amountInCents"))))
        .field(text("paymentProcessor"))
        .field(
            group("creditCard")
                .field(text("token").label(t!("token")))
                .field(text("brand").label(t!("brand")))
                .field(text("number").label(t!("numberSingular")))
                .label(t!("creditCard")),
        )
        .into()
}
