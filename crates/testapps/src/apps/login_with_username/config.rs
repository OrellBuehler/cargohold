use cargohold::{Auth, Collection, CollectionAdmin, Config, LoginWithUsername, TypescriptConfig};

fn users() -> Collection {
    Collection::new("users")
        .auth(Auth::new().login_with_username(LoginWithUsername {
            require_email: false,
            allow_email_login: false,
            ..LoginWithUsername::default()
        }))
        .versions(false)
}

fn login_with_either() -> Collection {
    Collection::new("login-with-either")
        .auth(Auth::new().login_with_username(LoginWithUsername {
            require_email: false,
            allow_email_login: true,
            require_username: false,
        }))
        .versions(false)
}

fn require_email() -> Collection {
    Collection::new("require-email")
        .auth(Auth::new().login_with_username(LoginWithUsername {
            require_email: true,
            allow_email_login: false,
            ..LoginWithUsername::default()
        }))
        .admin(CollectionAdmin::new().use_as_title("email"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .collection(users())
        .collection(login_with_either())
        .collection(require_email())
}
