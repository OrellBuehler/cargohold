use serde::{Deserialize, Serialize};

use crate::{AuthEmailArgs, AuthStrategy, Toggle, macros::model, toggle::toggles};

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Auth {
        cookies: AuthCookies,
        depth: i64 = 0,
        disable_local_strategy: Toggle<DisabledLocalStrategy>,
        forgot_password: ForgotPasswordOptions,
        lock_time: i64 = 600_000,
        login_with_username: Toggle<LoginWithUsername>,
        max_login_attempts: i64 = 5,
        refresh_tokens: Toggle<RefreshTokens>,
        remove_token_from_responses: bool,
        strategies: Vec<AuthStrategy>,
        token_expiration: i64 = 7200,
        #[serde(rename = "useAPIKey")]
        use_api_key: Toggle<ApiKeys>,
        use_sessions: bool = true,
        verify: Toggle<VerifyOptions>,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthCookies {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    pub same_site: SameSite,
    pub secure: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SameSite {
    #[default]
    Lax,
    None,
    Strict,
    #[serde(rename = "")]
    Omitted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DisabledLocalStrategy {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub enable_fields: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub optional_password: bool,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ForgotPasswordOptions {
        expiration: Option<i64>,
        #[serde(rename = "generateEmailHTML")]
        generate_email_html: async fn(AuthEmailArgs) -> String,
        generate_email_subject: async fn(AuthEmailArgs) -> String,
        min_request_interval: i64 = 15_000,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct VerifyOptions {
        #[serde(rename = "generateEmailHTML")]
        generate_email_html: async fn(AuthEmailArgs) -> String,
        generate_email_subject: async fn(AuthEmailArgs) -> String,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoginWithUsername {
    pub allow_email_login: bool,
    pub require_email: bool,
    pub require_username: bool,
}

impl Default for LoginWithUsername {
    fn default() -> Self {
        Self {
            allow_email_login: false,
            require_email: false,
            require_username: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RefreshTokens {
    pub expiration: i64,
}

impl Default for RefreshTokens {
    fn default() -> Self {
        Self {
            expiration: 30 * 24 * 60 * 60,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiKeys {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reveal: bool,
}

toggles!(
    ApiKeys,
    Auth,
    DisabledLocalStrategy,
    LoginWithUsername,
    RefreshTokens,
    VerifyOptions,
);
