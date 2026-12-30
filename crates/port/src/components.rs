use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component as Part, Path, PathBuf},
    process::Command,
};

use oxc::{
    allocator::Allocator,
    ast::ast::{BindingPattern, Declaration, Expression, Statement},
    parser::Parser,
    span::SourceType,
};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    Result,
    emit::App,
    json::key,
    project::{Project, find_file},
    rust::write,
};

pub const FILE: &str = "components.json";

const IMPORT_MAPS: &[&str] = &[
    "src/app/(payload)/admin/importMap.js",
    "app/(payload)/admin/importMap.js",
];

const OWN_PACKAGES: &[&str] = &[
    "@payloadcms/next",
    "@payloadcms/richtext-lexical",
    "@payloadcms/ui",
];

const CONFIG: &[&str] = &[
    "avatar.Component",
    "components.actions",
    "components.afterDashboard",
    "components.afterLogin",
    "components.afterNav",
    "components.afterNavLinks",
    "components.beforeDashboard",
    "components.beforeLogin",
    "components.beforeNav",
    "components.beforeNavLinks",
    "components.graphics.Icon",
    "components.graphics.Logo",
    "components.header",
    "components.logout.Button",
    "components.Nav",
    "components.providers",
    "components.settingsMenu",
];

const COLLECTION: &[&str] = &[
    "afterList",
    "afterListTable",
    "beforeList",
    "beforeListTable",
    "Description",
    "Icon",
    "listMenuItems",
    "views.list.actions",
    "views.list.Component",
    "views.list.NoResults",
];

const VIEW: &[&str] = &["actions", "Component", "tab.Component", "tab.Pill"];

const UPLOAD: &[&str] = &["controls", "filePreview", "toolbarActions"];

#[derive(Default)]
pub struct Components {
    pub targets: BTreeMap<String, String>,
    pub missing: BTreeSet<String>,
    pub server_props: BTreeMap<String, Vec<String>>,
    own_files: BTreeMap<String, String>,
    names: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Review {
    name: String,
    files: Vec<PathBuf>,
    findings: Vec<Finding>,
}

#[derive(Deserialize)]
struct Finding {
    file: PathBuf,
    line: usize,
    reason: String,
}

fn at<'v>(value: &'v Value, path: &str) -> &'v Value {
    path.split('.').fold(value, |value, key| &value[key])
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn values(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_object().into_iter().flat_map(Map::values)
}

impl Components {
    pub fn read(project: &Project<'_>, apps: &[App], out: &Path) -> Self {
        let mut found = Self::default();
        for app in apps {
            found.config(&app.data);
            let base = match app.data["admin"]["importMap"]["baseDir"].as_str() {
                Some(base) => project.original_of(&app.folder, base),
                None => project.root.clone(),
            };
            found.locate(project, app, &base, out);
        }
        found
    }

    fn locate(&mut self, project: &Project<'_>, app: &App, base: &Path, out: &Path) {
        let generated = IMPORT_MAPS
            .iter()
            .find_map(|file| fs::read_to_string(project.root.join(file)).ok())
            .map(|source| imported(&source))
            .unwrap_or_default();
        let names: BTreeSet<String> = self.names.union(&generated).cloned().collect();
        for name in names {
            let (path, export) = name.split_once('#').unwrap_or((&name, "default"));
            let file = match path.starts_with(['.', '/']) {
                true => {
                    let path = path.trim_start_matches('/');
                    let mut files = [base, &project.root]
                        .map(|base| base.join(path))
                        .into_iter();
                    files.find_map(|file| find_file(&file))
                }
                false => project.resolve_from(&app.folder, path),
            };
            let is_package = !path.starts_with(['.', '/', '~', '#']) && !path.starts_with("@/");
            let target = match file {
                Some(file) => {
                    self.own_files
                        .insert(name.clone(), format!("{}#{export}", file.display()));
                    relative(out, &file)
                }
                None if is_package => path.into(),
                None => {
                    if !generated.contains(&name) {
                        self.missing.insert(name);
                    }
                    continue;
                }
            };
            self.targets
                .insert(name.clone(), format!("{target}#{export}"));
        }
    }

    fn add(&mut self, component: &Value) {
        let (path, export) = match component {
            Value::Array(components) => {
                components.iter().for_each(|component| self.add(component));
                return;
            }
            Value::String(path) => (path.as_str(), None),
            Value::Object(object) => match object.get("path").and_then(Value::as_str) {
                Some(path) => (path, object.get("exportName").and_then(Value::as_str)),
                None => return,
            },
            _ => return,
        };
        let (path, own) = path.split_once('#').unwrap_or((path, "default"));
        if path.is_empty() || is_own(path) {
            return;
        }
        let name = format!("{path}#{}", export.unwrap_or(own));
        if let Some(props) = component["serverProps"].as_object() {
            let props = props.keys().cloned().collect();
            self.server_props.insert(name.clone(), props);
        }
        self.names.insert(name);
    }

    fn add_all(&mut self, value: &Value, paths: &[&str]) {
        for path in paths {
            self.add(at(value, path));
        }
    }

    fn config(&mut self, config: &Value) {
        let admin = &config["admin"];
        self.add_all(admin, CONFIG);
        let components = &admin["components"];
        for item in list(&components["userMenuSettingsItems"]) {
            self.add(item);
            self.add(&item["items"]);
        }
        for tab in list(at(components, "sidebar.tabs.items")) {
            self.add_all(tab, &["components.Icon", "components.Content"]);
        }
        for view in values(&components["views"]) {
            self.add(&view["Component"]);
        }
        for widget in list(at(admin, "dashboard.widgets")) {
            self.add(&widget["Component"]);
            self.fields(&widget["fields"]);
        }
        for dependency in values(&admin["dependencies"]) {
            self.add(&dependency["path"]);
        }
        self.fields(&config["blocks"]);
        for collection in list(&config["collections"]) {
            self.entity(collection);
            let upload = at(collection, "upload.admin.components");
            self.add_all(upload, UPLOAD);
            for preview in values(&upload["filePreview"]) {
                self.add(preview);
            }
        }
        list(&config["globals"]).for_each(|global| self.entity(global));
    }

    fn entity(&mut self, entity: &Value) {
        self.fields(&entity["fields"]);
        let components = &entity["admin"]["components"];
        self.add_all(components, COLLECTION);
        values(&components["edit"]).for_each(|component| self.add(component));
        for (key, view) in components["views"].as_object().into_iter().flatten() {
            match key.as_str() {
                "edit" => values(view).for_each(|view| self.add_all(view, VIEW)),
                "list" => {}
                _ => self.add(&view["Component"]),
            }
        }
    }

    fn fields(&mut self, fields: &Value) {
        for field in list(fields) {
            for key in ["blocks", "fields", "tabs"] {
                self.fields(&field[key]);
            }
            self.add(&field["admin"]["jsx"]);
            values(&field["admin"]["components"]).for_each(|component| self.add(component));
        }
    }

    pub fn write(&self, out: &Path) -> Result<()> {
        let path = out.join(FILE);
        let mut own: BTreeMap<String, Value> = match fs::read(&path) {
            Ok(text) => serde_json::from_slice(&text)
                .map_err(|error| format!("{}: {error}", path.display()))?,
            Err(_) if self.targets.is_empty() => return Ok(()),
            Err(_) => BTreeMap::new(),
        };
        for (name, target) in &self.targets {
            own.entry(name.clone())
                .or_insert_with(|| target.clone().into());
        }
        write(&path, &format!("{}\n", serde_json::to_string_pretty(&own)?))
    }

    pub fn report(&self, root: &Path, panel: Option<&Path>) -> Result<String> {
        let mut text = String::new();
        if !self.targets.is_empty() {
            text.push_str(&format!(
                "\n## Components of the admin panel\n\n`{FILE}` lists {} for the build of the panel. The build \
                 stops for each one that runs on the server in Payload and is not checked yet.\n",
                match self.targets.len() {
                    1 => "one component".into(),
                    count => format!("{count} components"),
                }
            ));
        }
        for name in &self.missing {
            text.push_str(&format!("\n- `{name}` was not found"));
        }
        for (name, props) in &self.server_props {
            text.push_str(&format!(
                "\n- `{name}` has `serverProps` ({}). Cargohold never sends them, so move what the \
                 browser may see to `clientProps`",
                props.join(", ")
            ));
        }
        if !self.missing.is_empty() || !self.server_props.is_empty() {
            text.push('\n');
        }
        let Some(panel) = panel.filter(|_| !self.own_files.is_empty()) else {
            return Ok(text);
        };
        let reviews = reviews(&self.own_files, panel)?;
        if reviews.is_empty() {
            return Ok(text);
        }
        text.push_str(&format!(
            "\n### Server components to check before they go to the browser\n\nPayload runs these on \
             the server. Here they run in the browser, where anyone can read their code, also \
             without a login. Look at each file, then change its entry in `{FILE}` to `{{ \"component\": \"…\", \"browserSafe\": true }}`.\n\n"
        ));
        let place = |file: &Path| relative(root, file);
        for review in &reviews {
            let files: Vec<String> = review
                .files
                .iter()
                .map(|file| format!("`{}`", place(file)))
                .collect();
            text.push_str(&format!("- `{}`: {}\n", review.name, files.join(", ")));
            for finding in &review.findings {
                text.push_str(&format!(
                    "  - `{}:{}` {}\n",
                    place(&finding.file),
                    finding.line,
                    finding.reason
                ));
            }
        }
        Ok(text)
    }
}

fn reviews(files: &BTreeMap<String, String>, panel: &Path) -> Result<Vec<Review>> {
    let list = std::env::temp_dir().join(format!("cargohold-port-{}.json", std::process::id()));
    fs::write(&list, serde_json::to_vec(files)?)?;
    let output = Command::new("bun")
        .arg("--no-install")
        .arg(panel.join("build.ts"))
        .arg("--components")
        .arg(&list)
        .arg("--list")
        .output();
    fs::remove_file(&list)?;
    let output = output.map_err(|error| format!("Bun could not be started: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn is_own(path: &str) -> bool {
    OWN_PACKAGES.iter().any(|package| {
        path.strip_prefix(package)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn imported(source: &str) -> BTreeSet<String> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    let mut names = BTreeSet::new();
    for statement in &parsed.program.body {
        let Statement::ExportDeclaration(export) = statement else {
            continue;
        };
        let Declaration::VariableDeclaration(variables) = &export.declaration else {
            continue;
        };
        for declarator in &variables.declarations {
            let (BindingPattern::BindingIdentifier(id), Some(Expression::ObjectExpression(map))) =
                (&declarator.id, &declarator.init)
            else {
                continue;
            };
            if id.name != "importMap" {
                continue;
            }
            let keys = map
                .properties
                .iter()
                .filter_map(|property| key(&property.as_property()?.key));
            names.extend(keys.filter(|name| !is_own(name.split('#').next().unwrap_or_default())));
        }
    }
    names
}

pub fn relative(from: &Path, to: &Path) -> String {
    let from: Vec<Part<'_>> = from.components().collect();
    let to: Vec<Part<'_>> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); from.len() - shared];
    parts.extend(
        to[shared..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    match parts.is_empty() {
        true => ".".into(),
        false => parts.join("/"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn components_are_found_all_over_the_config() {
        let config = json!({
            "admin": {
                "components": {
                    "graphics": { "Logo": "/components/Logo" },
                    "providers": ["@/providers/Theme#Theme", "@payloadcms/ui#Banner"],
                    "views": { "own": { "Component": { "path": "/views/Own#Own" }, "path": "/own" } },
                },
            },
            "collections": [{
                "admin": {
                    "components": {
                        "edit": { "SaveButton": "/components/Save#Save" },
                        "views": { "edit": { "api": { "tab": { "label": "API", "Pill": "/Pill#Pill" } } } },
                    },
                },
                "fields": [{
                    "type": "blocks",
                    "blocks": [{ "fields": [{
                        "admin": { "components": { "Field": {
                            "exportName": "Color",
                            "path": "/fields/Color",
                            "serverProps": { "secret": "a" },
                        } } },
                    }] }],
                }],
            }],
        });
        let mut found = Components::default();
        found.config(&config);
        let names: Vec<&str> = found.names.iter().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "/Pill#Pill",
                "/components/Logo#default",
                "/components/Save#Save",
                "/fields/Color#Color",
                "/views/Own#Own",
                "@/providers/Theme#Theme",
            ]
        );
        assert_eq!(found.server_props["/fields/Color#Color"], ["secret"]);
    }

    #[test]
    fn payloads_list_is_read() {
        let source = "import { A as A_1 } from '@/A'
export const importMap = {
  '@/A#A': A_1,
  '@payloadcms/ui/rsc#B': B_1,
}
";
        assert_eq!(imported(source), BTreeSet::from(["@/A#A".to_string()]));
    }

    #[test]
    fn paths_lead_from_one_folder_to_the_other() {
        let path = relative(Path::new("/a/b/c"), Path::new("/a/d/e.tsx"));
        assert_eq!(path, "../../d/e.tsx");
    }
}
