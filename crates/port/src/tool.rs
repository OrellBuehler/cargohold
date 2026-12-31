use std::{
    fs,
    path::{Path, PathBuf},
};

use oxc::allocator::Allocator;
use serde_json::Value;

use crate::{
    Result,
    emit::{Counts, Emitter, group_left},
    graph::Graph,
    instrument::{Captures, instrument},
    output::{Target, Written, edited, write_data, write_modules},
    project::{Project, find_config},
};

pub struct Port {
    pub root: PathBuf,
    pub configs: Vec<PathBuf>,
    pub captures: Vec<String>,
    pub data: Option<PathBuf>,
    pub target: Target,
}

pub struct Ported {
    pub config: String,
    pub database: Option<String>,
    pub uploads: Vec<String>,
    pub written: Written,
    pub counts: Counts,
    pub left: Vec<(&'static str, usize)>,
}

fn existing(path: &Path) -> Result<PathBuf> {
    path.canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()).into())
}

fn payload_version(root: &Path) -> Option<String> {
    let package = root
        .ancestors()
        .find_map(|folder| fs::read(folder.join("node_modules/payload/package.json")).ok())?;
    let package: Value = serde_json::from_slice(&package).ok()?;
    package["version"].as_str().map(Into::into)
}

fn check_version(root: &Path) -> Result<()> {
    match payload_version(root) {
        Some(version) if version.starts_with("3.") => Err(format!(
            "The app uses Payload {version}, and Cargohold matches Payload 4. Upgrade the app first, Payload's tool changes the code: npx @payloadcms/codemod upgrade"
        )
        .into()),
        _ => Ok(()),
    }
}

fn uploads(config: &Value) -> Vec<String> {
    let collections = config["collections"].as_array().into_iter().flatten();
    collections
        .filter_map(|own| own["upload"]["staticDir"].as_str())
        .map(Into::into)
        .collect()
}

pub fn port(port: &Port) -> Result<Ported> {
    let root = existing(&port.root)?;
    check_version(&root)?;
    let configs: Vec<PathBuf> = match port.configs.as_slice() {
        [] => vec![find_config(&root)?],
        configs => configs
            .iter()
            .map(|config| existing(config))
            .collect::<Result<_>>()?,
    };
    let allocator = Allocator::default();
    let project = Project::load(&allocator, &root, &configs)?;
    let captures = ["buildConfig".to_string()]
        .into_iter()
        .chain(port.captures.iter().cloned())
        .collect();
    let files = instrument(&project, &Captures(captures));
    let start = match port.target.is_list {
        true => std::env::current_dir()?,
        false => root.clone(),
    };
    let mut graph = Graph::read(&root, &configs, files, &start)?;
    graph.find_written(&project.texts());
    crate::literals::add(&mut graph, &project);
    for config in &graph.configs {
        if let Some(error) = &config.error {
            eprintln!("{} could not be read: {error}", config.entry.display());
        }
    }
    if graph.configs.iter().all(|config| config.error.is_some()) {
        return Err("No config could be read. Install the app's packages and set the variables it needs in .env, then try again.".into());
    }
    let target = &port.target;
    let mut emitted = Emitter::new(&project, &graph, edited(target)?, &target.base).emit();
    if let Some(folder) = &port.data {
        write_data(&emitted, folder)?;
    }
    let written = write_modules(&mut emitted, &project, target)?;
    let app = emitted.apps.first();
    Ok(Ported {
        config: app.map(|app| app.config.clone()).unwrap_or_default(),
        database: app
            .and_then(|app| app.data["db"]["name"].as_str())
            .map(Into::into),
        uploads: app.map(|app| uploads(&app.data)).unwrap_or_default(),
        written,
        left: group_left(&emitted.left).into_iter().collect(),
        counts: emitted.counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_with_payload_3_has_to_be_upgraded_first() {
        let root = std::env::temp_dir().join(format!("cargohold-version-{}", std::process::id()));
        let package = root.join("node_modules/payload");
        let app = root.join("apps/site");
        fs::create_dir_all(&package).unwrap();
        fs::create_dir_all(&app).unwrap();
        let answer = |version: &str| {
            let text = format!("{{ \"version\": \"{version}\" }}");
            fs::write(package.join("package.json"), text).unwrap();
            check_version(&app).map_err(|error| error.to_string())
        };
        assert_eq!(answer("4.0.0-beta.15"), Ok(()));
        let message = answer("3.75.0").unwrap_err();
        assert!(message.contains("The app uses Payload 3.75.0"), "{message}");
        fs::remove_dir_all(root).unwrap();
    }
}
