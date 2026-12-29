use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::{
    project::{File, Project, Source},
    translate,
};

pub type Packages = BTreeMap<String, BTreeSet<String>>;

const BUILT_IN: &[&str] = &[
    "assert",
    "buffer",
    "child_process",
    "crypto",
    "events",
    "fs",
    "http",
    "https",
    "module",
    "net",
    "os",
    "path",
    "process",
    "stream",
    "timers",
    "url",
    "util",
    "zlib",
];

const BROWSER: &[&str] = &[
    "admin-bar",
    "live-preview",
    "next",
    "react",
    "tanstack-start",
    "ui",
];

pub fn packages(project: &Project<'_>) -> Packages {
    let mut packages = Packages::new();
    let is_own = |file: &&File| !file.is_client() && file.path.starts_with(&project.root);
    for file in project.files.iter().filter(is_own) {
        let used: HashSet<_> = file.used_symbols().collect();
        for (symbol, import) in &file.imports {
            let Source::Package(specifier) = &import.from else {
                continue;
            };
            let name = name(specifier);
            if used.contains(symbol) && name != "payload" && !name.starts_with('.') {
                packages.entry(name).or_default().insert(file.name.clone());
            }
        }
    }
    packages
}

fn name(specifier: &str) -> String {
    let parts = match specifier.starts_with('@') {
        true => 2,
        false => 1,
    };
    let name: Vec<&str> = specifier.split('/').take(parts).collect();
    let name = name.join("/");
    match BUILT_IN.contains(&name.as_str()) {
        true => format!("node:{name}"),
        false => name,
    }
}

const ADAPTERS: &[(&str, &str)] = &[
    (
        "@payloadcms/db-mongodb",
        "done, the config uses `cargohold::mongodb`",
    ),
    (
        "@payloadcms/db-postgres",
        "done, the config uses `cargohold::postgres`",
    ),
    (
        "@payloadcms/db-sqlite",
        "done, the config uses `cargohold::sqlite`",
    ),
    (
        "@payloadcms/db-vercel-postgres",
        "done, the config uses `cargohold::postgres`",
    ),
    (
        "@payloadcms/email-nodemailer",
        "done, the config uses `cargohold::smtp_email`",
    ),
    (
        "@payloadcms/email-resend",
        "done, the config uses `cargohold::resend_email`",
    ),
    (
        "@payloadcms/kv-redis",
        "done, the config uses `cargohold::redis_kv`",
    ),
    (
        "@payloadcms/transformer-sharp",
        "done, the config uses `cargohold::sharp_transformer`",
    ),
    (
        "@payloadcms/plugin-ecommerce",
        "done, the config uses `cargohold::plugins::ecommerce`",
    ),
    (
        "@payloadcms/plugin-form-builder",
        "done, the config uses `cargohold::plugins::form_builder`",
    ),
    (
        "@payloadcms/plugin-import-export",
        "done, the config uses `cargohold::plugins::import_export`",
    ),
    (
        "@payloadcms/plugin-mcp",
        "done, the config uses `cargohold::plugins::mcp`",
    ),
    (
        "@payloadcms/plugin-multi-tenant",
        "done, the config uses `cargohold::plugins::multi_tenant`",
    ),
    (
        "@payloadcms/plugin-nested-docs",
        "done, the config uses `cargohold::plugins::nested_docs`",
    ),
    (
        "@payloadcms/plugin-redirects",
        "done, the config uses `cargohold::plugins::redirects`",
    ),
    (
        "@payloadcms/plugin-search",
        "done, the config uses `cargohold::plugins::search`",
    ),
    (
        "@payloadcms/plugin-sentry",
        "done, the config uses `cargohold::plugins::sentry`",
    ),
    (
        "@payloadcms/plugin-seo",
        "done, the config uses `cargohold::plugins::seo`",
    ),
    (
        "@payloadcms/plugin-stripe",
        "done, the config uses `cargohold::plugins::stripe`",
    ),
    (
        "@payloadcms/richtext-lexical",
        "done, the editors use `cargohold::richtext`",
    ),
    (
        "@payloadcms/storage-azure",
        "done, the config uses `cargohold::storage`",
    ),
    (
        "@payloadcms/storage-gcs",
        "done, the config uses `cargohold::storage`",
    ),
    (
        "@payloadcms/storage-r2",
        "done, the config uses `cargohold::storage`",
    ),
    (
        "@payloadcms/storage-s3",
        "done, the config uses `cargohold::storage`",
    ),
    (
        "@payloadcms/storage-vercel-blob",
        "done, the config uses `cargohold::storage`",
    ),
    (
        "drizzle-orm",
        "queries with `sql` are converted, write others in SQL",
    ),
    ("nodemailer", "`cargohold::smtp_email` sends the emails"),
];

pub fn advice(name: &str) -> &'static str {
    if name == "node:crypto" {
        return "hashes, signatures and random values are in `cargohold::js`";
    }
    if name == "node:path" {
        return "the most used functions are in `cargohold::js`, others are listed as left to do";
    }
    if name.starts_with("node:") {
        return "part of Node, use Rust's standard library";
    }
    if name == "zod" {
        return "schemas are in `cargohold::js`, the few that are not are listed as left to do";
    }
    if name.starts_with("@sentry/") {
        return "build with the feature `sentry` and set `SENTRY_DSN`, see docs/monitoring.md";
    }
    if translate::is_known_package(name) {
        return "the most used functions are in `cargohold::js`, others are listed as left to do";
    }
    let adapter = ADAPTERS.iter().find(|(own, _)| *own == name);
    if let Some((_, advice)) = adapter {
        return advice;
    }
    let is_website = |own: &str| BROWSER.iter().any(|browser| own.starts_with(browser));
    let own = match name.strip_prefix("@payloadcms/") {
        Some(own) if !is_website(own) => own,
        None if !is_website(name) => return "look for a crate, or write the part you need",
        _ => return "belongs to the browser or the website, not to the server",
    };
    match own.split('-').next().unwrap_or_default() {
        "db" => "choose a database in the config, such as `cargohold::postgres`",
        "drizzle" => "queries with `sql` are converted, write others in SQL",
        "email" | "storage" => "use Cargohold's own adapter",
        "plugin" => "use Cargohold's version of the plugin",
        "richtext" => "use Cargohold's rich text",
        _ => "use Cargohold's version",
    }
}
