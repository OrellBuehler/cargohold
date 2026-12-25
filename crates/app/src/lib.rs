mod base_fields;
mod labels;

use std::sync::Arc;

use cargohold_contracts::{
    Authorship, Collection, Config, Db, Field, FieldKind, I18nOptions, IdType, Labels, Language,
    Result, SanitizedCollection, SanitizedConfig, Toggle, document,
};
use indexmap::IndexMap;

use crate::base_fields::{auth_fields, authorship_field, timestamp_field, translated};
pub use crate::labels::{format_labels, to_words};

pub async fn sanitize(mut config: Config) -> Result<(SanitizedConfig, Db)> {
    let mut plugins = config.plugins.clone();
    plugins.sort_by_key(|plugin| plugin.order);
    for plugin in plugins {
        config = plugin.apply.call(config).await?;
    }

    let mut settings = config.settings;
    if settings.admin.user.is_none() {
        if !config.collections.iter().any(|one| one.auth.is_enabled()) {
            config.collections.push(default_users());
        }
        settings.admin.user = user_slugs(&config.collections).into_iter().next();
    }
    let users = user_slugs(&config.collections);
    add_languages(&mut settings.i18n);

    let sanitized = SanitizedConfig {
        settings,
        collections: config
            .collections
            .into_iter()
            .map(|collection| Arc::new(sanitize_collection(collection, &users)))
            .collect(),
        globals: config
            .globals
            .into_iter()
            .map(|global| Arc::new(global.into()))
            .collect(),
        blocks: config
            .blocks
            .into_iter()
            .map(|block| Arc::new(block.into()))
            .collect(),
    };
    Ok((sanitized, config.db))
}

fn user_slugs(collections: &[Collection]) -> Vec<String> {
    collections
        .iter()
        .filter(|collection| collection.auth.is_enabled())
        .map(|collection| collection.slug.clone())
        .collect()
}

fn default_users() -> Collection {
    Collection::new("users")
        .auth(true)
        .labels(Labels::new(
            translated("general:user"),
            translated("general:users"),
        ))
        .versions(false)
}

fn add(collection: &mut Collection, field: Field) {
    let mut names = collection.fields.iter().map(|own| own.name());
    if !names.any(|name| name == field.name()) {
        collection.fields.push(field);
    }
}

fn sanitize_collection(mut collection: Collection, users: &[String]) -> SanitizedCollection {
    let authorship = match &collection.authorship {
        Toggle::Unset => Authorship::default(),
        Toggle::Enabled(authorship) => *authorship,
        Toggle::Disabled => Authorship {
            created_by: false,
            updated_by: false,
        },
    };
    if !users.is_empty() {
        for (is_wanted, name) in [
            (authorship.created_by, "createdBy"),
            (authorship.updated_by, "updatedBy"),
        ] {
            if is_wanted {
                add(&mut collection, authorship_field(name, users));
            }
        }
    }
    if collection.timestamps {
        for name in ["updatedAt", "createdAt"] {
            add(&mut collection, timestamp_field(name));
        }
    }
    if let Some(auth) = collection.auth.get().cloned() {
        for field in auth_fields(&auth) {
            add(&mut collection, field);
        }
    }
    if collection.labels.is_none() {
        collection.labels = Some(format_labels(&collection.slug));
    }
    let mut collection = SanitizedCollection::from(collection);
    collection.custom_id_type = collection
        .flattened_fields
        .iter()
        .find(|field| field.name() == Some("id"))
        .map(|field| match field.kind {
            FieldKind::Number(_) => IdType::Number,
            _ => IdType::Text,
        });
    collection
}

fn add_languages(i18n: &mut I18nOptions) {
    if !i18n.supported_languages.is_empty() {
        return;
    }
    let english = Language {
        date_fns_key: "en-US".into(),
        translations: document! {
            "error": {
                "userEmailAlreadyRegistered":
                    "A user with the given email is already registered.",
            },
            "general": {
                "createdAt": "Created At",
                "createdBy": "Created By",
                "email": "Email",
                "successfullyCreated": "{{label}} successfully created.",
                "updatedAt": "Updated At",
                "updatedBy": "Updated By",
                "user": "User",
                "users": "Users",
            },
            "validation": {
                "longerThanMin":
                    "This value must be longer than the minimum length of {{minLength}} characters.",
                "required": "This field is required.",
                "shorterThanMax":
                    "This value must be shorter than the max length of {{maxLength}} characters.",
            },
        },
    };
    i18n.supported_languages = IndexMap::from([("en".into(), Arc::new(english))]);
}

#[cfg(test)]
mod tests {
    use std::{
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use cargohold_contracts::{Memory, Plugin, number, text};

    use super::*;

    #[test]
    fn collections_get_their_defaults() {
        let config = Config::new("secret", Memory)
            .collection(Collection::new("posts").field(text("title")))
            .collection(
                Collection::new("events")
                    .authorship(false)
                    .timestamps(false)
                    .field(number("id")),
            )
            .plugin(Plugin::new(|config: Config| {
                config.collection(Collection::new("users").auth(true))
            }));
        let Poll::Ready(result) =
            pin!(sanitize(config)).poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("not ready");
        };
        let (config, _) = result.unwrap();
        assert_eq!(config.admin.user.as_deref(), Some("users"));

        let names = |slug: &str| -> Vec<_> {
            config
                .collection(slug)
                .unwrap()
                .flattened_fields
                .iter()
                .filter_map(|field| field.name())
                .collect()
        };
        assert_eq!(
            names("posts"),
            ["title", "createdBy", "updatedBy", "updatedAt", "createdAt"]
        );
        assert_eq!(
            names("users")[4..],
            [
                "email",
                "resetPasswordToken",
                "resetPasswordExpiration",
                "salt",
                "hash",
                "resetPasswordRequestedAt",
                "loginAttempts",
                "lockUntil",
                "sessions"
            ]
        );
        assert_eq!(names("events"), ["id"]);
        assert_eq!(
            config.collection("events").unwrap().custom_id_type,
            Some(IdType::Number)
        );
        assert_eq!(config.collection("posts").unwrap().custom_id_type, None);
    }
}
