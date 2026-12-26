use cargohold_contracts::{AfterChangeArgs, EmailMessage, Error, FindById, Result, Value, json};
use cargohold_js::{Js, Prop, addresses};
use cargohold_local_api::LocalApi;

use super::{
    BeforeEmailArgs, Emails, FormBuilderOptions,
    html::{Html, replace_double_curlys},
};

pub(super) async fn send_emails(options: &FormBuilderOptions, forms: &str, args: AfterChangeArgs) {
    let id = args.doc.prop("id").to_text();
    if let Err(error) = try_to_send(options, forms, args).await {
        tracing::error!(
            "Error while sending one or more emails in form submission id: {id}. {error}"
        );
    }
}

async fn try_to_send(
    options: &FormBuilderOptions,
    forms: &str,
    args: AfterChangeArgs,
) -> Result<()> {
    let req = args.req.clone();
    let cms = &req.cms;
    let find = FindById::new(forms, args.data.prop("form").to_id())
        .depth(cms.config.default_depth.max(1))
        .override_access(true)
        .req(&req);
    let form = cms.find_by_id(find).await?;
    let Some(Value::Array(submitted)) = args.data.get("submissionData") else {
        return Err(Error::internal("The submission has no data."));
    };
    let mut variables = submitted.clone();
    let id = args.doc.prop("id").to_text();
    variables.push(json!({ "field": "formSubmissionID", "value": id }));

    let emails = form.as_ref().prop("emails");
    let emails = emails.list().filter(|emails| !emails.is_empty());
    let Some(emails) = emails else {
        tracing::info!("No emails to send.");
        return Ok(());
    };
    let default_address = cms.email.as_ref().map(|email| email.default_from_address());
    let html = Html {
        base_url: cargohold_auth::request_origin(&req),
        variables: Some(&variables),
    };
    let to_message = |email: &Value| {
        let text = |name: &str| {
            let text = email.prop(name).filter(|text| text.is_truthy())?;
            Some(replace_double_curlys(&text.to_text(), &variables))
        };
        let default_to = || {
            let to = options.default_to_email.as_deref().or(default_address)?;
            Some(replace_double_curlys(to, &variables))
        };
        EmailMessage {
            from: text("emailFrom"),
            to: addresses(text("emailTo").or_else(default_to)),
            cc: addresses(text("cc")),
            bcc: addresses(text("bcc")),
            reply_to: text("replyTo").or_else(|| text("emailFrom")),
            subject: text("subject"),
            html: Some(format!(
                "<div>{}</div>",
                html.convert(email.prop("message"))
            )),
            ..EmailMessage::default()
        }
    };
    let mut messages: Vec<_> = emails.iter().map(to_message).collect();
    if let Some(before_email) = &options.before_email {
        let args = BeforeEmailArgs {
            emails: messages,
            submission: args,
        };
        Emails(messages) = before_email.call(args).await?;
    }
    for message in messages {
        let to = message.to.join(", ");
        if let Err(error) = cms.send_email(message).await {
            tracing::error!("Error while sending email to address: {to}. Email not sent. {error}");
        }
    }
    Ok(())
}
