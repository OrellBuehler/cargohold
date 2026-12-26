mod account;
mod describe;
mod read;
mod upload;
mod write;

use std::sync::Arc;

use cargohold_app::DataCall;
use cargohold_contracts::{Document, Error, Function, Permission, Permissions, Result, Value};
use cargohold_js::stringify;
use serde::{Serialize, de::DeserializeOwned};

use super::{AuthorizedMcp, ToolArgs, ToolResponse};

struct Call {
    data: DataCall,
    mcp: Arc<AuthorizedMcp>,
}

impl Call {
    fn args<T: DeserializeOwned>(
        &self,
        changes: impl IntoIterator<Item = (&'static str, Value)>,
    ) -> Result<T> {
        let access = ("overrideAccess", self.mcp.override_access.into());
        let args = self.data.operation(changes.into_iter().chain([access]));
        Ok(serde_json::from_value(args)?)
    }

    fn input(&self, name: &str) -> &Value {
        self.data.args.get(name).unwrap_or(&Value::Null)
    }

    async fn permissions(&self) -> Result<Option<Permissions>> {
        if self.mcp.override_access {
            return Ok(None);
        }
        let req = self.data.req.clone();
        let auth = &req.cms.operations.auth;
        let permissions = auth.permissions(req.clone(), Permission::default());
        Ok(Some(permissions.await?))
    }
}

fn document(value: impl Serialize) -> Result<Document> {
    Ok(match serde_json::to_value(value)? {
        Value::Object(document) => document,
        _ => Document::new(),
    })
}

fn json_block(value: &Value) -> String {
    format!("```json\n{}\n```", stringify(value))
}

fn failed(what: &str, error: &Error) -> ToolResponse {
    tracing::error!("[plugin-mcp] Error {what}: {}", error.message);
    ToolResponse::text(format!("❌ **Error {what}:** {}", error.message))
}

pub(super) fn handler(name: &str) -> Function<ToolArgs, ToolResponse> {
    let name = name.to_owned();
    Function::new(move |args: ToolArgs| {
        let name = name.clone();
        async move {
            let ToolArgs {
                input,
                mcp,
                req,
                slug,
            } = args;
            let data = DataCall::new(req, &name, &slug, input);
            run(&name, &Call { data, mcp }).await
        }
    })
}

async fn run(name: &str, call: &Call) -> Result<ToolResponse> {
    match name {
        "getConfigInfo" => describe::config_info(call).await,
        "getCollectionSchema" => describe::collection_schema(call).await,
        "getGlobalSchema" => describe::global_schema(call).await,
        "getUploadInstructions" => upload::instructions(call).await,
        "createDocuments" => write::create(call).await,
        "updateDocument" => write::update(call).await,
        "duplicateDocument" => write::duplicate(call).await,
        "updateGlobal" => write::update_global(call).await,
        "auth" | "forgotPassword" | "login" | "resetPassword" | "unlock" | "verify" => {
            account::run(name, call).await
        }
        name => read::run(name, call).await,
    }
}
