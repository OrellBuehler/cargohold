use std::{
    collections::BTreeSet,
    env, fs, path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use cargohold::{
    Body, Cms, CmsParts, Document, Error, Response, Result, SanitizedConfig, SerializedError,
    Value,
    db::{Database, DbContext, Reset},
    handle, json, json_response,
};
use http::{Method, Request, StatusCode};

use crate::{calls::call, database::ChangedDatabase, wire::from_wire};

pub struct Running {
    db: Arc<dyn Database>,
    cms: Mutex<Cms>,
}

impl Running {
    pub fn new(cms: Cms) -> Self {
        Self {
            db: cms.db.clone(),
            cms: Mutex::new(cms),
        }
    }

    fn cms(&self) -> MutexGuard<'_, Cms> {
        self.cms.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub async fn control(running: &Running, request: Request<Body>) -> Response {
    let cms = &running.cms().clone();
    let Some(name) = request.uri().path().strip_prefix("/__test/") else {
        return handle(cms, request).await;
    };
    let name = name.to_string();
    let method = request.method().clone();
    let result = match (&method, name.as_str()) {
        (&Method::POST, "call") => run_call(cms, request.into_body()).await,
        (&Method::POST, "reset") => reset(cms).await,
        (&Method::GET, "config") => json_response(StatusCode::OK, &cms.config),
        (&Method::POST, "config") => change_config(running, request.into_body()).await,
        _ => json_response(StatusCode::NOT_FOUND, &json!({})),
    };
    result
        .or_else(|cause| error(StatusCode::INTERNAL_SERVER_ERROR, &cause))
        .unwrap_or_default()
}

async fn change_config(running: &Running, body: Body) -> Result<Response> {
    let cms = running.cms().clone();
    let mut config = SanitizedConfig::clone(&cms.config);
    let mut db = ChangedDatabase {
        inner: running.db.clone(),
        allow_id_on_create: cms.db.allow_id_on_create(),
        bulk_operations_single_transaction: cms.db.bulk_operations_single_transaction(),
    };
    let body = body.collect(usize::MAX).await?;
    for (name, value) in serde_json::from_slice::<Document>(&body)? {
        let settings = &mut config.settings;
        let Some(value) = from_wire(value) else {
            if name == "graphQL.disable" {
                settings.graphql.disable = false;
            }
            continue;
        };
        match name.as_str() {
            "cors" => settings.cors = serde_json::from_value(value)?,
            "csrf" => settings.csrf = serde_json::from_value(value)?,
            "defaultDepth" => settings.default_depth = serde_json::from_value(value)?,
            "graphQL.disable" => settings.graphql.disable = serde_json::from_value(value)?,
            "jobs.deleteJobOnComplete" => {
                settings.jobs.delete_job_on_complete = serde_json::from_value(value)?;
            }
            "jobs.processingLease.duration" => {
                settings.jobs.processing_lease.duration = serde_json::from_value(value)?;
            }
            "jobs.processingLease.safetyBuffer" => {
                settings.jobs.processing_lease.safety_buffer = serde_json::from_value(value)?;
            }
            "localization.fallback" => {
                if let Some(localization) = &mut settings.localization {
                    localization.fallback = serde_json::from_value(value)?;
                }
            }
            "serverURL" => settings.server_url = serde_json::from_value(value)?,
            "upload.useTempFiles" => {
                settings.upload.use_temp_files = serde_json::from_value(value)?;
            }
            "db.allowIDOnCreate" => db.allow_id_on_create = serde_json::from_value(value)?,
            "db.bulkOperationsSingleTransaction" => {
                db.bulk_operations_single_transaction = serde_json::from_value(value)?;
            }
            name => {
                let error = Error::not_implemented(&format!("changing {name}"));
                return self::error(StatusCode::BAD_REQUEST, &error);
            }
        }
    }
    let changed = Cms::new(CmsParts {
        config: Arc::new(config),
        db: Arc::new(db),
        email: cms.email.clone(),
        kv: cms.kv.clone(),
        operations: cms.operations.clone(),
    });
    *running.cms() = changed;
    json_response(StatusCode::OK, &json!({ "ok": true }))
}

fn error(status: StatusCode, error: &Error) -> Result<Response> {
    let mut body = json!({ "ok": false, "error": SerializedError::from(error) });
    if error.is("Error") {
        body["error"]["status"] = Value::Null;
    }
    json_response(status, &body)
}

async fn run_call(cms: &Cms, body: Body) -> Result<Response> {
    let body = body.collect(usize::MAX).await?;
    match call(cms, serde_json::from_slice(&body)?).await {
        Ok(result) => json_response(StatusCode::OK, &json!({ "ok": true, "result": result })),
        Err(cause) => error(StatusCode::OK, &cause),
    }
}

async fn reset(cms: &Cms) -> Result<Response> {
    cms.db.reset(&DbContext::default(), Reset).await?;
    cms.kv.clear().await?;
    empty_upload_folders(cms)?;
    json_response(StatusCode::OK, &json!({ "ok": true }))
}

fn empty_upload_folders(cms: &Cms) -> Result<()> {
    let base = env::current_dir()?;
    let uploads = cms.config.collections.iter();
    let uploads = uploads.filter_map(|collection| collection.upload.get());
    let stored = uploads.filter(|upload| !upload.disable_local_storage);
    let folders: BTreeSet<_> = stored
        .filter_map(|upload| path::absolute(upload.static_dir.as_deref()?).ok())
        .filter(|folder| folder.starts_with(&base) && *folder != base)
        .collect();
    for folder in folders.iter().filter(|folder| folder.is_dir()) {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            } else {
                fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}
