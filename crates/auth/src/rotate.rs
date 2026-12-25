use cargohold_contracts::{
    Cms, DocumentExt, Error, Result, Sort,
    db::{DbContext, Find, UpdateOne},
    document, field,
};

use crate::{keyring::Keyring, user::id_of};

#[derive(Clone, Debug)]
pub struct RotateSecret {
    pub old_secret: String,
    pub batch_size: i64,
    pub collections: Option<Vec<String>>,
    pub dry_run: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RotatedSecret {
    pub migrated: usize,
    pub skipped: usize,
}

impl RotateSecret {
    pub fn new(old_secret: impl Into<String>) -> Self {
        Self {
            old_secret: old_secret.into(),
            batch_size: 100,
            collections: None,
            dry_run: false,
        }
    }
}

fn matching_key(keyring: &Keyring, encrypted: &str, index: &str) -> Option<String> {
    let key = keyring.decrypt(encrypted).ok()?;
    (keyring.api_key_index(&key).ok()? == index).then_some(key)
}

pub async fn rotate_secret(cms: &Cms, args: RotateSecret) -> Result<RotatedSecret> {
    let mut result = RotatedSecret::default();
    if args.old_secret == *cms.config.secret {
        tracing::warn!("The old secret is the current one, so there is nothing to change.");
        return Ok(result);
    }
    let old = Keyring::new([args.old_secret.as_str()])?;
    let current = Keyring::new([&*cms.config.secret])?;
    let is_wanted = |slug: &String| {
        let collections = args.collections.as_ref();
        collections.is_none_or(|collections| collections.contains(slug))
    };
    let context = DbContext::default();
    for collection in &cms.config.collections {
        let has_keys = collection
            .auth
            .get()
            .is_some_and(|auth| auth.use_api_key.is_enabled());
        if !has_keys || !is_wanted(&collection.slug) {
            continue;
        }
        let slug = collection.slug.as_str();
        let mut page = 1;
        loop {
            let has_key = field("apiKey").exists(true);
            let find = Find::new(slug)
                .filter(has_key.and(field("apiKeyIndex").exists(true)))
                .limit(args.batch_size)
                .page(page)
                .pagination(true)
                .sort(Sort::from("id"));
            let found = cms.db.find(&context, find).await?;
            for doc in found.docs {
                let (Some(encrypted), Some(index)) = (doc.text("apiKey"), doc.text("apiKeyIndex"))
                else {
                    continue;
                };
                let id = id_of(&doc)?;
                if let Some(key) = matching_key(&old, encrypted, index) {
                    if !args.dry_run {
                        let data = document! {
                            "apiKey": current.encrypt(&key)?,
                            "apiKeyIndex": current.api_key_index(&key)?,
                        };
                        let update = UpdateOne::new(slug, data).id(id).returning(false);
                        cms.db.update_one(&context, update).await?;
                    }
                    result.migrated += 1;
                } else if matching_key(&current, encrypted, index).is_some() {
                    result.skipped += 1;
                } else {
                    return Err(Error::internal(format!(
                        "The API key of {slug} {id} fits neither the old nor the current secret. \
                         Keys changed so far stay valid. Correct the old secret and run this again."
                    )));
                }
            }
            if !found.info.has_next_page {
                break;
            }
            page += 1;
        }
    }
    Ok(result)
}
