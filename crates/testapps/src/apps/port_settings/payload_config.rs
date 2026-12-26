use std::{env, time::Duration};

use cargohold::{
    AdminConfig, AutoLogin, Config, Cors, Global, GraphqlConfig, IdColumn, Origins,
    TypescriptConfig, UploadConfig, Value, document, email,
    js::{Js, When, list_of, node_env, parse_int},
    postgres, redis_kv, resend_email, smtp_email, sqlite,
};

use crate::apps::port_settings::collections;

fn support() -> Global {
    Global::new("support").field(
        email("email").when_some(env::var("SUPPORT_EMAIL").ok(), |options, value| {
            options.default_value(value)
        }),
    )
}

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .when(env::var("AUTO_LOGIN").ok().is("true"), |options| {
                    options.auto_login(AutoLogin {
                        email: Some("dev@example.com".into()),
                        password: Some("test".into()),
                        prefill_only: true,
                        ..AutoLogin::default()
                    })
                })
                .when(!env::var("AUTO_LOGIN").ok().is("true"), |options| {
                    options.auto_login(false)
                })
                .user("users"),
        )
        .collection(collections::users())
        .collection(collections::posts())
        .when(
            ["1", "on", "true"]
                .iter()
                .any(|item| env::var("WITH_NOTES").ok().defined_or("").is(item)),
            |config| config.collection(collections::notes()),
        )
        .when(env::var("WITH_REPORTS").ok().is_truthy(), |config| {
            config.collection(collections::reports())
        })
        .cookie_prefix(env::var("COOKIE_PREFIX").ok().defined_or("shop").to_text())
        .cors(Cors {
            origins: Origins::List(
                [
                    env::var("SERVER_URL")
                        .ok()
                        .truthy_or("http://localhost:3000")
                        .string(),
                    env::var("SHOP_URL").ok().truthy_or("").string(),
                ]
                .into_iter()
                .flatten()
                .filter(|text| !text.is_empty())
                .collect::<Vec<String>>(),
            ),
            headers: Vec::new(),
        })
        .csrf(list_of::<String>(
            env::var("ORIGINS")
                .ok()
                .defined_or("")
                .split(",")
                .list()
                .map(|items| {
                    items
                        .iter()
                        .map(|origin| origin.trimmed().to_json())
                        .collect::<Value>()
                })
                .list()
                .map(|items| {
                    items
                        .iter()
                        .filter(|item| item.is_truthy())
                        .cloned()
                        .collect::<Value>()
                }),
        ))
        .when(env::var("DATABASE_FILE").ok().is_truthy(), |config| {
            config.db(sqlite(env::var("DATABASE_FILE").unwrap_or_default())
                .busy_timeout(Duration::from_millis(5000))
                .id_type(IdColumn::Uuid)
                .push(node_env() != "production")
                .transactions(true))
        })
        .when(!env::var("DATABASE_FILE").ok().is_truthy(), |config| {
            config.db(postgres(env::var("DATABASE_URL").unwrap_or_default())
                .max_connections(parse_int(env::var("CONNECTIONS").ok().truthy_or("10"), 10) as usize)
                .push(node_env() != "production"))
        })
        .debug(node_env() != "production")
        .default_depth(env::var("DEPTH").ok().to_number().truthy_or(1).to_number() as i64)
        .when(env::var("RESEND_API_KEY").ok().is_truthy(), |config| {
            config.email(resend_email(
                env::var("RESEND_API_KEY").unwrap_or_default(),
                "shop@example.com",
                "Shop",
            ))
        })
        .when(!env::var("RESEND_API_KEY").ok().is_truthy(), |config| {
            config.email(
                smtp_email(
                    env::var("MAIL_FROM")
                        .ok()
                        .truthy_or("shop@example.com")
                        .to_text(),
                    "Shop",
                )
                .skip_verify(node_env() != "production")
                .when(env::var("SMTP_USER").ok().is_truthy(), |options| {
                    options.credentials(
                        env::var("SMTP_USER").unwrap_or_default(),
                        env::var("SMTP_PASSWORD").unwrap_or_default(),
                    )
                })
                .when_some(env::var("SMTP_HOST").ok(), |options, value| {
                    options.host(value)
                })
                .port(env::var("SMTP_PORT").ok().to_number() as u16)
                .secure(env::var("SMTP_SECURE").ok().is("true")),
            )
        })
        .graphql(
            GraphqlConfig::new()
                .disable(node_env() == "production")
                .max_complexity(
                    (if node_env() == "production" {
                        500.0
                    } else {
                        5000.0
                    }) as i64,
                ),
        )
        .kv(redis_kv().key_prefix("shop:").url(
            env::var("REDIS_URL")
                .ok()
                .truthy_or("redis://localhost:6379")
                .to_text(),
        ))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .server_url(
            env::var("SERVER_URL")
                .ok()
                .truthy_or("http://localhost:3000")
                .to_text(),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().limits(
            document! { "fileSize": (env::var("UPLOAD_MB").ok().defined_or(5).to_number() * 1000000.0)
            .to_json()
            .unwrap_or_default() },
        ))
        .when(env::var("SUPPORT_EMAIL").ok().is_truthy(), |config| {
            config.global(support())
        })
}
