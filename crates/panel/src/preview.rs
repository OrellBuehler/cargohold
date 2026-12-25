use std::sync::Arc;

use cargohold_auth::extract_token;
use cargohold_contracts::{
    Document, EntityConfig, Function, LivePreview, PreviewUrl, Req, UrlArgs,
};

type Url = Function<UrlArgs, Option<String>>;

pub(crate) struct Preview<'a> {
    pub(crate) req: &'a Req,
    pub(crate) entity: &'a EntityConfig,
    pub(crate) data: Arc<Document>,
}

fn generate_preview(entity: &EntityConfig) -> Option<&Url> {
    match entity {
        EntityConfig::Collection(collection) => collection.admin.preview.as_ref(),
        EntityConfig::Global(global) => global.admin.preview.as_ref(),
    }
}

pub(crate) fn is_preview_enabled(entity: &EntityConfig) -> bool {
    generate_preview(entity).is_some()
}

pub(crate) fn live_preview(req: &Req, entity: &EntityConfig) -> Option<LivePreview> {
    let root = req.cms.config.admin.live_preview.as_ref();
    let (own, is_listed) = match entity {
        EntityConfig::Collection(collection) => (
            collection.admin.live_preview.as_ref(),
            root.is_some_and(|root| root.collections.contains(&collection.slug)),
        ),
        EntityConfig::Global(global) => (
            global.admin.live_preview.as_ref(),
            root.is_some_and(|root| root.globals.contains(&global.slug)),
        ),
    };
    if own.is_none() && !is_listed {
        return None;
    }
    let mut merged = root.cloned().unwrap_or_default();
    if let Some(own) = own {
        if !own.breakpoints.is_empty() {
            merged.breakpoints.clone_from(&own.breakpoints);
        }
        merged.open_by_default |= own.open_by_default;
        if own.url.is_some() {
            merged.url.clone_from(&own.url);
        }
    }
    Some(merged)
}

impl Preview<'_> {
    async fn call(&self, url: &Url, frontend_url: Option<String>, what: &str) -> Option<String> {
        let args = UrlArgs {
            req: self.req.clone(),
            data: self.data.clone(),
            entity: self.entity.clone(),
            frontend_url,
            token: extract_token(self.req),
        };
        url.call(args).await.unwrap_or_else(|error| {
            let slug = self.entity.slug();
            tracing::error!("There was an error generating the {what} URL for {slug}: {error}");
            None
        })
    }

    pub(crate) async fn frontend_url(&self) -> Option<String> {
        let url = match self.entity {
            EntityConfig::Collection(collection) => collection.frontend_url.as_ref(),
            EntityConfig::Global(global) => global.frontend_url.as_ref(),
        };
        let url = self.call(url?, None, "frontend").await;
        url.filter(|url| !url.is_empty())
    }

    pub(crate) async fn live_preview_url(&self, frontend_url: Option<String>) -> Option<String> {
        match live_preview(self.req, self.entity)?.url? {
            PreviewUrl::Url(url) => Some(url),
            PreviewUrl::Function(url) => self.call(&url, frontend_url, "live preview").await,
        }
    }

    pub(crate) async fn preview_url(&self, frontend_url: Option<String>) -> Option<String> {
        let url = generate_preview(self.entity)?;
        self.call(url, frontend_url, "preview").await
    }
}
