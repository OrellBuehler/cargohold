use cargohold_auth::{expired_cookie, extract_token, token_cookie};
use cargohold_contracts::{
    Document, ForgotPassword, HasFirstUser, Login, LoginResult, Logout, Me, Refresh, Req,
    ResetPassword, Result, SanitizedCollection, Unlock, Value, VerifyEmail,
};

use super::{Args, CollectionOperation as Operation, to_value};
use crate::execute::Execution;

impl Execution<'_> {
    pub(super) async fn auth(
        &self,
        req: Req,
        collection: &SanitizedCollection,
        operation: Operation,
        args: Args<'_>,
    ) -> Result<Value> {
        let slug = collection.slug.as_str();
        let cms = req.cms.clone();
        let auth = &cms.operations.auth;
        let hides_tokens = collection
            .auth
            .get()
            .is_some_and(|auth| auth.remove_token_from_responses);
        let signed_in = |mut result: LoginResult| {
            let token = result.token.as_deref().unwrap_or_default();
            self.set_cookie(token_cookie(&cms.config, collection, token)?);
            if hides_tokens {
                result.token = None;
                result.refresh_token = None;
            }
            to_value(&result)
        };
        Ok(match operation {
            Operation::ForgotPassword => {
                let args = ForgotPassword::new(slug, args.pick(&["email", "username"]));
                auth.forgot_password(req, args).await?;
                true.into()
            }
            Operation::Initialized => auth
                .has_first_user(req, HasFirstUser::new(slug))
                .await?
                .into(),
            Operation::Login => {
                let data = args.pick(&["email", "password", "username"]);
                signed_in(auth.login(req, Login::new(slug, data).depth(0)).await?)?
            }
            Operation::Logout => {
                let args = Logout::new(slug).all_sessions(args.is_on("allSessions"));
                let result = auth.logout(req, args).await?;
                self.set_cookie(expired_cookie(&cms.config, collection)?);
                result.into()
            }
            Operation::Me => {
                let mut me = Me::new(slug).depth(0);
                me.current_token = extract_token(&req);
                let mut result = auth.me(req, me).await?;
                if hides_tokens {
                    result.token = None;
                }
                to_value(&result)?
            }
            Operation::RefreshToken => {
                let mut refresh = Refresh::new(slug);
                refresh.refresh_token = args.text("refreshToken").map(Into::into);
                let result = auth.refresh(req, refresh).await?;
                let token = &result.refreshed_token;
                self.set_cookie(token_cookie(&cms.config, collection, token)?);
                let mut result = to_value(&result)?;
                if hides_tokens && let Some(result) = result.as_object_mut() {
                    result.retain(|name, _| name != "refreshedToken" && name != "refreshToken");
                }
                result
            }
            Operation::ResetPassword => {
                let data: Document = args.0.clone();
                let args = ResetPassword::new(slug, data).depth(0);
                signed_in(auth.reset_password(req, args).await?)?
            }
            Operation::Unlock => {
                let args = Unlock::new(slug, args.pick(&["email", "username"]));
                auth.unlock(req, args).await?.into()
            }
            _ => {
                let token = args.text("token").unwrap_or_default();
                auth.verify_email(req, VerifyEmail::new(slug, token))
                    .await?
                    .into()
            }
        })
    }
}
