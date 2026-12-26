use std::sync::{Arc, LazyLock};

use cargohold_contracts::{
    CollectionPermissions, Config, Document, Error, Function, GlobalPermissions, Permitted, Result,
    Value, document, json,
};
use serde::Deserialize;

use super::{McpAccessArgs, McpEntity, McpItem, McpItemKind, McpOptions, McpTool, tools};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Builtin {
    annotations: Document,
    description: String,
    input_schema: Arc<Value>,
    key: String,
    name: String,
    output_schema: Option<Arc<Value>>,
    requires_duplicate_enabled: bool,
    requires_upload: bool,
    requires_versions: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Builtins {
    auth: Vec<Builtin>,
    collection: Vec<Builtin>,
    global: Vec<Builtin>,
    top: Vec<Builtin>,
}

static BUILTINS: LazyLock<Builtins> = LazyLock::new(|| {
    serde_json::from_str(include_str!("tools.json")).unwrap_or_else(|error| {
        tracing::error!("The list of MCP tools cannot be read: {error}");
        Builtins::default()
    })
});

type Access = Function<McpAccessArgs, bool>;

fn default_access() -> Access {
    Function::new(|args: McpAccessArgs| args.req.user.is_some())
}

fn is_permitted(permitted: &Permitted) -> bool {
    *permitted != Permitted::No
}

fn may_in_collection(name: &str, permissions: &CollectionPermissions) -> bool {
    let needed: &[&Permitted] = match name {
        "countDocuments" | "findDistinct" | "findDocuments" => &[&permissions.read],
        "countVersions" | "findVersionByID" | "findVersions" => &[&permissions.read_versions],
        "createDocuments" | "duplicateDocument" => &[&permissions.create],
        "deleteDocuments" => &[&permissions.delete],
        "getCollectionSchema" | "getUploadInstructions" => {
            &[&permissions.create, &permissions.update]
        }
        "restoreVersion" | "updateDocument" => &[&permissions.update],
        "unlock" => &[&permissions.unlock],
        _ => return true,
    };
    needed.iter().any(|permitted| is_permitted(permitted))
}

fn may_in_global(name: &str, permissions: &GlobalPermissions) -> bool {
    is_permitted(match name {
        "findGlobal" => &permissions.read,
        "countGlobalVersions" | "findGlobalVersionByID" | "findGlobalVersions" => {
            &permissions.read_versions
        }
        _ => &permissions.update,
    })
}

fn builtin_access(name: &str, is_global: bool) -> Access {
    let name = name.to_owned();
    Function::new(move |args: McpAccessArgs| {
        let permissions = args.permissions.unwrap_or_default();
        let slug = &args.slug;
        let is_allowed = match is_global {
            true => {
                let global = permissions.globals.get(slug);
                may_in_global(&name, global.unwrap_or(&GlobalPermissions::default()))
            }
            false => {
                let collection = permissions.collections.get(slug);
                let none = CollectionPermissions::default();
                may_in_collection(&name, collection.unwrap_or(&none))
            }
        };
        args.req.user.is_some() && is_allowed
    })
}

struct Target<'a> {
    slug: &'a str,
    entity: Option<&'a McpEntity>,
    is_global: bool,
}

impl Target<'_> {
    fn item(&self, key: &str, name: &str, tool: McpTool, is_builtin: bool) -> Arc<McpItem> {
        let slug = self.slug.to_owned();
        Arc::new(McpItem {
            config_key: key.into(),
            is_builtin,
            label: label(key, &tool.annotations),
            mcp_name: name.into(),
            kind: match self.is_global {
                true => McpItemKind::GlobalTool { slug, tool },
                false => McpItemKind::CollectionTool { slug, tool },
            },
        })
    }

    fn builtin(&self, builtin: &Builtin, own: Option<&McpTool>) -> Result<Arc<McpItem>> {
        let own = own.cloned().unwrap_or_default();
        if own.handler.is_some() {
            return Err(problem(format!(
                "The MCP tool \"{}\" of \"{}\" is built in and takes no handler.",
                builtin.key, self.slug
            )));
        }
        let mut annotations = builtin.annotations.clone();
        annotations.extend(own.annotations);
        let entity_response = self.entity.and_then(|own| own.override_response.clone());
        let access = own.access;
        let tool = McpTool {
            access: access.or_else(|| Some(builtin_access(&builtin.name, self.is_global))),
            annotations,
            description: own
                .description
                .or_else(|| Some(builtin.description.clone())),
            handler: Some(tools::handler(&builtin.name)),
            input: Some(builtin.input_schema.clone()),
            output: builtin.output_schema.clone(),
            override_response: own.override_response.or(entity_response),
        };
        Ok(self.item(&builtin.key, &builtin.name, tool, true))
    }

    fn own_tools(&self, builtins: &[&[Builtin]]) -> Result<Vec<Arc<McpItem>>> {
        let own = self.entity.into_iter().flat_map(|entity| &entity.tools);
        let is_builtin = |key: &str| {
            let mut builtins = builtins.iter().copied().flatten();
            builtins.any(|builtin| builtin.key == key)
        };
        own.filter(|(key, _)| !is_builtin(key))
            .filter_map(|(key, tool)| Some((key, tool.clone()?)))
            .map(|(key, tool)| {
                let input = with_slug(tool.input.as_deref());
                let tool = finish(key, tool.input(input))?;
                Ok(self.item(key, key, tool, false))
            })
            .collect()
    }

    fn setting(&self, key: &str) -> Option<&Option<McpTool>> {
        self.entity?.tools.get(key)
    }
}

fn problem(message: String) -> Error {
    Error::configuration("Error", message)
}

fn label(key: &str, annotations: &Document) -> String {
    let title = annotations.get("title").and_then(Value::as_str);
    title.unwrap_or(key).into()
}

fn finish(key: &str, mut tool: McpTool) -> Result<McpTool> {
    if tool.handler.is_none() {
        return Err(problem(format!("The MCP tool \"{key}\" has no handler.")));
    }
    if tool.description.is_none() {
        return Err(problem(format!(
            "The MCP tool \"{key}\" has no description."
        )));
    }
    tool.access.get_or_insert_with(default_access);
    Ok(tool)
}

fn with_slug(input: Option<&Value>) -> Value {
    let slug = json!({ "type": "string", "description": "The target slug." });
    let Some(input) = input.and_then(Value::as_object) else {
        return json!({
            "type": "object",
            "properties": { "slug": slug },
            "required": ["slug"],
            "additionalProperties": false,
        });
    };
    let mut input = input.clone();
    let mut properties = match input.get("properties") {
        Some(Value::Object(properties)) => properties.clone(),
        _ => Document::new(),
    };
    if properties.contains_key("slug") {
        return input.into();
    }
    properties.insert("slug".into(), slug);
    let required = input.get("required").and_then(Value::as_array);
    let required = required.into_iter().flatten().cloned();
    let required: Value = [Value::from("slug")].into_iter().chain(required).collect();
    input.extend(document! { "type": "object", "properties": properties, "required": required });
    input.into()
}

pub(super) fn items(config: &Config, options: &McpOptions) -> Result<Vec<Arc<McpItem>>> {
    let builtins = &*BUILTINS;
    let mut items = Vec::new();
    for collection in &config.collections {
        let target = Target {
            slug: &collection.slug,
            entity: options.collections.get(&collection.slug),
            is_global: false,
        };
        let has_auth = collection.auth.is_enabled();
        let has_duplicate = match collection.disable_duplicate {
            Some(is_disabled) => !is_disabled,
            None => !has_auth,
        };
        for builtin in &builtins.collection {
            let own = target.setting(&builtin.key);
            if builtin.requires_versions && !collection.versions.is_enabled()
                || builtin.requires_duplicate_enabled && !has_duplicate
                || builtin.requires_upload && !collection.upload.is_enabled()
                || matches!(own, Some(None))
            {
                continue;
            }
            items.push(target.builtin(builtin, own.and_then(Option::as_ref))?);
        }
        for builtin in builtins.auth.iter().filter(|_| has_auth) {
            if let Some(Some(own)) = target.setting(&builtin.key) {
                items.push(target.builtin(builtin, Some(own))?);
            }
        }
        items.extend(target.own_tools(&[&builtins.collection, &builtins.auth])?);
    }
    for global in &config.globals {
        let target = Target {
            slug: &global.slug,
            entity: options.globals.get(&global.slug),
            is_global: true,
        };
        for builtin in &builtins.global {
            let own = target.setting(&builtin.key);
            let is_off = matches!(own, Some(None));
            if is_off || builtin.requires_versions && !global.versions.is_enabled() {
                continue;
            }
            items.push(target.builtin(builtin, own.and_then(Option::as_ref))?);
        }
        items.extend(target.own_tools(&[&builtins.global])?);
    }
    items.extend(general_items(options, &builtins.top)?);
    Ok(items)
}

fn general_items(options: &McpOptions, builtins: &[Builtin]) -> Result<Vec<Arc<McpItem>>> {
    let mut items = Vec::new();
    let mut add = |key: &str, label: String, is_builtin: bool, kind: McpItemKind| {
        items.push(Arc::new(McpItem {
            config_key: key.into(),
            is_builtin,
            label,
            mcp_name: key.into(),
            kind,
        }));
    };
    for builtin in builtins {
        let tool = McpTool {
            access: Some(default_access()),
            annotations: builtin.annotations.clone(),
            description: Some(builtin.description.clone()),
            handler: Some(tools::handler(&builtin.name)),
            input: Some(builtin.input_schema.clone()),
            ..McpTool::default()
        };
        let label = label(&builtin.key, &tool.annotations);
        add(&builtin.key, label, true, McpItemKind::Tool(tool));
    }
    for (key, tool) in &options.tools {
        if builtins.iter().any(|builtin| builtin.key == *key) {
            continue;
        }
        let tool = finish(key, tool.clone())?;
        let label = label(key, &tool.annotations);
        add(key, label, false, McpItemKind::Tool(tool));
    }
    let titled = |key: &str, title: &str| match title {
        "" => key.to_owned(),
        title => title.to_owned(),
    };
    for (key, prompt) in &options.prompts {
        let mut prompt = prompt.clone();
        if prompt.handler.is_none() {
            return Err(problem(format!("The MCP prompt \"{key}\" has no handler.")));
        }
        prompt.access.get_or_insert_with(default_access);
        let label = titled(key, &prompt.title);
        add(key, label, false, McpItemKind::Prompt(prompt));
    }
    for (key, resource) in &options.resources {
        let mut resource = resource.clone();
        if resource.handler.is_none() {
            return Err(problem(format!(
                "The MCP resource \"{key}\" has no handler."
            )));
        }
        resource.access.get_or_insert_with(default_access);
        let label = titled(key, &resource.title);
        add(key, label, false, McpItemKind::Resource(resource));
    }
    Ok(items)
}
