use cargohold::{
    Access, AccessArgs, AdminConfig, Auth, AuthCookies, AutoLogin, Collection, CollectionAdmin,
    Config, DisabledLocalStrategy, Error, FieldAccessArgs, FieldAdmin, FieldComponents,
    ForgotPasswordOptions, Labels, Result, SameSite, TypescriptConfig, ValidateArgs, Validity,
    array, document, group, json, relationship, rich_text, select, tab, tabs, text, ui,
    unnamed_tab,
};

fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("custom"))
        .auth(
            Auth::new()
                .cookies(AuthCookies {
                    same_site: SameSite::Lax,
                    secure: false,
                    ..AuthCookies::default()
                })
                .depth(0)
                .forgot_password(
                    ForgotPasswordOptions::new()
                        .expiration(300000)
                        .min_request_interval(1),
                )
                .lock_time(600000)
                .max_login_attempts(2)
                .token_expiration(7200)
                .use_api_key(true)
                .verify(false),
        )
        .field(text("adminOnlyField").read_access(admin_only_field_read_access))
        .field(text("restrictedField").read_access(|_| false))
        .field(
            select("roles", ["admin", "editor", "moderator", "user", "viewer"])
                .default_value(json!(["user"]))
                .has_many(true)
                .label("Role")
                .required()
                .save_to_jwt(),
        )
        .field(
            array("loginMetadata")
                .field(text("info"))
                .label("Login Metadata"),
        )
        .field(
            text("namedSaveToJWT")
                .default_value("namedSaveToJWT value")
                .label("Named Save To JWT")
                .save_to_jwt_as("x-custom-jwt-property-name"),
        )
        .field(rich_text("richText"))
        .field(
            group("group").field(
                text("liftedSaveToJWT")
                    .default_value("lifted from group")
                    .label("Lifted Save To JWT")
                    .save_to_jwt_as("x-lifted-from-group"),
            ),
        )
        .field(
            group("groupSaveToJWT")
                .field(
                    text("saveToJWTString")
                        .default_value("nested property")
                        .label("Save To JWT String")
                        .save_to_jwt_as("x-test"),
                )
                .field(
                    text("saveToJWTFalse")
                        .default_value("nested property")
                        .label("Save To JWT False"),
                )
                .label("Group Save To JWT")
                .save_to_jwt_as("x-group"),
        )
        .field(
            tabs()
                .tab(
                    tab("saveToJWTTab")
                        .field(text("test").default_value("yes").save_to_jwt_as("x-field"))
                        .label("Save To JWT Tab")
                        .save_to_jwt(),
                )
                .tab(
                    tab("tabSaveToJWTString")
                        .field(text("includedByDefault").default_value("yes"))
                        .label("Tab Save To JWT String")
                        .save_to_jwt_as("tab-test"),
                )
                .tab(
                    unnamed_tab("No Name")
                        .field(
                            text("tabLiftedSaveToJWT")
                                .default_value("lifted from unnamed tab")
                                .label("Tab Lifted Save To JWT")
                                .save_to_jwt(),
                        )
                        .field(
                            text("unnamedTabSaveToJWTString")
                                .default_value("text")
                                .label("Unnamed Tab Save To JWT String")
                                .save_to_jwt_as("x-tab-field"),
                        )
                        .field(
                            text("unnamedTabSaveToJWTFalse")
                                .default_value("false")
                                .label("Unnamed Tab Save To JWT False"),
                        ),
                ),
        )
        .field(text("custom").label("Custom"))
        .field(
            ui("authDebug")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some("/AuthDebug.js#AuthDebug".into()),
                    ..FieldComponents::default()
                }))
                .label("Auth Debug"),
        )
        .field(text("onlyShowInClientConfigWhenAuthenticated").read_access(|_| true))
        .versions(false)
}

// Not ported yet: auth/config.ts:86
//
// ({ req: { user } }) => {
//   return user?.roles?.includes('admin')
// }
fn admin_only_field_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("auth/config.ts:86"))
}

fn partial_disable_local_strategies() -> Collection {
    Collection::new("partial-disable-local-strategies")
        .auth(Auth::new().disable_local_strategy(DisabledLocalStrategy {
            enable_fields: true,
            ..DisabledLocalStrategy::default()
        }))
        .versions(false)
}

fn disable_local_strategy_password() -> Collection {
    Collection::new("disable-local-strategy-password")
        .auth(Auth::new().disable_local_strategy(true))
        .field(text("password").required())
        .versions(false)
}

fn api_keys() -> Collection {
    Collection::new("api-keys")
        .read_access(api_keys_read_access)
        .auth(Auth::new().disable_local_strategy(true).use_api_key(true))
        .labels(Labels::new("API Key", "API Keys"))
        .versions(false)
}

// Not ported yet: auth/config.ts:282
//
// ({ req: { user } }) => {
//   if (!user) {
//     return false
//   }
//   if (user?.collection === apiKeysSlug) {
//     return {
//       id: {
//         equals: user.id,
//       },
//     }
//   }
//   return true
// }
fn api_keys_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("auth/config.ts:282"))
}

fn password_min_length() -> Collection {
    Collection::new("password-min-length")
        .auth(true)
        .field(text("password").hidden().min_length(8))
        .versions(false)
}

fn password_custom_validate() -> Collection {
    Collection::new("password-custom-validate")
        .auth(true)
        .field(text("password").hidden().validate(password_validate))
        .versions(false)
}

// Not ported yet: auth/config.ts:328
//
// (value: null | string | undefined) =>
// !value || /\d/.test(value) || 'Password must contain a number'
fn password_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("auth/config.ts:328"))
}

fn public_users() -> Collection {
    Collection::new("public-users")
        .auth(Auth::new().use_sessions(false).verify(true))
        .versions(false)
}

fn rotate_secret() -> Collection {
    Collection::new("rotate-secret")
        .read_access(rotate_secret_read_access)
        .auth(Auth::new().disable_local_strategy(true).use_api_key(true))
        .versions(false)
}

// Not ported yet: auth/config.ts:349
//
// ({ req: { user } }) =>
// user?.collection === rotateSecretSlug ? { id: { equals: user.id } } : false
fn rotate_secret_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("auth/config.ts:349"))
}

fn rotate_secret_secondary() -> Collection {
    Collection::new("rotate-secret-secondary")
        .auth(Auth::new().disable_local_strategy(true).use_api_key(true))
        .versions(false)
}

fn rotate_secret_login() -> Collection {
    Collection::new("rotate-secret-login")
        .auth(Auth::new().use_api_key(true))
        .versions(false)
}

fn relations_collection() -> Collection {
    Collection::new("relationsCollection")
        .field(relationship("rel", "users"))
        .field(text("text"))
        .versions(false)
}

fn api_keys_with_field_read_access() -> Collection {
    Collection::new("api-keys-with-field-read-access")
        .auth(Auth::new().disable_local_strategy(true).use_api_key(true))
        .field(
            text("apiKey")
                .create_access(|_| false)
                .read_access(|_| false)
                .update_access(|_| false),
        )
        .labels(Labels::new(
            "API Key With Field Read Access",
            "API Keys With Field Read Access",
        ))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .auto_login(AutoLogin {
                    email: Some("dev@payloadcms.com".into()),
                    password: Some("test".into()),
                    prefill_only: true,
                    ..AutoLogin::default()
                })
                .auto_refresh(true)
                .components(document! {
                    "beforeDashboard": ["./BeforeDashboard.js#BeforeDashboard"],
                    "beforeLogin": ["./BeforeLogin.js#BeforeLogin"],
                    "views": {
                        "create-first-user": {
                            "Component": "./CreateFirstUser.js#CreateFirstUser",
                            "exact": true,
                            "path": "/create-first-user",
                        },
                        "serverFunctions": {
                            "Component": "./server-functions/view/next.js#NextServerFunctionsView",
                            "path": "/server-functions",
                        },
                    },
                })
                .user("users"),
        )
        .collection(users())
        .collection(partial_disable_local_strategies())
        .collection(disable_local_strategy_password())
        .collection(api_keys())
        .collection(password_min_length())
        .collection(password_custom_validate())
        .collection(public_users())
        .collection(rotate_secret())
        .collection(rotate_secret_secondary())
        .collection(rotate_secret_login())
        .collection(relations_collection())
        .collection(api_keys_with_field_read_access())
        .previous_secrets(["old-payload-secret-for-rotation-tests"])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
