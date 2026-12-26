use base64::prelude::{BASE64_STANDARD, Engine};
use cargohold::{
    AuthResult, Authenticate, Cms, Document, DocumentExt, Error, File, Find, LocalApi, Req,
    RequestOptions, Result, Value, db::DbContext, file_at, json,
};
use http::{HeaderMap, HeaderName, HeaderValue};
use serde::{Serialize, de::DeserializeOwned};

use crate::wire::document_from_wire;

#[derive(serde::Deserialize)]
pub struct Call {
    pub target: String,
    pub method: String,
    #[serde(default)]
    pub args: Value,
}

pub async fn call(cms: &Cms, call: Call) -> Result<Value> {
    let (req, args) = match call.args {
        Value::Object(mut args) => {
            let req = args.shift_remove("req");
            args.retain(|key, value| key != "draft" || !value.is_null());
            (req, Value::Object(document_from_wire(args)))
        }
        args => (None, args),
    };
    let req = request(cms, req)?;
    match call.target.as_str() {
        "payload" => call_payload(&req, &call.method, args).await,
        "db" => call_database(&req, &call.method, args).await,
        target => Err(Error::internal(format!("Unknown target {target}"))),
    }
}

fn request(cms: &Cms, req: Option<Value>) -> Result<Req> {
    let mut options = RequestOptions::default();
    let Some(Value::Object(req)) = req else {
        return Ok(cms.request(options));
    };
    let mut req = document_from_wire(req);
    let transaction = match req.shift_remove("transactionID") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(id),
        Some(id) => Some(id.to_string()),
    };
    let query: Option<Document> = take(&mut req, "query")?;
    let headers: Option<Document> = take(&mut req, "headers")?;
    if !req.is_empty() {
        options = serde_json::from_value(req.into())?;
    }
    let sent = header_map(headers.unwrap_or_default())?;
    options.req = Some(cms.request(RequestOptions::default()).with(|parts| {
        parts.locale = None;
        parts.fallback_locale = None;
        parts.transaction = transaction.map(Into::into);
        parts.query = query.unwrap_or_default().into();
        parts.headers = sent.into();
    }));
    Ok(cms.request(options))
}

fn header_map(headers: Document) -> Result<HeaderMap> {
    let mut sent = HeaderMap::new();
    for (name, value) in headers {
        let value = value.as_str().unwrap_or_default();
        sent.insert(HeaderName::try_from(name)?, HeaderValue::try_from(value)?);
    }
    Ok(sent)
}

async fn authenticate(req: &Req, args: Value) -> Result<Value> {
    let headers = args.get("headers").and_then(Value::as_object).cloned();
    let args = Authenticate {
        headers: header_map(headers.unwrap_or_default())?.into(),
        can_set_headers: args.get("canSetHeaders") == Some(&Value::Bool(true)),
    };
    let own = (!req.headers.is_empty()).then_some(req);
    let AuthResult {
        permissions, user, ..
    } = req.cms.auth(own, args).await?;
    Ok(json!({ "permissions": permissions, "user": user }))
}

async fn find_one(req: &Req, args: Value) -> Result<Value> {
    let is_unique = args.get("unique") == Some(&Value::Bool(true));
    let args: Find = serde_json::from_value(args)?;
    answer(match is_unique {
        true => req.cms.find_unique(args.req(req)).await?,
        false => req.cms.find_one(args.req(req)).await?,
    })
}

fn take<T: DeserializeOwned>(object: &mut Document, key: &str) -> Result<Option<T>> {
    Ok(object
        .shift_remove(key)
        .map(serde_json::from_value)
        .transpose()?)
}

fn has_id(args: &Value) -> bool {
    args.get("id").is_some_and(|id| !id.is_null())
}

fn answer(result: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(result)?)
}

macro_rules! methods {
    ($method:ident, $args:ident, $call:ident; $($name:literal $(if $guard:expr)? => $function:ident $($ty:ident)?,)+) => {
        match $method {
            $($name $(if $guard)? => $call!($function $($ty)?),)+
            _ => Err(Error::not_implemented(&format!("the method {}", $method))),
        }
    };
}

async fn take_file(args: &mut Value) -> Result<Option<File>> {
    let Some(args) = args.as_object_mut() else {
        return Ok(None);
    };
    let file: Option<Document> = take(args, "file")?;
    let path: Option<String> = take(args, "filePath")?;
    let Some(file) = file else {
        return Ok(match path {
            Some(path) => Some(file_at(path).await?),
            None => None,
        });
    };
    let text = |name: &str| file.text(name).unwrap_or_default().to_string();
    let bytes = file.get("data").and_then(|data| data.get("$bytes"));
    let bytes = bytes.and_then(Value::as_str).unwrap_or_default();
    let data = BASE64_STANDARD.decode(bytes)?;
    Ok(Some(File {
        mimetype: text("mimetype"),
        name: text("name"),
        size: file.get("size").and_then(Value::as_u64).unwrap_or_default(),
        temp_file_path: file.text("tempFilePath").map(Into::into),
        upload_reference: file.get("uploadReference").cloned(),
        data: data.into(),
        ..File::default()
    }))
}

async fn call_payload(req: &Req, method: &str, mut args: Value) -> Result<Value> {
    let cms = &req.cms;
    let file = take_file(&mut args).await?;
    macro_rules! payload {
        ($function:ident $args:ident) => {{
            let args: cargohold::$args = serde_json::from_value(args)?;
            answer(cms.$function(args.req(req)).await?)
        }};
        ($function:ident $args:ident with file) => {{
            let args = cargohold::$args {
                file,
                ..serde_json::from_value(args)?
            };
            answer(cms.$function(args.req(req)).await?)
        }};
    }
    match method {
        "auth" => return authenticate(req, args).await,
        "findOne" => return find_one(req, args).await,
        "sendEmail" => return send_email(cms, args).await,
        "kv.clear" => return answer(cms.kv.clear().await?),
        "kv.keys" => return answer(cms.kv.keys().await?),
        "kv.delete" => return answer(cms.kv.delete(key(&args)).await?),
        "kv.has" => return answer(cms.kv.has(key(&args)).await?),
        "kv.get" => return answer(cms.kv.get(key(&args)).await?),
        "kv.set" => {
            let value = args.get("value").cloned().unwrap_or_default();
            return answer(cms.kv.set(key(&args), value).await?);
        }
        "create" => return payload!(create Create with file),
        "update" if has_id(&args) => return payload!(update_by_id UpdateById with file),
        "update" => return payload!(update Update with file),
        _ => {}
    }
    methods! { method, args, payload;
        "count" => count Count,
        "countGlobalVersions" => count_global_versions CountGlobalVersions,
        "countVersions" => count_versions CountVersions,
        "delete" if has_id(&args) => delete_by_id DeleteById,
        "delete" => delete Delete,
        "duplicate" => duplicate Duplicate,
        "find" => find Find,
        "findByID" => find_by_id FindById,
        "findDistinct" => find_distinct FindDistinct,
        "findGlobal" => find_global FindGlobal,
        "findGlobalVersionByID" => find_global_version_by_id FindGlobalVersionById,
        "findGlobalVersions" => find_global_versions FindGlobalVersions,
        "findVersionByID" => find_version_by_id FindVersionById,
        "findVersions" => find_versions FindVersions,
        "forgotPassword" => forgot_password ForgotPassword,
        "jobs.cancel" => cancel CancelJobs,
        "jobs.cancelByID" => cancel CancelJobs,
        "jobs.handleSchedules" => handle_schedules HandleSchedules,
        "jobs.queue" => queue QueueJob,
        "jobs.run" => run RunJobs,
        "jobs.runByID" => run RunJobs,
        "login" => login Login,
        "renameFile" => rename_file RenameFile,
        "resetPassword" => reset_password ResetPassword,
        "restoreGlobalVersion" => restore_global_version RestoreGlobalVersion,
        "restoreVersion" => restore_version RestoreVersion,
        "unlock" => unlock Unlock,
        "updateGlobal" => update_global UpdateGlobal,
        "validate" => validate Validate,
        "validateGlobal" => validate_global ValidateGlobal,
        "verifyEmail" => verify_email VerifyEmail,
    }
}

async fn send_email(cms: &Cms, mut message: Value) -> Result<Value> {
    for name in ["to", "cc", "bcc"] {
        if let Some(Value::String(address)) = message.get(name) {
            message[name] = json!([address]);
        }
    }
    cms.send_email(serde_json::from_value(message)?).await
}

fn key(args: &Value) -> &str {
    args.get("key").and_then(Value::as_str).unwrap_or_default()
}

async fn call_database(req: &Req, method: &str, args: Value) -> Result<Value> {
    let db = &req.cms.db;
    let ctx = &DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    };
    macro_rules! database {
        ($function:ident) => {
            answer(db.$function(ctx, serde_json::from_value(args)?).await?)
        };
    }
    match method {
        "beginTransaction" => {
            let id = db.begin_transaction().await?;
            return Ok(json!(id.as_ref().map(|id| id.as_str())));
        }
        "commitTransaction" | "rollbackTransaction" => {
            let Some(id) = args.as_str() else {
                return Ok(Value::Null);
            };
            let id = id.into();
            if method == "commitTransaction" {
                req.cms.commit_transaction(&id).await?;
            } else {
                req.cms.rollback_transaction(&id).await?;
            }
            return Ok(Value::Null);
        }
        _ => {}
    }
    methods! { method, args, database;
        "copy" => copy,
        "count" => count,
        "countGlobalVersions" => count_global_versions,
        "countVersions" => count_versions,
        "create" => create,
        "createGlobal" => create_global,
        "createGlobalVersion" => create_global_version,
        "createVersion" => create_version,
        "deleteMany" => delete_many,
        "deleteOne" => delete_one,
        "deleteVersions" if args.get("globalSlug").is_some() => delete_global_versions,
        "deleteVersions" => delete_versions,
        "execute" => execute,
        "executeScript" => execute_script,
        "find" => find,
        "findDistinct" => find_distinct,
        "findGlobal" => find_global,
        "findGlobalVersions" => find_global_versions,
        "findOne" => find_one,
        "findVersions" => find_versions,
        "queryDrafts" => query_drafts,
        "updateGlobal" => update_global,
        "updateGlobalVersion" => update_global_version,
        "updateJobs" => update_jobs,
        "updateMany" => update_many,
        "updateOne" => update_one,
        "updateVersion" => update_version,
        "upsert" => upsert,
    }
}
