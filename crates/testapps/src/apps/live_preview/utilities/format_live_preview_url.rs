use cargohold::{
    EntityConfig, Find, LocalApi, UrlArgs, field,
    js::{Js, Prop},
};

pub async fn format_live_preview_url(args: UrlArgs) -> String {
    let mut base = String::from("/live-preview");
    let tenant = args.data.prop("tenant");
    if tenant.is_truthy() {
        let find = Find::new("tenants")
            .filter(field("id").equals(tenant.cloned().unwrap_or_default()))
            .limit(1)
            .depth(0)
            .override_access(true);
        if let Ok(found) = args.req.cms.find(find).await {
            let url = found
                .docs
                .first()
                .and_then(|doc| doc.get("clientURL")?.as_str());
            if let Some(url) = url.filter(|url| !url.is_empty()) {
                base = format!("{url}/live-preview");
            }
        }
    }
    let collection = match &args.entity {
        EntityConfig::Collection(collection) => Some(collection.slug.as_str()),
        EntityConfig::Global(_) => None,
    };
    let is_page = collection == Some("pages");
    if let Some(slug) = collection.filter(|_| !is_page) {
        base += &format!("/{slug}");
    }
    let slug = args.data.prop("slug");
    if slug.is_truthy() && !(is_page && slug.is("home")) {
        base += &format!("/{}", slug.to_text());
    }
    base
}
