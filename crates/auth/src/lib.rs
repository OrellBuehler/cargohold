mod account;
mod api_key;
mod cookies;
mod encoding;
mod endpoints;
mod extract;
mod keyring;
mod login;
mod password;
mod refresh;
mod register;
mod session;
mod strategies;
mod token;
mod user;

use async_trait::async_trait;
use cargohold_contracts::{
    AuthOperations, Authenticate, Authenticated, HasFirstUser, Login, LoginResult, Logout, Me,
    MeResult, Refresh, RefreshResult, RegisterFirstUser, Req, Result,
};

pub use cookies::{expired_cookie, token_cookie};
pub use endpoints::{endpoints, root_endpoints};
pub use extract::extract_token;
pub use keyring::{Encryption, Keyring};
pub use password::{PasswordHash, hash_password};
pub use refresh::{Redeemed, redeem_refresh_token};
pub use register::{change_password, ensure_username_or_email, register};
pub use session::{AuthToken, NewSession, create_auth_token, revoke_session};

#[derive(Clone, Copy, Debug, Default)]
pub struct Logins;

#[async_trait]
impl AuthOperations for Logins {
    async fn authenticate(&self, req: Req, args: Authenticate) -> Result<Authenticated> {
        strategies::authenticate(req, args).await
    }

    async fn login(&self, req: Req, args: Login) -> Result<LoginResult> {
        login::login(req, args).await
    }

    async fn logout(&self, req: Req, args: Logout) -> Result<bool> {
        account::logout(req, args).await
    }

    async fn me(&self, req: Req, args: Me) -> Result<MeResult> {
        account::me(req, args).await
    }

    async fn refresh(&self, req: Req, args: Refresh) -> Result<RefreshResult> {
        refresh::refresh(req, args).await
    }

    async fn register_first_user(&self, req: Req, args: RegisterFirstUser) -> Result<LoginResult> {
        account::register_first_user(req, args).await
    }

    async fn has_first_user(&self, req: Req, args: HasFirstUser) -> Result<bool> {
        account::has_first_user(req, args).await
    }
}
