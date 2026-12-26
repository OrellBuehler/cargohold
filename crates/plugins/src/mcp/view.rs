use std::sync::Arc;

use cargohold_contracts::{ComponentData, ComponentDataArgs, Function, Req, Value, document, json};
use cargohold_js::Js;

use super::{
    McpOauth, Setup,
    login_token::host_of,
    oauth::url_path,
    oauth_server::{Client, Consent},
    seal::unseal,
};

pub(super) const COMPONENT: &str = "@payloadcms/plugin-mcp/rsc#MCPAuthorizeView";

pub(super) fn authorize_view(setup: Arc<Setup>) -> Function<ComponentDataArgs, ComponentData> {
    Function::new(move |args: ComponentDataArgs| {
        let has_server = matches!(setup.options.oauth, McpOauth::Builtin(_));
        let consent = has_server.then(|| consent(&args.req)).flatten();
        let error = args.req.query.get("error").and_then(Value::as_str);
        let error = error.filter(|error| ["forbidden", "invalid-link"].contains(error));
        document! {
            "consent": consent,
            "error": error.unwrap_or("expired"),
        }
    })
}

fn consent(req: &Req) -> Option<Value> {
    let sealed = req.query.get("consent")?.as_str()?;
    let consent: Consent = unseal(req, "consent", Some(sealed))?;
    let client: Client = unseal(req, "client", Some(&consent.client_id))?;
    let user = req.user.as_ref().filter(|user| consent.is_for(user))?;
    let account = user.get("email").filter(|email| !email.is_null());
    let action = url_path(req, &req.cms.config.routes.api, "/mcp/oauth/authorize");
    Some(json!({
        "account": account.unwrap_or(&consent.user_id).to_text(),
        "action": action,
        "clientName": client.name,
        "returnHost": host_of(&consent.redirect_uri),
        "value": sealed,
    }))
}
