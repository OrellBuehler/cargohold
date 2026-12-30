use std::env;

use cargohold::{
    Auth, AuthCookies, Collection, CollectionAdmin, CollectionVersions, Drafts, FieldAdmin,
    SameSite, UrlArgs,
    js::{Js, Prop, When, node_env},
    number, select, text, textarea,
};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(
            Auth::new()
                .cookies(AuthCookies {
                    domain: env::var("COOKIE_DOMAIN").ok().string(),
                    same_site: if node_env() == "production" {
                        SameSite::None
                    } else {
                        SameSite::Lax
                    },
                    secure: node_env() == "production",
                })
                .lock_time(
                    ((env::var("LOCK_MINUTES").ok().truthy_or(10).to_number() * 60.0) * 1000.0)
                        as i64,
                )
                .max_login_attempts((if node_env() == "production" { 5.0 } else { 0.0 }) as i64)
                .token_expiration(
                    (if env::var("SESSION").ok().is("long") {
                        ((7.0 * 24.0) * 60.0) * 60.0
                    } else {
                        7200.0
                    }) as i64,
                )
                .when(env::var("API_KEYS").ok().is("true"), |options| {
                    options.use_api_key(true)
                }),
        )
        .field(text("name").when(node_env() == "production", |options| options.required()))
}

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .description("News of the Corner shop")
                .use_as_title("title")
                .when(env::var("PREVIEW_SECRET").ok().is_truthy(), |options| {
                    options.preview(|args: UrlArgs| {
                        Some(format!(
                            "{}/preview/{}",
                            env::var("SERVER_URL")
                                .ok()
                                .truthy_or("http://localhost:3000")
                                .to_text(),
                            args.data.prop("slug").to_text()
                        ))
                    })
                }),
        )
        .field(
            text("title").when_some(env::var("DEFAULT_TITLE").ok(), |options, value| {
                options.default_value(value)
            }),
        )
        .field(
            text("slug")
                .admin(FieldAdmin::new().description("Part of the address of the Corner shop.")),
        )
        .field(
            select(
                "place",
                [("page", "Page of the Corner shop"), ("letter", "Letter")],
            )
            .admin(FieldAdmin::new().description("Where the Corner shop shows it.")),
        )
        .when(env::var("WITH_PRICES").ok().is_truthy(), |options| {
            options.field(number("price"))
        })
        .when(env::var("DRAFTS").ok().is("off"), |options| {
            options.versions(false)
        })
        .when(!env::var("DRAFTS").ok().is("off"), |options| {
            options.versions(
                CollectionVersions::new()
                    .drafts(Drafts::new().autosave(node_env() == "production")),
            )
        })
}

pub fn notes() -> Collection {
    Collection::new("notes")
        .when(node_env() == "production", |options| {
            options.field(textarea("text"))
        })
        .when(node_env() != "production", |options| {
            options
                .field(textarea("draft"))
                .when(env::var("WITH_PRICES").ok().is_truthy(), |options| {
                    options.field(number("cost"))
                })
        })
}

pub fn reports() -> Collection {
    Collection::new("reports").field(text("reason"))
}

pub fn media() -> Collection {
    Collection::new("media").upload(true)
}
