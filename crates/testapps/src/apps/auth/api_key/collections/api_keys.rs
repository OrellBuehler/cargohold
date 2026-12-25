use cargohold::{
    Auth, Collection, Document, DocumentExt, ReadHookArgs, Req, json, relationship, text,
};

pub fn api_keys() -> Collection {
    Collection::new("api-keys")
        .read_access(|_| true)
        .auth(
            Auth::new()
                .depth(1)
                .disable_local_strategy(true)
                .use_api_key(true),
        )
        .field(text("restrictedField").read_access(|_| false))
        .field(relationship(
            "restrictedRelationship",
            "restricted-relationships",
        ))
        .after_read(api_keys_after_read)
        .before_read(api_keys_before_read)
        .versions(true)
}

fn api_keys_after_read(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    let has_key = doc.contains_key("apiKey");
    let has_index = doc.contains_key("apiKeyIndex");
    describe_read(&mut doc, &args.req);
    doc.insert("authReadHookHasAPIKey".into(), has_key.into());
    doc.insert("authReadHookHasAPIKeyIndex".into(), has_index.into());
    doc
}

fn api_keys_before_read(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    let has_key = doc.contains_key("apiKey");
    let has_index = doc.contains_key("apiKeyIndex");
    doc.insert("authBeforeReadHookHasAPIKey".into(), has_key.into());
    doc.insert("authBeforeReadHookHasAPIKeyIndex".into(), has_index.into());
    doc
}

pub fn describe_read(doc: &mut Document, req: &Req) {
    let has_run = doc.text("restrictedField") == Some("restricted value");
    let related = doc.at("restrictedRelationship.publicField").cloned();
    doc.insert("authReadHookRan".into(), has_run.into());
    doc.extend(related.map(|value| ("authReadHookRelationshipValue".into(), value)));
    doc.insert("authReadHookLocale".into(), json!(req.locale));
    doc.insert(
        "authReadHookFallbackLocale".into(),
        json!(req.fallback_locale),
    );
}
