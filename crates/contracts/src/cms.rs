use std::{fmt, ops::Deref, sync::Arc};

use http::{HeaderMap, Method, StatusCode};

use crate::{
    Api, Context, Database, Email, EmailMessage, Error, FallbackLocale, FollowUps, KvStore, Locale,
    Localization, Operations, Outcome, Req, ReqParts, RequestBody, RequestOptions, ResponseHeaders,
    Result, SanitizedCollection, SanitizedConfig, SanitizedGlobal, TransactionId, User, Value,
    WITHOUT_HEADERS,
};

#[derive(Clone)]
pub struct Cms {
    parts: Arc<CmsParts>,
    follow_ups: FollowUps,
}

pub struct CmsParts {
    pub config: Arc<SanitizedConfig>,
    pub db: Arc<dyn Database>,
    pub email: Option<Email>,
    pub kv: Arc<dyn KvStore>,
    pub operations: Operations,
}

impl Cms {
    pub fn new(parts: CmsParts) -> Self {
        Self {
            parts: Arc::new(parts),
            follow_ups: FollowUps::default(),
        }
    }

    pub async fn commit_transaction(&self, id: &TransactionId) -> Result<()> {
        let end = id.state().end;
        let result = match end {
            None => self.db.commit_transaction(id).await,
            Some(Outcome::Saved) => Ok(()),
            Some(_) => Err(Error::lost_transaction()),
        };
        let outcome = end.unwrap_or(match result {
            Ok(()) => Outcome::Saved,
            Err(_) => Outcome::Unknown,
        });
        id.state().end = Some(outcome);
        self.follow_ups.run(Some(id), outcome).await;
        result
    }

    pub async fn rollback_transaction(&self, id: &TransactionId) -> Result<()> {
        let result = self.db.rollback_transaction(id).await;
        id.state().end.get_or_insert(Outcome::RolledBack);
        self.follow_ups.run(Some(id), Outcome::RolledBack).await;
        result
    }

    pub(crate) fn follow_ups(&self) -> &FollowUps {
        &self.follow_ups
    }

    pub async fn send_email(&self, message: EmailMessage) -> Result<Value> {
        match &self.email {
            Some(email) => email.send(message).await,
            None => Ok(Value::Null),
        }
    }

    pub fn collection(&self, slug: &str) -> Result<&Arc<SanitizedCollection>> {
        self.config.collection(slug).ok_or_else(|| {
            Error::api(
                format!("The collection with slug {slug} can't be found."),
                StatusCode::INTERNAL_SERVER_ERROR,
            )
        })
    }

    pub fn global(&self, slug: &str) -> Result<&Arc<SanitizedGlobal>> {
        self.config.global(slug).ok_or_else(|| {
            Error::api(
                format!("The global with slug {slug} can't be found."),
                StatusCode::INTERNAL_SERVER_ERROR,
            )
        })
    }

    pub fn request(&self, options: RequestOptions) -> Req {
        let mut parts = match &options.req {
            Some(req) => ReqParts::clone(req),
            None => self.local_request(),
        };
        parts.marks.remove(WITHOUT_HEADERS);
        if let Some(localization) = &self.config.localization {
            let locale = options
                .locale
                .or_else(|| parts.locale.clone())
                .or_else(|| Some(parts.query.get("locale")?.as_str()?.into()))
                .unwrap_or_else(|| localization.default_locale.as_str().into());
            parts.fallback_locale = Some(resolve_fallback_locale(
                options.fallback_locale,
                &locale,
                localization,
            ));
            parts.locale = Some(locale);
        }
        if let Some(context) = options.context {
            parts.context.extend(context);
        }
        if let Some(user) = options.user {
            parts.user = user;
        }
        parts.user = parts.user.map(|user| match user.get("collection") {
            None | Some(Value::Null) => User::new(
                self.config.admin.user.as_deref().unwrap_or_default(),
                user.to_document(),
            ),
            Some(_) => user,
        });
        Req::new(parts)
    }

    fn local_request(&self) -> ReqParts {
        ReqParts {
            cms: self.clone(),
            api: Api::Local,
            method: Method::GET,
            uri: self.config.server_url.parse().unwrap_or_default(),
            headers: Arc::new(HeaderMap::new()),
            query: Arc::default(),
            route_params: Arc::default(),
            user: None,
            locale: None,
            fallback_locale: None,
            i18n: self
                .config
                .i18n
                .language(&self.config.i18n.fallback_language),
            operation: None,
            transaction: None,
            follow_ups: FollowUps::default(),
            context: Context::default(),
            marks: Context::default(),
            response_headers: ResponseHeaders::default(),
            data: None,
            file: None,
            files: Arc::default(),
            is_file_transform: false,
            body: RequestBody::default(),
            data_loader: (self.operations.data_loader)(),
        }
    }
}

impl Deref for Cms {
    type Target = CmsParts;

    fn deref(&self) -> &CmsParts {
        &self.parts
    }
}

impl fmt::Debug for Cms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cms")
    }
}

pub fn resolve_fallback_locale(
    fallback_locale: Option<FallbackLocale>,
    locale: &Locale,
    localization: &Localization,
) -> FallbackLocale {
    let codes = match fallback_locale {
        None if !localization.fallback => return FallbackLocale::Disabled,
        None => {
            let own = locale
                .code()
                .and_then(|code| localization.locale(code))
                .map(|locale| locale.fallback_locale.clone())
                .unwrap_or_default();
            return FallbackLocale::Codes(if own.is_empty() {
                vec![localization.default_locale.clone()]
            } else {
                own
            });
        }
        Some(FallbackLocale::Disabled) => return FallbackLocale::Disabled,
        Some(FallbackLocale::Codes(codes)) => codes,
    };
    let known: Vec<_> = codes
        .into_iter()
        .filter(|code| localization.locale(code).is_some())
        .collect();
    if known.is_empty() {
        FallbackLocale::Disabled
    } else {
        FallbackLocale::Codes(known)
    }
}
