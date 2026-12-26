use cargohold_contracts::{
    Document, EntityConfig, Error, Field, IdType, NodeStage, Result, ValidateArgs, Validity, Value,
};
use cargohold_fields::js::is_truthy;

use crate::{
    feature::{Check, Loaded, Node, NodeFields, NodeValidateArgs},
    form::invalid_paths,
};

fn children(node: Option<&Value>) -> Option<&Vec<Value>> {
    node?.get("children")?.as_array()
}

pub(crate) fn has_text(value: Option<&Value>) -> bool {
    let nodes = children(value.and_then(|value| value.get("root")));
    let Some([first, others @ ..]) = nodes.map(Vec::as_slice) else {
        return false;
    };
    if !others.is_empty() || first["type"] != "paragraph" {
        return true;
    }
    match children(Some(first)).map(Vec::as_slice) {
        None | Some([]) => false,
        Some([only]) if only["type"] == "text" => {
            only["text"].as_str().is_some_and(|text| !text.is_empty())
        }
        Some(_) => true,
    }
}

fn is_integer(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_f64)
        .is_some_and(|number| number.fract() == 0.0)
}

fn heading(node: &Document, sizes: &[String]) -> Option<String> {
    let tag = node.get("tag").and_then(Value::as_str);
    let known = crate::features::HEADINGS;
    let mut sizes: Vec<_> = sizes.iter().map(String::as_str).collect();
    sizes.retain(|size| known.contains(size));
    sizes.dedup();
    if tag.is_some_and(|tag| sizes.contains(&tag)) {
        return None;
    }
    Some(if sizes.is_empty() {
        "Headings are not enabled.".into()
    } else {
        format!("Heading tag must be one of {}.", sizes.join(", "))
    })
}

fn table_cell(node: &Document) -> Option<String> {
    if !is_integer(node.get("headerState")) {
        return Some("Table cell headerState must be an integer.".into());
    }
    let is_wrong = |key: &&str| {
        let span = node.get(*key).filter(|span| !span.is_null());
        span.is_some() && !is_integer(span)
    };
    let key = ["colSpan", "rowSpan"].into_iter().find(is_wrong)?;
    Some(format!("Table cell {key} must be an integer."))
}

async fn fields(
    options: &ValidateArgs,
    entity: Option<EntityConfig>,
    fields: &[Field],
    node: &Document,
) -> Result<Option<String>> {
    let invalid = invalid_paths(options, entity, fields, node.get("fields")).await?;
    Ok((!invalid.is_empty())
        .then(|| format!("The following fields are invalid: {}", invalid.join(", "))))
}

async fn upload(
    options: &ValidateArgs,
    own: &NodeFields,
    node: &Document,
) -> Result<Option<String>> {
    let req = &options.req;
    let slug = node.get("relationTo").and_then(Value::as_str);
    let collection = slug.and_then(|slug| req.cms.config.collection(slug));
    let id_type = collection
        .and_then(|collection| collection.custom_id_type)
        .unwrap_or_else(|| req.cms.db.default_id_type());
    let value = node.get("value");
    let id = value.and_then(|value| value.get("id"));
    let is_valid = match id.filter(|id| is_truthy(Some(id))).or(value) {
        Some(Value::Number(_)) => id_type == IdType::Number,
        Some(Value::String(id)) => id_type == IdType::Text && !id.is_empty(),
        _ => false,
    };
    if !is_valid {
        return Ok(Some(req.t("validation:validUploadID")));
    }
    let Some(own) = own.pick(node, &req.cms.config) else {
        return Ok(None);
    };
    let entity = collection.cloned().map(EntityConfig::Collection);
    fields(options, entity, own, node).await
}

async fn run(
    check: &Check,
    loaded: &Loaded,
    options: &ValidateArgs,
    node: &Document,
) -> Result<Option<String>> {
    let config = &options.req.cms.config;
    let is_enabled = |kind: &str| {
        let relation = loaded
            .nodes
            .get(kind)
            .and_then(|node| node.relation.as_ref());
        let slug = node.get("relationTo").and_then(Value::as_str);
        relation
            .zip(slug)
            .is_some_and(|(relation, slug)| relation.slugs.iter().any(|own| own == slug))
    };
    let entity = || options.entity.clone();
    Ok(match check {
        Check::App(function) => {
            let args = NodeValidateArgs {
                node: node.clone(),
                options: options.clone(),
            };
            match function.call(args).await? {
                Validity::Valid => None,
                Validity::Invalid(message) => Some(message),
            }
        }
        Check::Block(blocks) => match blocks.pick(node, config) {
            Some(own) => fields(options, entity(), own, node).await?,
            None => {
                let slug = node
                    .get("fields")
                    .and_then(|fields| fields.get("blockType"));
                let slug = slug.map_or("undefined".into(), cargohold_fields::js::to_text);
                Some(format!("Block {slug} not found"))
            }
        },
        Check::Fields(own) => match own.pick(node, config) {
            Some(own) => fields(options, entity(), own, node).await?,
            None => None,
        },
        Check::Heading(sizes) => heading(node, sizes),
        Check::List => {
            let tag = node.get("tag").and_then(Value::as_str);
            (!matches!(tag, Some("ol" | "ul"))).then(|| "List tag must be one of ol, ul.".into())
        }
        Check::ListItem => (!node.get("value").is_some_and(Value::is_number))
            .then(|| "List item value must be a finite number.".into()),
        Check::Relation => {
            (!is_enabled("relationship")).then(|| options.req.t("validation:invalidSelection"))
        }
        Check::TableCell => table_cell(node),
        Check::Upload(_) if !is_enabled("upload") => {
            Some(options.req.t("validation:invalidSelection"))
        }
        Check::Upload(own) => upload(options, own, node).await?,
    })
}

fn not_a_node() -> Error {
    Error::internal("A rich text node has to be an object.")
}

fn not_a_list() -> Error {
    Error::internal("The children of a rich text node have to be a list.")
}

pub(crate) fn check_tree(loaded: &Loaded, value: Option<&Value>) -> Result<()> {
    let is_read = |node: &Node| node.fields.is_some() || node.relation.is_some();
    let has_hooks = loaded.node_hooks.contains_key(&NodeStage::AfterRead);
    if !has_hooks && !loaded.nodes.values().any(is_read) {
        return Ok(());
    }
    let nodes = value.and_then(|value| value.get("root")?.get("children"));
    if nodes
        .and_then(Value::as_str)
        .is_some_and(|text| !text.is_empty())
    {
        return Err(not_a_list());
    }
    let mut open: Vec<_> = nodes.into_iter().collect();
    while let Some(nodes) = open.pop() {
        for node in nodes.as_array().into_iter().flatten() {
            if !node.is_object() && !node.is_array() {
                return Err(not_a_node());
            }
            open.extend(node.get("children"));
        }
    }
    Ok(())
}

pub(crate) async fn check_value(loaded: &Loaded, options: &ValidateArgs) -> Result<Validity> {
    let value = options.value.as_ref();
    if options.field.required && !has_text(value) {
        return Ok(options.req.t("validation:required").into());
    }
    let root = value.and_then(|value| value.get("root"));
    let mut open: Vec<_> = children(root)
        .map(|nodes| nodes.iter())
        .into_iter()
        .collect();
    while let Some(nodes) = open.last_mut() {
        let Some(node) = nodes.next() else {
            open.pop();
            continue;
        };
        let own = match node {
            Value::Object(own) => own,
            Value::Array(_) => continue,
            _ => return Err(not_a_node()),
        };
        let kind = own.get("type").and_then(Value::as_str).unwrap_or_default();
        let checks = loaded.nodes.get(kind).map(|node| node.checks.as_slice());
        for check in checks.unwrap_or_default() {
            if let Some(message) = run(check, loaded, options, own).await? {
                return Ok(format!("{kind} node failed to validate: {message}").into());
            }
        }
        match own.get("children") {
            Some(Value::Array(nodes)) => open.push(nodes.iter()),
            other if is_truthy(other) => return Err(not_a_list()),
            _ => {}
        }
    }
    Ok(Validity::Valid)
}
