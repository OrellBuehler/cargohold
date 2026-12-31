use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
    Result,
    closure::NODE_ENV,
    components::Components,
    emit::{Edited, Emitted, Left, group_left},
    merge::{Hashes, REMOVED, hash, merge, read, with_whole_items},
    migrations::write_migrations,
    module::publish,
    packages::advice,
    project::Project,
    rust::{align, format, format_wide_lines, quote, with_raw_sql, write},
};

const LOCK: &str = "port.lock.json";
const REPORT: &str = "port-report.md";

pub struct Target {
    pub folder: PathBuf,
    pub base: String,
    pub is_list: bool,
    pub panel: Option<PathBuf>,
    pub own_apps: Vec<(String, String)>,
}

impl Target {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            base: "crate::app".into(),
            is_list: false,
            panel: None,
            own_apps: Vec::new(),
        }
    }
}

pub fn write_data(emitted: &Emitted, folder: &Path) -> Result<()> {
    for app in &emitted.apps {
        let path = folder.join(format!("{}.json", app.name));
        write(&path, &app.data.to_string())?;
    }
    Ok(())
}

pub struct Written {
    pub files: usize,
    pub kept: Vec<String>,
    pub patches: Vec<String>,
    pub variables: Vec<String>,
}

pub fn write_modules(
    emitted: &mut Emitted,
    project: &Project<'_>,
    target: &Target,
) -> Result<Written> {
    publish(&mut emitted.modules);
    let temporary =
        std::env::temp_dir().join(format!("cargohold-port-output-{}", std::process::id()));
    let result = write_all(emitted, project, target, &temporary);
    let _ = fs::remove_dir_all(&temporary);
    result
}

fn write_all(
    emitted: &mut Emitted,
    project: &Project<'_>,
    target: &Target,
    temporary: &Path,
) -> Result<Written> {
    let paths: BTreeSet<&[String]> = emitted
        .modules
        .iter()
        .map(|module| module.path.as_slice())
        .collect();
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (id, module) in emitted.modules.iter().enumerate() {
        let is_folder = paths
            .iter()
            .any(|path| path.split_last().is_some_and(|(_, up)| up == module.path));
        let name = module.path.join("/");
        let name = match is_folder {
            true => format!("{name}/mod.rs"),
            false => format!("{name}.rs"),
        };
        files.insert(name, module.render(id, &emitted.modules, &target.base));
    }
    let mut top: Vec<String> = emitted
        .modules
        .iter()
        .filter(|module| module.path.len() == 1)
        .map(|module| module.path[0].clone())
        .collect();
    let root: String = top
        .iter()
        .map(|name| format!("pub mod {name};\n"))
        .collect();
    for (name, text) in &files {
        write(&temporary.join(name), text)?;
    }
    let mut kept = Vec::new();
    for migrations in emitted.migrations.values() {
        let folder = migrations.module.join("/");
        files.remove(&format!("{folder}.rs"));
        let written = write_migrations(migrations, &target.folder.join(&folder))?;
        kept.extend(written.kept.iter().map(|file| format!("{folder}/{file}")));
        emitted.left.extend(written.left);
    }
    write(&temporary.join("mod.rs"), &root)?;
    format(&temporary.join("mod.rs"))?;
    let mut has_wide_lines = false;
    for name in files.keys() {
        has_wide_lines |= format_wide_lines(&temporary.join(name))?;
    }
    if has_wide_lines {
        format(&temporary.join("mod.rs"))?;
    }

    let lock = read_lock(target)?;
    let mut new_lock: BTreeMap<String, Hashes> = BTreeMap::new();
    let mut names: Vec<String> = files.keys().cloned().collect();
    names.sort_by_key(|name| Reverse(module_of(name).matches('/').count()));
    let mut unused: BTreeSet<String> = BTreeSet::new();
    let mut by_hand: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for name in &names {
        let module = module_of(name);
        let mut text = with_raw_sql(&align(&fs::read_to_string(temporary.join(name))?));
        for child in &unused {
            if let Some((parent, child)) = child.rsplit_once('/')
                && parent == module
            {
                text = text.replacen(&format!("pub mod {child};\n"), "", 1);
            }
        }
        let path = target.folder.join(name);
        let old = fs::read_to_string(&path).ok();
        let own = own_modules(old.as_deref(), &path, &target.folder, &lock);
        let empty = Hashes::new();
        let merged = merge(
            &text,
            old.as_deref(),
            lock.get(name).unwrap_or(&empty),
            &own,
        );
        kept.extend(merged.kept.iter().map(|item| format!("{name}: {item}")));
        if merged.text.trim().is_empty() && module.contains('/') {
            unused.insert(module.into());
            files.remove(name);
            if merged.hashes.values().any(|hash| hash == REMOVED) {
                new_lock.insert(name.clone(), merged.hashes);
            }
            continue;
        }
        write(&path, &merged.text)?;
        new_lock.insert(name.clone(), merged.hashes);
        by_hand.insert(name, merged.kept);
    }
    for (name, hashes) in &lock {
        if files.contains_key(name) {
            continue;
        }
        let path = target.folder.join(name);
        let Ok(old) = fs::read_to_string(&path) else {
            continue;
        };
        let merged = merge("", Some(&old), hashes, &[]);
        match merged.kept.is_empty() {
            true => fs::remove_file(&path)?,
            false => kept.push(format!("{name} is no longer in the app")),
        }
    }
    let path = target.folder.join("mod.rs");
    let old = fs::read_to_string(&path).ok();
    top.extend(own_modules(old.as_deref(), &path, &target.folder, &lock));
    write(&path, &root_module(emitted, target, top))?;
    format(&path)?;
    for (name, hashes) in &mut new_lock {
        if !files.contains_key(name) {
            continue;
        }
        for item in read(&fs::read_to_string(target.folder.join(name))?).items {
            if !by_hand[name.as_str()].contains(&item.name)
                && let Some(known) = hashes.get_mut(&item.name)
            {
                *known = hash(&item.text);
            }
        }
    }
    write(
        &target.folder.join(LOCK),
        &format!("{}\n", serde_json::to_string_pretty(&new_lock)?),
    )?;
    let read = read_variables(&emitted.variables, &target.folder)?;
    let mut report = report(emitted);
    let patches = patches(&project.root);
    if !patches.is_empty() {
        let names: Vec<_> = patches.iter().map(|name| format!("- `{name}`\n")).collect();
        report += "\n## Patches\n\nThe app changes packages with these patches. Nothing of them is in the port, so check which changes it needs.\n\n";
        report += &names.concat();
    }
    if !target.is_list {
        let folder = target.folder.canonicalize()?;
        let components = Components::read(project, &emitted.apps, &folder);
        components.write(&folder)?;
        report += &components.report(&project.root, target.panel.as_deref())?;
        report += &types(emitted, project);
        report += &own_files(emitted, project, &target.folder)?;
        report += &environment(&emitted.variables, &read);
    }
    write(&target.folder.join(REPORT), &report)?;
    Ok(Written {
        files: files.len(),
        kept,
        patches,
        variables: read,
    })
}

fn read_lock(target: &Target) -> Result<BTreeMap<String, Hashes>> {
    let mut lock: BTreeMap<String, Hashes> = match fs::read(target.folder.join(LOCK)) {
        Ok(text) => serde_json::from_slice(&text)?,
        Err(_) => BTreeMap::new(),
    };
    for (file, hashes) in &mut lock {
        if let Ok(text) = fs::read_to_string(target.folder.join(file)) {
            *hashes = with_whole_items(std::mem::take(hashes), &text);
        }
    }
    Ok(lock)
}

pub fn edited(target: &Target) -> Result<Edited> {
    let mut edited = Edited::new();
    for (file, hashes) in read_lock(target)? {
        let text = fs::read_to_string(target.folder.join(&file));
        let items = read(text.as_deref().unwrap_or_default()).items;
        let is_removed = |name: &String, hash: &String| {
            (text.is_ok() || hash == REMOVED) && items.iter().all(|item| &item.name != name)
        };
        let names = hashes
            .iter()
            .filter(|(name, hash)| is_removed(name, hash))
            .map(|(name, _)| (name.clone(), String::new()))
            .chain(
                items
                    .iter()
                    .filter(|item| hashes.get(&item.name) != Some(&hash(&item.text)))
                    .map(|item| (item.name.clone(), item.text.clone())),
            )
            .collect();
        edited.insert(module_of(&file).into(), names);
    }
    Ok(edited)
}

fn module_of(file: &str) -> &str {
    file.trim_end_matches(".rs").trim_end_matches("/mod")
}

fn own_modules(
    old: Option<&str>,
    path: &Path,
    folder: &Path,
    lock: &BTreeMap<String, Hashes>,
) -> Vec<String> {
    let Some((old, parent)) = old.zip(path.parent()) else {
        return Vec::new();
    };
    if path.file_name().is_none_or(|name| name != "mod.rs") {
        return Vec::new();
    }
    read(old)
        .modules
        .into_iter()
        .filter(|name| {
            [format!("{name}.rs"), format!("{name}/mod.rs")]
                .iter()
                .map(|file| parent.join(file))
                .any(|file| {
                    let own = file.strip_prefix(folder).unwrap_or(&file);
                    file.is_file() && !lock.contains_key(&*own.to_string_lossy())
                })
        })
        .collect()
}

fn root_module(emitted: &Emitted, target: &Target, mut top: Vec<String>) -> String {
    for (_, path) in &target.own_apps {
        if let Some(first) = path.split("::").next()
            && !top.iter().any(|name| name == first)
        {
            top.push(first.into());
        }
    }
    top.sort();
    top.dedup();
    let visibility = if target.is_list { "" } else { "pub " };
    let mut text = String::from(
        "#![allow(clippy::collapsible_if, clippy::module_inception, clippy::needless_bool)]\n\n",
    );
    for name in top {
        text.push_str(&format!("{visibility}mod {name};\n"));
    }
    if !target.is_list {
        return text;
    }
    let mut apps: Vec<(String, String)> = emitted
        .apps
        .iter()
        .map(|app| (app.name.clone(), app.config.clone()))
        .filter(|(name, _)| !target.own_apps.iter().any(|(own, _)| own == name))
        .chain(target.own_apps.iter().cloned())
        .collect();
    apps.sort();
    text.push_str("\nuse cargohold::Config;\n\npub type App = fn(Config) -> Config;\n\n");
    text.push_str("pub const APPS: &[(&str, App)] = &[\n");
    for (name, config) in apps {
        text.push_str(&format!("({}, {config}),\n", Value::from(name)));
    }
    text.push_str("];\n");
    text
}

fn blocked(left: &[Left]) -> String {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for left in left {
        let blockers: BTreeSet<&str> = left.blockers.iter().map(|own| own.what.as_str()).collect();
        for blocker in &blockers {
            let (all, alone) = counts.entry(blocker).or_default();
            *all += 1;
            *alone += usize::from(blockers.len() == 1);
        }
    }
    if counts.is_empty() {
        return String::new();
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, (all, alone))| (Reverse(*all), Reverse(*alone)));
    let lines = counts.iter().map(|(blocker, (all, alone))| {
        format!("| {} | {all} | {alone} |\n", blocker.replace('|', "\\|"))
    });
    format!(
        "\n### What blocks functions\n\n\
         | It | Functions | Only that |\n| --- | --- | --- |\n{}",
        lines.collect::<String>()
    )
}

fn report(emitted: &Emitted) -> String {
    let counts = &emitted.counts;
    let mut text = format!(
        "# What was ported\n\nWritten by `cargohold-port`, do not edit.\n\n\
         | | Converted |\n| --- | --- |\n\
         | Apps | {} |\n| Collections | {} |\n| Globals | {} |\n| Blocks | {} |\n| Fields | {} |\n\
         | Endpoints | {} |\n| Functions | {} of {} |\n| Others that are written by hand | {} |\n\
         | Functions of up to 15 lines without a package, a promise or a call of Payload | {} of {} |\n",
        counts.apps,
        counts.collections,
        counts.globals,
        counts.blocks,
        counts.fields,
        counts.endpoints,
        counts.converted_functions,
        counts.functions,
        counts.functions_by_hand,
        counts.converted_short_functions,
        counts.short_functions,
    );
    let migrations: usize = emitted.migrations.values().map(|m| m.list.len()).sum();
    if migrations > 0 {
        text.push_str(&format!("| Migrations | {migrations} |\n"));
    }
    text.push_str("\n## Left to do\n\n");
    if emitted.left.is_empty() {
        text.push_str("Nothing.\n");
    }
    for (reason, count) in group_left(&emitted.left) {
        text.push_str(&format!("- {count} times: {reason}\n"));
    }
    text.push_str(&blocked(&emitted.left));
    let mut by_file: BTreeMap<&str, Vec<&Left>> = BTreeMap::new();
    for left in &emitted.left {
        by_file.entry(&left.file).or_default().push(left);
    }
    for (file, entries) in by_file {
        text.push_str(&format!("\n### {file}\n\n"));
        let lines: BTreeSet<String> = entries
            .iter()
            .map(|left| {
                let (detail, others) = match (&left.detail, left.blockers.as_slice()) {
                    (Some(detail), _) => (format!(" because it {detail}"), String::new()),
                    (None, []) => (String::new(), String::new()),
                    (None, [only]) => (format!(" because it {}", only.reason), String::new()),
                    (None, all) => {
                        let lines = all.iter().map(|own| match &own.location {
                            Some(location) => format!("  - {}, `{location}`\n", own.reason),
                            None => format!("  - {}\n", own.reason),
                        });
                        (format!(" for {} reasons", all.len()), lines.collect())
                    }
                };
                format!(
                    "- `{}` {}{detail}, `{}`\n{others}",
                    left.what, left.reason, left.location
                )
            })
            .collect();
        text.extend(lines);
    }
    if !emitted.plugins.is_empty() {
        text.push_str("\n## Plugins\n\n");
    }
    for (file, plugin) in &emitted.plugins {
        let name = &plugin.name;
        text.push_str(&match (&plugin.error, plugin.after.is_empty()) {
            (Some(error), _) => {
                format!("- `{name}` in `{file}` could not run while porting: {error}\n")
            }
            (None, true) => format!(
                "- `{name}` in `{file}` ran while porting, what it adds is part of the config\n"
            ),
            (None, false) => format!(
                "- `{name}` in `{file}` ran while porting, what it adds is part of the config, but it did not see what `{}` changes in the app's own collections\n",
                plugin.after.join("`, `")
            ),
        });
    }
    if !emitted.packages.is_empty() {
        text.push_str("\n## Packages\n\n| Package | What to do | Used in |\n| --- | --- | --- |\n");
    }
    for (package, files) in &emitted.packages {
        let mut names: Vec<String> = files.iter().map(|file| format!("`{file}`")).collect();
        if names.len() > 4 {
            let others = names.split_off(3).len();
            names.push(format!("{others} other files"));
        }
        let advice = advice(package);
        text.push_str(&format!(
            "| `{package}` | {advice} | {} |\n",
            names.join(", ")
        ));
    }
    text
}

fn types(emitted: &Emitted, project: &Project<'_>) -> String {
    let Some(app) = emitted.apps.first() else {
        return String::new();
    };
    let own = &app.data["typescript"]["outputFile"];
    let file = own.as_str().unwrap_or("payload-types.ts");
    let path = project.original_of(&app.folder, file);
    let path = path.strip_prefix(&project.root).unwrap_or(&path).display();
    let name = project.root.file_name().unwrap_or_default();
    format!(
        "\n## Types for the website\n\n`cargohold generate:types` writes `{file}` into the folder of the Rust app. \
         The website reads `{path}` in its own folder. To write there, set `TypescriptConfig::output_file` to the path \
         of that file, such as `../{}/{path}`.\n",
        name.to_string_lossy()
    )
}

fn own_files(emitted: &Emitted, project: &Project<'_>, folder: &Path) -> Result<String> {
    let (Some(app), mut code) = (emitted.apps.first(), String::new()) else {
        return Ok(String::new());
    };
    add_code(folder, &mut code)?;
    let places = code.split("app_path(\"").skip(1);
    let places: BTreeSet<&str> = places.filter_map(|rest| rest.split('"').next()).collect();
    let rows = places.into_iter().filter(|place| *place != ".");
    let rows = rows.filter_map(|place| {
        let original = project.original_of(&app.folder, place);
        let original = original.strip_prefix(&project.root).ok()?;
        let is_known = project.root.join(original).exists();
        is_known.then(|| format!("- `{}` as `{place}`\n", original.display()))
    });
    let rows: String = rows.collect();
    Ok(match rows.is_empty() {
        true => rows,
        false => format!(
            "\n## Files\n\nThe functions of the app use these. Copy them from the original into the folder of the Rust app.\n\n{rows}"
        ),
    })
}

fn patches(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for folder in root.ancestors() {
        for patches in ["patches", ".yarn/patches"] {
            let entries = fs::read_dir(folder.join(patches));
            let names = entries.into_iter().flatten().flatten();
            let names = names.map(|entry| entry.file_name().to_string_lossy().into_owned());
            let names = names.filter(|name| name.ends_with(".patch"));
            found.extend(names.map(|name| format!("{patches}/{name}")));
        }
        if !found.is_empty() || folder.join(".git").exists() {
            break;
        }
    }
    found.sort();
    found
}

fn read_variables(variables: &BTreeMap<String, String>, folder: &Path) -> Result<Vec<String>> {
    let mut code = String::new();
    add_code(folder, &mut code)?;
    let is_read = |name: &str| match name {
        NODE_ENV => code.contains("node_env()") || code.contains(&quote(name)),
        name => code.contains(&quote(name)),
    };
    let names = variables.keys().filter(|name| is_read(name));
    Ok(names.cloned().collect())
}

fn environment(variables: &BTreeMap<String, String>, read: &[String]) -> String {
    let mut unread = variables.clone();
    unread.retain(|name, _| !read.contains(name));
    let mut text = String::new();
    if read.is_empty() && unread.is_empty() {
        return text;
    }
    text.push_str("\n## Environment variables\n");
    if !read.is_empty() {
        text.push_str("\nThe Rust code reads the same variables as the app:\n\n");
    }
    for name in read {
        text.push_str(&format!("- `{name}`\n"));
    }
    if read.iter().any(|name| name == NODE_ENV) {
        text.push_str(
            "\nWithout `NODE_ENV`, a release build is in `production` and a debug build in `development`, like `next start` and `next dev`.\n",
        );
    }
    if !unread.is_empty() {
        text.push_str("\nThe app reads these variables too, but the Rust code does not:\n\n");
    }
    for (name, location) in unread {
        text.push_str(&format!("- `{name}`, `{location}`\n"));
    }
    text
}

fn add_code(folder: &Path, code: &mut String) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            add_code(&path, code)?;
        } else if path.extension().is_some_and(|own| own == "rs") {
            code.push_str(&fs::read_to_string(&path)?);
        }
    }
    Ok(())
}
