use std::sync::Arc;

use cargohold_auth::bearer_token;
use cargohold_contracts::{Authenticate, Error, Permission, Permissions, Req, Result, User};
use http::{HeaderValue, header::AUTHORIZATION};

use super::{
    AuthorizeMcpArgs, AuthorizedMcp, McpAccessArgs, McpItem, McpItemKind, McpOauth, OauthTokenArgs,
    Setup, login_token,
};

pub(super) async fn authorize(
    setup: &Setup,
    req: &Req,
    override_access: bool,
    is_http: bool,
) -> Result<AuthorizedMcp> {
    if let Some(authorize) = &setup.options.override_get_authorized_mcp {
        let args = AuthorizeMcpArgs {
            is_http,
            items: setup.items.clone(),
            override_access,
            req: req.clone(),
        };
        return authorize.call(args).await;
    }

    let is_challenged = is_http && setup.has_oauth();
    let user = user(setup, req, is_http).await?;
    if user.is_none() {
        if req.headers.contains_key(AUTHORIZATION) && !is_challenged {
            return Err(Error::unauthorized(&req.i18n));
        }
        if is_challenged {
            return Ok(AuthorizedMcp {
                override_access,
                ..AuthorizedMcp::default()
            });
        }
    }

    let items = if override_access {
        setup.items.clone()
    } else {
        let req = req.with(|parts| parts.user = user.clone());
        let permissions = permissions(&req).await?;
        if !can_use_mcp(setup, &req, Some(&permissions)).await? {
            return Err(Error::forbidden(&req.i18n));
        }
        allowed_items(setup, &req, permissions).await?
    };
    Ok(AuthorizedMcp {
        items,
        override_access,
        user,
    })
}

async fn user(setup: &Setup, req: &Req, is_http: bool) -> Result<Option<User>> {
    let mut headers = req.headers.as_ref().clone();
    headers.insert("disableautologin", HeaderValue::from_static("true"));
    let headers = Arc::new(headers);
    let args = Authenticate {
        headers: headers.clone(),
        can_set_headers: is_http,
    };
    let authenticated = req.cms.operations.auth.authenticate(req.clone(), args);
    let authenticated = authenticated.await?;
    req.response_headers
        .update(|own| own.extend(authenticated.response_headers));
    let mut user = authenticated.user;

    let Some(token) = bearer_token(&headers).filter(|_| user.is_none()) else {
        return Ok(user);
    };
    let authenticate = match &setup.options.oauth {
        McpOauth::Off => None,
        McpOauth::Builtin(oauth) => {
            if oauth.issue_token.is_none() {
                user = login_token::authenticate(req, token).await?;
            }
            oauth.authenticate.as_ref()
        }
        McpOauth::External(oauth) => oauth.authenticate.as_ref(),
    };
    match authenticate.filter(|_| user.is_none()) {
        Some(authenticate) => {
            let args = OauthTokenArgs {
                req: req.clone(),
                token: token.into(),
            };
            authenticate.call(args).await
        }
        None => Ok(user),
    }
}

async fn permissions(req: &Req) -> Result<Arc<Permissions>> {
    let auth = &req.cms.operations.auth;
    let permissions = auth.permissions(req.clone(), Permission::default());
    Ok(Arc::new(permissions.await?))
}

pub(super) async fn can_use_mcp(
    setup: &Setup,
    req: &Req,
    known: Option<&Arc<Permissions>>,
) -> Result<bool> {
    let Some(access) = &setup.options.access else {
        return Ok(true);
    };
    let permissions = match known {
        Some(permissions) => permissions.clone(),
        None => permissions(req).await?,
    };
    let args = McpAccessArgs {
        permissions: Some(permissions),
        req: req.clone(),
        slug: String::new(),
    };
    access.call(args).await
}

async fn allowed_items(
    setup: &Setup,
    req: &Req,
    permissions: Arc<Permissions>,
) -> Result<Vec<Arc<McpItem>>> {
    let mut allowed = Vec::new();
    for item in &setup.items {
        let (access, slug) = match &item.kind {
            McpItemKind::CollectionTool { slug, tool } | McpItemKind::GlobalTool { slug, tool } => {
                (&tool.access, slug.as_str())
            }
            McpItemKind::Tool(tool) => (&tool.access, ""),
            McpItemKind::Prompt(prompt) => (&prompt.access, ""),
            McpItemKind::Resource(resource) => (&resource.access, ""),
        };
        let args = McpAccessArgs {
            permissions: Some(permissions.clone()),
            req: req.clone(),
            slug: slug.into(),
        };
        let is_allowed = match access {
            Some(access) => access.call(args).await?,
            None => true,
        };
        if is_allowed {
            allowed.push(item.clone());
        }
    }
    Ok(allowed)
}
