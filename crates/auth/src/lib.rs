mod account;
mod api_key;
mod base_access;
mod cookies;
mod encoding;
mod endpoints;
mod extract;
mod fields;
mod keyring;
mod login;
mod mail;
mod password;
mod permissions;
mod recovery;
mod refresh;
mod register;
mod rotate;
mod session;
mod strategies;
mod token;
mod user;

use async_trait::async_trait;
use cargohold_contracts::{
    AuthOperations, Authenticate, Authenticated, CollectionPermissions, DocumentPermission,
    ForgotPassword, GlobalPermission, GlobalPermissions, HasFirstUser, Login, LoginResult, Logout,
    Me, MeResult, Permission, Permissions, Refresh, RefreshResult, RegisterFirstUser, Req,
    ResetPassword, Result, Unlock, VerifyEmail,
};
use cargohold_hooks::reject_write_in_validation;

pub use base_access::{
    can_access_admin, collection_access, global_access, read_collection_version,
    read_collection_versions, read_global_versions,
};
pub use cookies::{expired_cookie, token_cookie};
pub use endpoints::{endpoints, root_endpoints};
pub use extract::{bearer_token, extract_token, without_cross_site_user};
pub use fields::{before_read, fields};
pub use keyring::{Encryption, Keyring};
pub use mail::{request_origin, send_verification_email};
pub use password::{PasswordHash, hash_password};
pub use refresh::{Redeemed, redeem_refresh_token};
pub use register::{change_password, ensure_username_or_email, register};
pub use rotate::{RotateSecret, RotatedSecret, rotate_secret};
pub use session::{AuthToken, NewSession, create_auth_token, revoke_session};
pub use token::claims as fields_to_sign;
pub use user::with_read_access;

#[derive(Clone, Copy, Debug, Default)]
pub struct Logins;

#[async_trait]
impl AuthOperations for Logins {
    async fn authenticate(&self, req: Req, args: Authenticate) -> Result<Authenticated> {
        strategies::authenticate(req, args).await
    }

    async fn login(&self, req: Req, args: Login) -> Result<LoginResult> {
        reject_write_in_validation(&req)?;
        login::login(req, args).await
    }

    async fn logout(&self, req: Req, args: Logout) -> Result<bool> {
        reject_write_in_validation(&req)?;
        account::logout(req, args).await
    }

    async fn me(&self, req: Req, args: Me) -> Result<MeResult> {
        account::me(req, args).await
    }

    async fn refresh(&self, req: Req, args: Refresh) -> Result<RefreshResult> {
        reject_write_in_validation(&req)?;
        refresh::refresh(req, args).await
    }

    async fn register_first_user(&self, req: Req, args: RegisterFirstUser) -> Result<LoginResult> {
        reject_write_in_validation(&req)?;
        account::register_first_user(req, args).await
    }

    async fn forgot_password(&self, req: Req, args: ForgotPassword) -> Result<Option<String>> {
        reject_write_in_validation(&req)?;
        recovery::forgot_password(req, args).await
    }

    async fn reset_password(&self, req: Req, args: ResetPassword) -> Result<LoginResult> {
        reject_write_in_validation(&req)?;
        recovery::reset_password(req, args).await
    }

    async fn unlock(&self, req: Req, args: Unlock) -> Result<bool> {
        reject_write_in_validation(&req)?;
        recovery::unlock(req, args).await
    }

    async fn verify_email(&self, req: Req, args: VerifyEmail) -> Result<bool> {
        reject_write_in_validation(&req)?;
        recovery::verify_email(req, args).await
    }

    async fn permissions(&self, req: Req, _args: Permission) -> Result<Permissions> {
        permissions::permissions(req).await
    }

    async fn document_permissions(
        &self,
        req: Req,
        args: DocumentPermission,
    ) -> Result<CollectionPermissions> {
        permissions::document_permissions(req, args).await
    }

    async fn global_permissions(
        &self,
        req: Req,
        args: GlobalPermission,
    ) -> Result<GlobalPermissions> {
        permissions::global_permissions(req, args).await
    }

    async fn has_first_user(&self, req: Req, args: HasFirstUser) -> Result<bool> {
        account::has_first_user(req, args).await
    }
}
