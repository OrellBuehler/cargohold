use cargohold_contracts::{
    AuthEmailArgs, Document, DocumentExt, EmailMessage, Function, Origins, Req, Result, document,
};

use crate::{
    extract::header,
    user::{Collection, auth_of},
};

type Text = Function<AuthEmailArgs, String>;

pub fn request_origin(req: &Req) -> String {
    let config = &req.cms.config;
    if !config.server_url.is_empty() {
        return config.server_url.clone();
    }
    let scheme = req.uri.scheme_str().or_else(|| {
        let forwarded = header(&req.headers, "x-forwarded-proto")?;
        forwarded.split(',').next().map(str::trim)
    });
    let scheme = scheme.unwrap_or("http");
    let origin = header(&req.headers, "host").map(|host| format!("{scheme}://{host}"));
    let is_trusted = |origin: &String| match &config.cors.origins {
        Origins::All => false,
        Origins::List(origins) => origins.contains(origin) || config.csrf.contains(origin),
    };
    origin.filter(is_trusted).unwrap_or_else(|| {
        tracing::error!(
            "The origin of the request is not in cors or csrf, so links in emails have no \
             host. Set the server URL in the config."
        );
        String::new()
    })
}

pub(crate) fn admin_url(req: &Req, path: &str) -> String {
    let admin = req.cms.config.routes.admin.trim_end_matches('/');
    let path = format!("{admin}{path}");
    let origin = request_origin(req);
    match crate::extract::origin(&origin) {
        Some(origin) => format!("{origin}{path}"),
        None => path,
    }
}

pub(crate) struct AuthEmail<'a> {
    pub html: Option<&'a Text>,
    pub subject: Option<&'a Text>,
    pub default_html: String,
    pub default_subject: String,
}

pub(crate) async fn send(
    req: &Req,
    user: &Document,
    token: &str,
    email: AuthEmail<'_>,
) -> Result<()> {
    let Some(to) = user.text("email").filter(|to| !to.is_empty()) else {
        return Ok(());
    };
    let args = AuthEmailArgs {
        req: req.clone(),
        token: token.into(),
        user: user.clone(),
    };
    let html = match email.html {
        Some(html) => html.call(args.clone()).await?,
        None => email.default_html,
    };
    let subject = match email.subject {
        Some(subject) => subject.call(args).await?,
        None => email.default_subject,
    };
    let Some(adapter) = &req.cms.email else {
        tracing::info!(
            "Email attempted without being configured. To: '{to}', Subject: '{subject}'"
        );
        return Ok(());
    };
    let (name, address) = (adapter.default_from_name(), adapter.default_from_address());
    let message = EmailMessage {
        from: Some(format!("\"{name}\" <{address}>")),
        to: vec![to.into()],
        subject: Some(subject),
        html: Some(html),
        ..EmailMessage::default()
    };
    adapter.send(message).await?;
    Ok(())
}

pub async fn send_verification_email(
    req: &Req,
    collection: &Collection,
    user: &Document,
    token: &str,
) -> Result<()> {
    let Some(options) = auth_of(collection)?.verify.get() else {
        return Ok(());
    };
    let url = admin_url(req, &format!("/{}/verify/{token}", collection.slug));
    let vars = document! {
        "serverURL": req.cms.config.server_url.as_str(),
        "verificationURL": url,
    };
    let email = AuthEmail {
        html: options.generate_email_html.as_ref(),
        subject: options.generate_email_subject.as_ref(),
        default_html: req.t_with("authentication:newAccountCreated", &vars),
        default_subject: req.t("authentication:verifyYourEmail"),
    };
    send(req, user, token, email).await
}
