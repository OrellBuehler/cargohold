use std::path::{Path, PathBuf};

use oxc::allocator::Allocator;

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
    pub written: Written,
    pub counts: Counts,
    pub left: Vec<(&'static str, usize)>,
}

fn existing(path: &Path) -> Result<PathBuf> {
    path.canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()).into())
}

pub fn port(port: &Port) -> Result<Ported> {
    let root = existing(&port.root)?;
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
    let graph = Graph::read(&root, &configs, files, &start)?;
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
        written,
        left: group_left(&emitted.left).into_iter().collect(),
        counts: emitted.counts,
    })
}
