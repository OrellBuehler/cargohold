use cargohold_contracts::{
    Create, DeleteById, Document, DocumentExt, Error, FindById, Operator, Req, RequestOptions,
    Result, UpdateById, ValidateArgs, Validity, Value, document, json,
};
use cargohold_local_api::LocalApi;
use http::StatusCode;

const PRESETS: &str = "payload-query-presets";
const IS_CHECKING: &str = "_preventLockout";

fn conditions<'a>(filter: &'a Value, name: &str) -> Option<&'a Vec<Value>> {
    filter.get(name).and_then(Value::as_array)
}

fn is_for_filter_builder(filter: &Value) -> bool {
    let is_condition = |condition: &Value| {
        let Some(fields) = condition.as_object() else {
            return false;
        };
        let starts_with_operator = |operators: &Value| {
            let operator = operators
                .as_object()
                .and_then(|operators| operators.keys().next());
            operator.is_some_and(|operator| operator.parse::<Operator>().is_ok())
        };
        !fields.is_empty() && fields.values().all(starts_with_operator)
    };
    let Some(any) = conditions(filter, "or") else {
        return false;
    };
    let has_first = any
        .first()
        .is_none_or(|first| conditions(first, "and").is_some_and(|all| !all.is_empty()));
    has_first
        && any
            .iter()
            .all(|one| conditions(one, "and").is_some_and(|all| all.iter().all(is_condition)))
}

pub fn for_filter_builder(filter: Value) -> Value {
    let is_missing = filter.is_null() || filter == false || filter == "" || filter == 0;
    if is_missing || is_for_filter_builder(&filter) {
        return filter;
    }
    match (conditions(&filter, "or"), conditions(&filter, "and")) {
        (Some(any), None) => {
            let with_and = |one: &Value| match one.get("and") {
                Some(_) => one.clone(),
                None => json!({ "and": [one] }),
            };
            json!({ "or": any.iter().map(with_and).collect::<Vec<_>>() })
        }
        (None, Some(all)) => json!({ "or": [{ "and": all }] }),
        (None, None) => json!({ "or": [{ "and": [filter] }] }),
        (Some(_), Some(_)) => filter,
    }
}

pub async fn prevent_lockout(args: ValidateArgs) -> Result<Validity> {
    if args.override_access || args.req.context.get(IS_CHECKING) == Some(true.into()) {
        return Ok(Validity::Valid);
    }
    let req = args.req.cms.request(RequestOptions {
        context: Some(document! { IS_CHECKING: true }),
        user: Some(args.req.user.clone()),
        ..RequestOptions::default()
    });
    let mut preset = Document::clone(&args.data);
    preset.insert("isTemp".into(), true.into());
    let mut checked = None;
    let result: Result<()> = req
        .transaction(|req| async {
            checked = Some(try_preset(req, preset).await);
            Err(Error::internal("The check is always rolled back"))
        })
        .await;
    match (checked, result) {
        (Some(checked), _) => checked.map(|()| Validity::Valid),
        (None, Err(error)) => Err(error),
        (None, Ok(())) => Ok(Validity::Valid),
    }
}

async fn try_preset(req: Req, preset: Document) -> Result<()> {
    let create = Create::new(PRESETS, preset).override_access(true);
    let preset = req.cms.create(create.req(&req)).await?;
    let is_allowed = may_change(&req, preset.clone()).await.is_ok();
    if req.transaction.is_none()
        && let Some(id) = preset.id()
    {
        let delete = DeleteById::new(PRESETS, id).override_access(true);
        req.cms.delete_by_id(delete.req(&req)).await?;
    }
    if is_allowed {
        return Ok(());
    }
    Err(Error::api(
        "This action will lock you out of this preset.",
        StatusCode::FORBIDDEN,
    ))
}

async fn may_change(req: &Req, preset: Document) -> Result<()> {
    let id = preset.id().unwrap_or_default();
    let find = FindById::new(PRESETS, id.clone());
    req.cms.find_by_id(find.req(req)).await?;
    let update = UpdateById::new(PRESETS, id, preset);
    req.cms.update_by_id(update.req(req)).await?;
    Ok(())
}
