use serde_json::Value;

use super::{Emitter, Kind, Scope, join};
use crate::{
    closure,
    rust::quote,
    shapes::{
        Shape,
        storage::{COLLECTION, S3_CREDENTIALS, SIGNED, STORAGES},
    },
};

const R2_VARIABLES: &str = "is reached over the S3 API outside of Workers, set `R2_BUCKET`, `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`";

impl<'e> Emitter<'e, '_> {
    pub(super) fn storage(
        &mut self,
        scope: &Scope,
        list: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let choices = self.choices_in(parent, "storage");
        let items = self.graph.array(list).unwrap_or_default();
        let is_other = |item: &&Value| !choices.iter().any(|site| self.is_taken(*site, item));
        let site = match (choices.as_slice(), items.iter().find(is_other)) {
            ([], _) => return self.storages(scope, list, path, out),
            ([site], None) => *site,
            _ => {
                let reason = "is put together by several environment variables";
                return self.leave(scope, parent, path, "storage", reason);
            }
        };
        self.choose(scope, site, parent, path, out, |this, list, out| {
            this.storages(scope, list, path, out);
        });
    }

    fn storages(&mut self, scope: &Scope, list: &'e Value, path: &str, out: &mut String) {
        let single = [list];
        let items: Vec<&'e Value> = match self.graph.array(list) {
            Some(items) => items.iter().collect(),
            None => single
                .iter()
                .copied()
                .filter(|item| !item.is_null())
                .collect(),
        };
        let mut found: Vec<(&str, String)> = Vec::new();
        for item in items {
            let (function, options) = self.adapter(item);
            let known = STORAGES.iter().find(|(name, _)| *name == function);
            let storage =
                known.and_then(|(_, shape)| self.one_storage(scope, shape, options, path));
            match storage {
                Some(storage) => found.push(storage),
                None => self.leave_value(scope, item, list, path, "has no counterpart yet"),
            }
        }
        let is_mixed = found.windows(2).any(|pair| pair[0].0 != pair[1].0);
        let storages: Vec<String> = found
            .into_iter()
            .map(|(_, storage)| match is_mixed {
                true => format!("Storage::from({storage})"),
                false => storage,
            })
            .collect();
        if !storages.is_empty() {
            out.push_str(&format!("\n.storage([{}])", storages.join(", ")));
        }
    }

    fn one_storage(
        &mut self,
        scope: &Scope,
        shape: &'static Shape,
        options: &'e Value,
        path: &str,
    ) -> Option<(&'static str, String)> {
        let (storage, _) = self.shape(scope, shape, options, path)?;
        if shape.name != "R2Storage" {
            return Some((shape.name, storage));
        }
        let variable = closure::variable_or_empty;
        let bucket = match self.graph.get(options, "copyCredentials") {
            Some(own) if !own.is_null() => {
                let mut text = |name: &str| {
                    let text = self.positional(scope, &Kind::Text, own, name, path);
                    text.unwrap_or_else(|| "\"\"".into())
                };
                let (bucket, account) = (text("bucket"), text("accountId"));
                let (credentials, _) = self.shape(scope, &S3_CREDENTIALS, own, path)?;
                format!("{bucket}, {account}, {credentials}")
            }
            _ => {
                self.leave(scope, options, path, "r2Storage", R2_VARIABLES);
                format!(
                    "{}, {}, s3::Credentials::new({}, {})",
                    variable("R2_BUCKET"),
                    variable("R2_ACCOUNT_ID"),
                    variable("R2_ACCESS_KEY_ID"),
                    variable("R2_SECRET_ACCESS_KEY"),
                )
            }
        };
        let storage = storage.replacen("::new()", &format!("::new({bucket})"), 1);
        Some((shape.name, storage))
    }

    pub(super) fn cloud_collections(
        &mut self,
        scope: &Scope,
        collections: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        for (slug, options) in self.graph.object(collections).into_iter().flatten() {
            let path = join(path, slug);
            let mut text = match self.shape(scope, &COLLECTION, options, &path) {
                Some((text, false)) => text,
                _ => "true".into(),
            };
            if let Some(downloads) = self.graph.get(options, SIGNED.key) {
                text = match text.as_str() {
                    "true" => "s3::S3Collection::default()".into(),
                    _ => format!("s3::S3Collection::from({text})"),
                };
                self.setter(scope, &SIGNED, downloads, options, &path, &mut text);
            }
            out.push_str(&format!("\n.collection({}, {text})", quote(slug)));
        }
    }
}
