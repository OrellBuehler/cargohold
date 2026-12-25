use cargohold_contracts::{
    Document, DocumentExt, Error, FindById, Id, IdType, RequestOptions, Result, TaskArgs,
    UpdateById, UpdateGlobal, User, Value, document,
};
use cargohold_local_api::LocalApi;

pub async fn publish_scheduled(args: TaskArgs) -> Result<Document> {
    let TaskArgs { input, req, .. } = args;
    let cms = &req.cms;
    let status = match input.text("type") {
        None | Some("" | "publish") => "published",
        Some(_) => "draft",
    };
    let user = match input.get("user") {
        None | Some(Value::Null) => None,
        Some(user) => {
            let (Some(collection), Some(id)) = (
                user.get("relationTo").and_then(Value::as_str),
                user.get("value").and_then(Id::from_value),
            ) else {
                return Err(Error::internal(
                    "Scheduled publish job is missing the scheduling user auth collection and cannot run.",
                ));
            };
            let find = FindById::new(collection, id).depth(0).override_access(true);
            let user = cms.find_by_id(find).await?;
            Some(User::new(
                collection,
                user.ok_or_else(|| Error::not_found(&req.i18n))?,
            ))
        }
    };
    let overrides_access = user.is_none();
    let publishes_all = status == "published" && !input.contains_key("locale");
    let request = RequestOptions {
        locale: input.text("locale").map(Into::into),
        user: Some(user),
        req: Some(req.clone()),
        ..RequestOptions::default()
    };
    let doc = input.get("doc").and_then(Value::as_object);
    if let Some((collection, id)) =
        doc.and_then(|doc| Some((doc.text("relationTo")?, doc.get("value")?)))
    {
        let own = cms
            .config
            .collection(collection)
            .and_then(|own| own.custom_id_type);
        let id = match (own.unwrap_or_else(|| cms.db.default_id_type()), id) {
            (IdType::Number, Value::String(id)) => id.trim().parse::<i64>().map(Id::from).ok(),
            (_, id) => Id::from_value(id),
        };
        let id = id.ok_or_else(|| Error::not_found(&req.i18n))?;
        let mut update = UpdateById::new(collection, id, document! { "_status": status })
            .depth(0)
            .override_access(overrides_access)
            .publish_all_locales(publishes_all);
        update.request = request.clone();
        cms.update_by_id(update).await?;
    }
    if let Some(global) = input.text("global").filter(|global| !global.is_empty()) {
        let mut update = UpdateGlobal::new(global, document! { "_status": status })
            .depth(0)
            .override_access(overrides_access)
            .publish_all_locales(publishes_all);
        update.request = request;
        cms.update_global(update).await?;
    }
    Ok(Document::new())
}
