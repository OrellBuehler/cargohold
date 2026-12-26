use std::collections::HashSet;

use cargohold_contracts::{Document, FindById, Id, Req, Result, Value};
use cargohold_local_api::LocalApi;

pub(super) struct ParentChain {
    pub is_circular_to_self: bool,
    pub parents: Vec<Document>,
}

pub(super) fn id_of(value: Option<&Value>) -> Option<Id> {
    let value = match value? {
        Value::Object(doc) => doc.get("id").unwrap_or(&Value::Null),
        value => value,
    };
    Id::from_value(value).filter(|id| *id != Id::from(""))
}

pub async fn parents(
    req: &Req,
    collection: &str,
    parent_field: &str,
    doc: &Document,
    override_access: bool,
) -> Result<Vec<Document>> {
    let chain = parent_chain(req, collection, parent_field, doc, override_access).await?;
    Ok(chain.parents)
}

pub(super) async fn parent_chain(
    req: &Req,
    collection: &str,
    parent_field: &str,
    doc: &Document,
    override_access: bool,
) -> Result<ParentChain> {
    let start = id_of(doc.get("id")).map(|id| id.to_string());
    let mut visited: HashSet<String> = start.iter().cloned().collect();
    let mut chain = ParentChain {
        is_circular_to_self: false,
        parents: Vec::new(),
    };
    let mut value = doc.get(parent_field).cloned();
    while let Some(id) = id_of(value.as_ref()) {
        let text = id.to_string();
        if visited.contains(&text) {
            chain.is_circular_to_self = start.as_ref() == Some(&text);
            if !chain.is_circular_to_self {
                tracing::warn!(
                    "Nested Docs plugin found a circular parent relationship in the \"{collection}\" collection. Stopped building breadcrumbs at the document with ID {text}."
                );
            }
            break;
        }
        visited.insert(text);
        let mut parent = match value {
            Some(Value::Object(parent)) if override_access => parent,
            _ => {
                let find = FindById::new(collection, id)
                    .depth(0)
                    .disable_errors(true)
                    .override_access(override_access)
                    .req(req);
                match req.cms.find_by_id(find).await? {
                    Some(parent) => parent,
                    None => break,
                }
            }
        };
        value = parent.get(parent_field).cloned();
        if !override_access && value.as_ref().is_some_and(Value::is_object) {
            let id = id_of(value.as_ref()).map_or(Value::Null, Value::from);
            parent.insert(parent_field.into(), id);
        }
        chain.parents.push(parent);
    }
    chain.parents.reverse();
    Ok(chain)
}
