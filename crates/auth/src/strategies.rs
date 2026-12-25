use cargohold_contracts::{
    Api, AuthStrategyArgs, Authenticate, Authenticated, Document, DocumentExt, Find, Req, Result,
    Value, Where, db::UpdateOne, document, field,
};
use http::{HeaderMap, header::AUTHORIZATION};

use crate::{
    api_key::{MASKED, last_four},
    extract::{find_token, header},
    keyring::Keyring,
    session::{has_id, sessions},
    token,
    user::{Collection, LOCAL_STRATEGY, by_id, context, id_of, mark},
};

struct Attempt<'a> {
    req: &'a Req,
    args: &'a Authenticate,
}

pub(crate) async fn authenticate(req: Req, args: Authenticate) -> Result<Authenticated> {
    let attempt = Attempt {
        req: &req,
        args: &args,
    };
    let mut headers = HeaderMap::new();
    let mut has_local = false;
    for collection in &req.cms.config.collections {
        let Some(auth) = collection.auth.get() else {
            continue;
        };
        for strategy in &auth.strategies {
            let args = AuthStrategyArgs {
                req: req.clone(),
                headers: args.headers.clone(),
                can_set_headers: args.can_set_headers,
                strategy_name: strategy.name.clone(),
            };
            let result = match strategy.authenticate.call(args).await {
                Ok(result) => result,
                Err(error) => {
                    eprintln!("The login strategy {} failed with {error}", strategy.name);
                    continue;
                }
            };
            let mut own = result.response_headers.unwrap_or_default();
            if !own.is_empty() {
                headers.iter().for_each(|(name, value)| {
                    own.append(name, value.clone());
                });
            }
            headers = own;
            if let Some(user) = result.user {
                let mut user = user.to_document();
                if user.get("_strategy").is_none_or(Value::is_null) {
                    user.insert("_strategy".into(), strategy.name.as_str().into());
                }
                return Ok(Authenticated {
                    user: Some(user.into()),
                    response_headers: headers,
                });
            }
        }
        if auth.use_api_key.is_enabled()
            && let Some(user) = attempt.api_key(collection).await
        {
            return Ok(Authenticated {
                user: Some(user.into()),
                response_headers: HeaderMap::new(),
            });
        }
        has_local |= !auth.disable_local_strategy.is_enabled();
    }
    let user = match has_local {
        true => attempt.token().await,
        false => None,
    };
    Ok(Authenticated {
        user: user.map(Into::into),
        response_headers: headers,
    })
}

fn found(result: Result<Option<Document>>) -> Option<Document> {
    result.unwrap_or_else(|error| {
        eprintln!("Reading the user of a request failed with {error}");
        None
    })
}

impl Attempt<'_> {
    async fn find(
        &self,
        collection: &Collection,
        filter: Where,
        strategy: &str,
    ) -> Result<Option<Document>> {
        let depth = match self.req.api {
            Api::GraphQL => 0,
            Api::Rest | Api::Local => collection.auth.get().map_or(0, |auth| auth.depth),
        };
        let find = Find::new(collection.slug.as_str())
            .filter(filter)
            .limit(1)
            .pagination(false)
            .depth(depth)
            .override_access(true);
        let page = self.req.cms.operations.read.find(self.req.clone(), find);
        Ok(page.await?.docs.into_iter().next().map(|mut user| {
            mark(&mut user, collection, strategy);
            user
        }))
    }

    async fn token(&self) -> Option<Document> {
        let config = &self.req.cms.config;
        let headers = &self.args.headers;
        if let Some(token) = find_token(config, headers, &self.req.method) {
            match self.verified(&token).await {
                Ok(Known::Yes(user)) => return Some(user),
                Ok(Known::SessionEnded) => return None,
                Ok(Known::No) => {}
                Err(error) => eprintln!("Reading the user of a token failed with {error}"),
            }
        }
        if header(headers, "disableautologin") == Some("true") {
            return None;
        }
        found(self.auto_login().await)
    }

    async fn verified(&self, token: &str) -> Result<Known> {
        let config = &self.req.cms.config;
        let Some(claims) = token::verify(&Keyring::of(config)?, token)? else {
            return Ok(Known::No);
        };
        let collection = config.collection(&claims.collection);
        let auth = collection.and_then(|collection| Some((collection, collection.auth.get()?)));
        let Some((collection, auth)) =
            auth.filter(|(_, auth)| !auth.disable_local_strategy.is_enabled())
        else {
            return Ok(Known::No);
        };
        let user = self.find(collection, by_id(&claims.id), LOCAL_STRATEGY);
        let Some(mut user) = user.await? else {
            return Ok(Known::No);
        };
        let is_verified = user.get("_verified") == Some(&Value::Bool(true));
        if auth.verify.is_enabled() && !is_verified {
            return Ok(Known::No);
        }
        if auth.use_sessions {
            let sid = claims.sid.filter(|sid| {
                let sessions = sessions(&user);
                sessions.iter().any(|session| has_id(session, sid))
            });
            let Some(sid) = sid else {
                return Ok(Known::SessionEnded);
            };
            user.insert("_sid".into(), sid.into());
        }
        Ok(Known::Yes(user))
    }

    async fn auto_login(&self) -> Result<Option<Document>> {
        let admin = &self.req.cms.config.admin;
        let Some(login) = admin
            .auto_login
            .as_ref()
            .filter(|login| !login.prefill_only)
        else {
            return Ok(None);
        };
        let given = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());
        let filter = match (given(&login.email), given(&login.username)) {
            (Some(email), _) => field("email").equals(email),
            (None, Some(username)) => field("username").equals(username),
            (None, None) => return Ok(None),
        };
        let slug = admin.user.as_deref().unwrap_or_default();
        let Some(collection) = self.req.cms.config.collection(slug) else {
            return Ok(None);
        };
        self.find(collection, filter, LOCAL_STRATEGY).await
    }

    async fn api_key(&self, collection: &Collection) -> Option<Document> {
        let authorization = header(&self.args.headers, AUTHORIZATION.as_str())?;
        let api_key = authorization
            .strip_prefix(collection.slug.as_str())?
            .strip_prefix(" API-Key ")?;
        found(self.find_by_api_key(collection, api_key).await)
    }

    async fn find_by_api_key(
        &self,
        collection: &Collection,
        api_key: &str,
    ) -> Result<Option<Document>> {
        let indexes = Keyring::of(&self.req.cms.config)?.api_key_indexes(api_key)?;
        let mut filter = field("apiKeyIndex").is_in(indexes);
        let verify = collection.auth.get().map(|auth| &auth.verify);
        if verify.is_some_and(|verify| verify.is_enabled()) {
            filter = filter.and(field("_verified").not_equals(false));
        }
        let Some(mut user) = self.find(collection, filter, "api-key").await? else {
            return Ok(None);
        };
        let shown = last_four(api_key);
        let path = self.req.uri.path().trim_end_matches('/');
        let may_write = self.req.api != Api::GraphQL && !path.ends_with("/validate");
        if may_write && user.text("apiKeyLast4") == Some(MASKED) && shown != MASKED {
            let data = document! { "apiKeyLast4": shown };
            let update = UpdateOne::new(collection.slug.as_str(), data)
                .id(id_of(&user)?)
                .returning(false);
            match self.req.cms.db.update_one(&context(self.req), update).await {
                Ok(_) => {
                    user.insert("apiKeyLast4".into(), shown.into());
                }
                Err(error) => eprintln!("Saving the end of an API key failed with {error}"),
            }
        }
        Ok(Some(user))
    }
}

enum Known {
    Yes(Document),
    SessionEnded,
    No,
}
