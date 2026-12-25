use cargohold::{
    AdminConfig, AdminRoutes, Auth, AuthStrategy, Collection, CollectionAdmin, Config, Function,
    TypescriptConfig, document, text,
};

use crate::apps::auth_session::test_o_auth_provider;

fn auth_session_users() -> Collection {
    Collection::new("auth-session-users")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .auth(
            Auth::new()
                .disable_local_strategy(true)
                .remove_token_from_responses(true)
                .strategies([AuthStrategy {
                    name: "test-oauth-provider".into(),
                    authenticate: Function::new(
                        test_o_auth_provider::authenticate_test_o_auth_session,
                    ),
                }])
                .use_sessions(false),
        )
        .field(text("name").required())
        .after_logout(test_o_auth_provider::revoke_test_o_auth_session_after_logout)
        .me(test_o_auth_provider::expose_test_o_auth_session_expiration)
        .refresh(test_o_auth_provider::rotate_test_o_auth_session)
}

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .auto_login(false)
                .auto_refresh(false)
                .components(document! {
                    "beforeLogin": ["./TestOAuthLogin/index.js#TestOAuthLogin"],
                    "providers": ["@payloadcms/ui#AuthSessionDebug"],
                })
                .routes(AdminRoutes {
                    inactivity: "/logout-inactivity".into(),
                    login: "/login".into(),
                    ..AdminRoutes::default()
                })
                .user("auth-session-users"),
        )
        .collection(auth_session_users())
        .endpoint(test_o_auth_provider::reset_test_o_auth_session())
        .endpoint(test_o_auth_provider::login_test_o_auth_session())
        .endpoint(test_o_auth_provider::advance_test_o_auth_session_clock())
        .endpoint(test_o_auth_provider::revoke_test_o_auth_session())
        .endpoint(test_o_auth_provider::arm_provider_refresh_barrier())
        .endpoint(test_o_auth_provider::read_provider_refresh_barrier())
        .endpoint(test_o_auth_provider::release_provider_refresh_barrier())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
