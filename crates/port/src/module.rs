use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::{
    emit::ModuleId,
    rust::{Before, is_keyword, names},
    shapes::{PLUGIN_NAMES, is_richtext},
};

const BUILDERS: &[&str] = &[
    "array",
    "blocks",
    "checkbox",
    "code",
    "collapsible",
    "date",
    "email",
    "field",
    "group",
    "join",
    "json",
    "number",
    "point",
    "radio",
    "relationship",
    "rich_text",
    "row",
    "select",
    "slug",
    "tab",
    "tabs",
    "text",
    "textarea",
    "ui",
    "unlabeled_collapsible",
    "unnamed_group",
    "unnamed_tab",
    "upload",
];

const FUNCTIONS: &[&str] = &[
    "console_email",
    "count_runnable_or_active_jobs",
    "database_kv",
    "json_response",
    "mongodb",
    "now_iso",
    "postgres",
    "read_data",
    "redis_kv",
    "resend_email",
    "sharp_transformer",
    "smtp_email",
    "sqlite",
];

const STORAGE: &[&str] = &[
    "AzureStorage",
    "ClientUpload",
    "ClientUploads",
    "GcsStorage",
    "R2Storage",
    "S3Storage",
    "VercelBlobStorage",
];

const GIVEN_FUNCTIONS: &[&str] = &[
    "date_text",
    "iso_date",
    "now_ms",
    "utc_text",
    "valid_iso_date",
];

pub const JS_FUNCTIONS: &[&str] = &[
    "access_results",
    "access_value",
    "add",
    "add_breadcrumb",
    "add_response_header",
    "add_response_headers",
    "addresses",
    "app_path",
    "as_int_n",
    "as_uint_n",
    "basename",
    "big_add",
    "big_divide",
    "big_int",
    "big_multiply",
    "big_power",
    "big_remainder",
    "big_shift_left",
    "big_shift_right",
    "big_subtract",
    "big_text",
    "byte_at",
    "byte_list",
    "byte_part",
    "bytes_of",
    "bytes_response",
    "capture_exception",
    "capture_message",
    "capture_value",
    "change_collection",
    "change_field",
    "clear_timer",
    "clz32",
    "collections_by_slug",
    "commit_if_open",
    "commit_transaction",
    "context_of",
    "count_of",
    "create_auth_token",
    "date_of",
    "date_parse",
    "date_text",
    "db_context",
    "decode_uri",
    "decode_uri_component",
    "dirname",
    "emails_of",
    "empty_list",
    "empty_response",
    "encode_uri",
    "encode_uri_component",
    "entries",
    "entries_mut",
    "environment",
    "error_from",
    "escaped_html",
    "every",
    "expired_payload_cookie",
    "extname",
    "extract_jwt",
    "fetch",
    "field_error",
    "field_errors",
    "fields_to_sign",
    "from_entries",
    "fround",
    "generate_cookie",
    "get_date",
    "get_day",
    "get_full_year",
    "get_hours",
    "get_milliseconds",
    "get_minutes",
    "get_month",
    "get_seconds",
    "get_timezone_offset",
    "get_utc_date",
    "get_utc_day",
    "get_utc_full_year",
    "get_utc_hours",
    "get_utc_milliseconds",
    "get_utc_minutes",
    "get_utc_month",
    "get_utc_seconds",
    "has_headers",
    "headers",
    "hmac_sha1",
    "hmac_sha256",
    "hmac_sha256_hex",
    "hmac_sha512",
    "hypot",
    "imul",
    "in_background",
    "in_radix",
    "init_transaction",
    "is_absolute",
    "is_same_secret",
    "iso_date",
    "join_bytes",
    "join_lists",
    "join_paths",
    "joins_of",
    "jwt_sign",
    "kept_numbers",
    "keys",
    "kill_transaction",
    "largest",
    "letters_of",
    "list_of",
    "listed_blocks",
    "listed_collections",
    "listed_globals",
    "listed_localization",
    "local_time",
    "locales_of",
    "md5",
    "method_of",
    "nanoid",
    "node_env",
    "now_ms",
    "numbers",
    "objects_mut",
    "open_transaction",
    "pair",
    "parse_float",
    "parse_int",
    "parse_json",
    "part_of",
    "payload_cookie",
    "payload_secret",
    "populate_of",
    "random",
    "random_bytes",
    "random_hex",
    "random_int",
    "random_uuid",
    "read_big_int64_be",
    "read_big_int64_le",
    "read_big_uint64_be",
    "read_big_uint64_le",
    "read_form",
    "read_int16_be",
    "read_int16_le",
    "read_int32_be",
    "read_int32_le",
    "read_json",
    "read_text",
    "read_uint16_be",
    "read_uint16_le",
    "read_uint32_be",
    "read_uint32_le",
    "recode",
    "relative_path",
    "request_copy",
    "request_in",
    "request_url",
    "request_with",
    "resolved_path",
    "revalidate_path",
    "revalidate_path_as",
    "revalidate_tag",
    "revalidate_tag_as",
    "roll_back_if_open",
    "run",
    "run_async",
    "search_params",
    "select_of",
    "set_date",
    "set_full_year",
    "set_hours",
    "set_interval",
    "set_milliseconds",
    "set_minutes",
    "set_month",
    "set_response_header",
    "set_seconds",
    "set_timeout",
    "set_utc_date",
    "set_utc_full_year",
    "set_utc_hours",
    "set_utc_milliseconds",
    "set_utc_minutes",
    "set_utc_month",
    "set_utc_seconds",
    "settled",
    "sha1",
    "sha256",
    "sha256_hex",
    "sha512",
    "sign",
    "sleep",
    "smallest",
    "sort_documents",
    "sql",
    "sql_list",
    "sql_name",
    "sql_number",
    "status_code",
    "stringify",
    "stringify_with",
    "sum_of",
    "table_exists",
    "text_of",
    "text_response",
    "time_of",
    "to_fixed",
    "to_int32",
    "try_sort_documents",
    "user_of",
    "utc_text",
    "utc_time",
    "valid_iso_date",
    "validity",
    "values",
    "values_mut",
    "within",
    "without",
    "working_folder",
];

const LOCAL_API: &[&str] = &[
    "auth",
    "cancel",
    "count",
    "count_global_versions",
    "count_versions",
    "create",
    "delete",
    "delete_by_id",
    "duplicate",
    "find",
    "find_by_id",
    "find_distinct",
    "find_global",
    "find_global_version_by_id",
    "find_global_versions",
    "find_version_by_id",
    "find_versions",
    "forgot_password",
    "handle_schedules",
    "login",
    "queue",
    "reset_password",
    "restore_global_version",
    "restore_version",
    "run",
    "unlock",
    "update",
    "update_by_id",
    "update_global",
    "verify_email",
];

const TRAITS: &[(&str, &[&str])] = &[
    ("Class", &["is_api_error", "is_made_by"]),
    (
        "Append",
        &["append", "append_all", "append_all_at", "append_at"],
    ),
    ("Assign", &["assign", "assign_at", "with", "with_all"]),
    ("ChangeFile", &["change_file", "set_file"]),
    (
        "DefaultValidators",
        &[
            "valid_checkbox",
            "valid_code",
            "valid_date",
            "valid_email",
            "valid_number",
            "valid_password",
            "valid_point",
            "valid_text",
            "valid_textarea",
            "valid_username",
        ],
    ),
    ("Entities", &["collection_slug", "global_slug"]),
    ("Header", &["add_header", "cookie", "header", "set_header"]),
    (
        "Js",
        &[
            "at",
            "char_at",
            "char_code_at",
            "code_point_at",
            "concat",
            "defined_or",
            "each",
            "ends_with",
            "filled",
            "flat",
            "found",
            "includes",
            "index_of",
            "indexes",
            "is",
            "is_above",
            "is_array",
            "is_at_least",
            "is_at_most",
            "is_below",
            "is_nan",
            "is_null",
            "is_nullish",
            "is_number",
            "is_safe_integer",
            "is_truthy",
            "is_undefined",
            "is_whole",
            "join",
            "last_index_of",
            "length",
            "list",
            "locale_compare",
            "lower_case",
            "lower_case_in",
            "normalized",
            "numbered",
            "object",
            "or_null",
            "pad_end",
            "pad_start",
            "repeated",
            "replaced",
            "replaced_all",
            "replaced_with",
            "reversed",
            "slice",
            "sorted",
            "sorted_as_texts",
            "split",
            "starts_with",
            "string",
            "substring",
            "to_id",
            "to_json",
            "to_number",
            "to_object",
            "to_text",
            "trimmed",
            "trimmed_end",
            "trimmed_start",
            "truthy_and",
            "truthy_or",
            "type_of",
            "upper_case",
            "upper_case_in",
        ],
    ),
    ("Listed", &["listed"]),
    (
        "OperationParts",
        &[
            "arg",
            "data_mut",
            "data_ref",
            "id_ref",
            "set_arg",
            "set_arg_at",
            "with_arg",
            "with_data_of",
        ],
    ),
    ("Prop", &["has", "prop"]),
    ("Query", &["params", "query_param"]),
    (
        "ResultParts",
        &[
            "doc_mut",
            "doc_ref",
            "docs_mut",
            "docs_ref",
            "has_docs",
            "token_ref",
            "total_docs",
            "user_ref",
            "with_doc",
            "with_docs",
        ],
    ),
    (
        "Take",
        &[
            "add_item",
            "add_item_at",
            "clear_items",
            "clear_items_at",
            "delete_item",
            "delete_item_at",
            "place",
            "place_at",
            "rearrange",
            "rearrange_at",
            "splice",
            "splice_at",
            "take_first",
            "take_first_at",
            "take_last",
            "take_last_at",
        ],
    ),
    ("Answered", &["answered"]),
    ("Connected", &["connected"]),
    (
        "ErrorPart",
        &[
            "class_name",
            "error_cause",
            "error_json",
            "error_text",
            "error_value",
            "part",
            "rethrown",
        ],
    ),
    (
        "ScheduleParts",
        &["schedule_error", "schedule_job", "schedule_status"],
    ),
    ("WithParts", &["set_part", "with_parts"]),
    ("Connections", &["drizzle", "drizzle_session"]),
    ("NotPorted", &["not_ported"]),
    ("OrExit", &["or_exit"]),
    ("When", &["when", "when_some"]),
    ("WithHeader", &["with_header", "with_headers"]),
    (
        "ZodError",
        &[
            "flatten_error",
            "format_error",
            "issues",
            "prettify_error",
            "treeify_error",
        ],
    ),
];

const SHARED: &[&str] = &[
    "append_at",
    "assign",
    "assign_at",
    "rearrange_at",
    "splice_at",
    "take_first_at",
    "take_last_at",
];

fn calls_local_api(code: &str) -> bool {
    code.split("cms").skip(1).any(|rest| {
        rest.trim_start()
            .strip_prefix('.')
            .and_then(|rest| rest.trim_start().split_once('('))
            .is_some_and(|(method, _)| LOCAL_API.contains(&method))
    })
}

pub fn may_call_local_api(code: &str) -> bool {
    names(code).iter().any(|token| {
        token.before == Before::Dot && token.after == Some('(') && LOCAL_API.contains(&token.text)
    })
}

fn without_std(code: &str) -> String {
    code.replace(".concat()", "").replace(".with(|", "(|")
}

pub fn is_trait_used(name: &str, code: &str) -> Option<bool> {
    if name == "LocalApi" {
        return Some(calls_local_api(code));
    }
    let methods = match name {
        "AssignShared" => SHARED,
        name => TRAITS.iter().find(|(own, _)| *own == name)?.1,
    };
    let code = without_std(code);
    Some(names(&code).iter().any(|token| {
        token.before == Before::Dot && token.after == Some('(') && methods.contains(&token.text)
    }))
}

const PRELUDE: &[&str] = &[
    "Box", "Default", "Err", "Fn", "From", "Future", "Into", "None", "Ok", "Option", "Output",
    "Self", "Send", "Some", "String", "Sync", "Vec",
];

const TAKEN: &[&str] = &["cargohold", "core", "env", "http", "languages", "std"];

pub struct Definition {
    pub name: String,
    pub at: u32,
    pub notes: Vec<String>,
    pub original: Option<String>,
    pub signature: String,
    pub body: String,
    pub is_async: bool,
    pub is_public: bool,
}

pub struct Module {
    pub path: Vec<String>,
    pub definitions: Vec<Definition>,
    names: HashSet<String>,
}

impl Module {
    pub fn new(path: Vec<String>) -> Self {
        Self {
            path,
            definitions: Vec::new(),
            names: HashSet::new(),
        }
    }

    pub fn reserve(&mut self, name: &str) {
        self.names.insert(name.into());
    }

    pub fn name(&mut self, candidates: &[String]) -> String {
        let is_free = |name: &str| {
            !self.names.contains(name)
                && !BUILDERS.contains(&name)
                && !JS_FUNCTIONS.contains(&name)
                && !is_richtext(name)
                && !is_keyword(name)
        };
        let found = candidates.iter().find(|name| is_free(name)).cloned();
        let name = found.unwrap_or_else(|| {
            let base = candidates.last().map_or("item", String::as_str);
            (2..)
                .map(|number| format!("{base}_{number}"))
                .find(|name| is_free(name))
                .unwrap_or_default()
        });
        self.names.insert(name.clone());
        name
    }

    pub fn add(&mut self, definition: Definition) {
        self.definitions.push(definition);
    }

    pub fn render(&self, id: ModuleId, modules: &[Module], base: &str) -> String {
        let children: BTreeSet<&str> = modules
            .iter()
            .filter(|module| {
                module
                    .path
                    .split_last()
                    .is_some_and(|(_, up)| up == self.path)
            })
            .filter_map(|module| module.path.last())
            .map(String::as_str)
            .collect();
        let mut definitions: Vec<&Definition> = self.definitions.iter().collect();
        definitions.sort_by_key(|definition| definition.at);
        let mut aliases: BTreeMap<ModuleId, String> = BTreeMap::new();
        let mut uses = BTreeSet::new();
        for target in definitions
            .iter()
            .flat_map(|definition| references(&definition.body))
        {
            if target == id || aliases.contains_key(&target) {
                continue;
            }
            let path = &modules[target].path;
            let own = path.last().map(String::as_str).unwrap_or_default();
            if path.split_last().is_some_and(|(_, up)| up == self.path) {
                aliases.insert(target, own.into());
                continue;
            }
            let is_taken = |name: &str| {
                children.contains(name)
                    || TAKEN.contains(&name)
                    || aliases.values().any(|alias| alias == name)
            };
            let alias = (1..=path.len())
                .map(|length| path[path.len() - length..].join("_"))
                .chain([format!("app_{own}")])
                .find(|name| !is_taken(name))
                .unwrap_or_else(|| format!("module_{target}"));
            let full = format!("{base}::{}", path.join("::"));
            uses.insert(match alias == own {
                true => format!("use {full};\n"),
                false => format!("use {full} as {alias};\n"),
            });
            aliases.insert(target, alias);
        }
        let code: Vec<String> = definitions
            .iter()
            .map(|definition| definition.render(id, &aliases))
            .collect();
        let code = code.join("\n");
        let own: HashSet<&str> = definitions
            .iter()
            .map(|definition| definition.name.as_str())
            .collect();
        let mut text = String::new();
        for child in &children {
            text.push_str(&format!("pub mod {child};\n"));
        }
        text.push('\n');
        text.push_str(&imports(&code, &own));
        for line in uses {
            text.push_str(&line);
        }
        text.push('\n');
        text.push_str(&code);
        text
    }
}

pub fn imports(code: &str, own: &HashSet<&str>) -> String {
    let mut library = BTreeSet::new();
    let mut traits = BTreeSet::new();
    let mut http = BTreeSet::new();
    let mut richtext = BTreeSet::new();
    let mut mongodb = BTreeSet::new();
    let mut storage = BTreeSet::new();
    let mut plugins: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let mut uses_env = false;
    let mut uses_duration = false;
    let mut uses_lock = false;
    let mut uses_unaccent = false;
    let code = without_std(code);
    for token in names(&code) {
        let name = token.text;
        if token.before == Before::Dot
            && token.after == Some('(')
            && matches!(
                name,
                "before_export" | "before_import" | "disable_import_export"
            )
        {
            plugins
                .entry("cargohold::plugins::import_export".into())
                .or_default()
                .insert("ImportExportField");
            continue;
        }
        if token.before != Before::Other {
            let method = TRAITS
                .iter()
                .filter(|_| token.before == Before::Dot && token.after == Some('('))
                .find(|(_, methods)| methods.contains(&name));
            traits.extend(method.map(|(own, _)| *own));
            continue;
        }
        let plugin = PLUGIN_NAMES
            .iter()
            .find(|(_, names)| names.contains(&name) && !own.contains(name));
        if let Some((plugin, _)) = plugin {
            plugins
                .entry(format!("cargohold::plugins::{plugin}"))
                .or_default()
                .insert(name);
            continue;
        }
        match token.after {
            Some('!') if matches!(name, "json" | "document") => {
                library.insert(name);
            }
            Some('!') if name == "pattern" => {
                traits.insert(name);
            }
            Some('(') if FUNCTIONS.contains(&name) => {
                library.insert(name);
            }
            Some('(') if JS_FUNCTIONS.contains(&name) => {
                traits.insert(name);
            }
            Some(')')
                if JS_FUNCTIONS.contains(&name)
                    && (name.starts_with("get_") || GIVEN_FUNCTIONS.contains(&name)) =>
            {
                traits.insert(name);
            }
            Some(':') if name == "list_of" => {
                traits.insert(name);
            }
            Some('(') if BUILDERS.contains(&name) && !own.contains(name) => {
                library.insert(name);
            }
            Some('(') if is_richtext(name) => {
                richtext.insert(name);
            }
            Some('(') if matches!(name, "to_html" | "to_plaintext") => {
                richtext.insert(name);
            }
            _ if matches!(
                name,
                "DisableAutoLinks" | "HtmlOptions" | "Lexical" | "PlaintextConverters"
            ) =>
            {
                richtext.insert(name);
            }
            Some(':') if name == "env" => uses_env = true,
            Some(':') if name == "Duration" => uses_duration = true,
            _ if name == "LazyLock" => uses_lock = true,
            Some('(') if name == "postgres_unaccent" => uses_unaccent = true,
            Some(':') if matches!(name, "date_fns" | "fs" | "lodash" | "log" | "zod") => {
                traits.insert(name);
            }
            Some(':') if matches!(name, "images" | "languages") => {
                library.insert(name);
            }
            _ if matches!(
                name,
                "Aborter"
                    | "Answer"
                    | "Bytes"
                    | "Collator"
                    | "Common"
                    | "DateFormat"
                    | "Drizzle"
                    | "Fetch"
                    | "Fetched"
                    | "Hash"
                    | "Held"
                    | "Js"
                    | "KeptFormat"
                    | "Map"
                    | "NumberFormat"
                    | "SearchParams"
                    | "Set"
                    | "Parsed"
                    | "Refinement"
                    | "Schema"
                    | "Shared"
                    | "Sql"
                    | "Slug"
                    | "Url"
            ) =>
            {
                traits.insert(name);
            }
            Some(':') if matches!(name, "azure" | "gcs" | "s3") => {
                storage.insert(name);
            }
            _ if STORAGE.contains(&name) => {
                storage.insert(name);
            }
            Some(':') if name.starts_with("Collation") => {
                mongodb.insert(name);
            }
            _ if matches!(name, "HeaderMap" | "HeaderValue" | "StatusCode") => {
                http.insert(name);
            }
            _ if name.starts_with(|first: char| first.is_ascii_uppercase())
                && !PRELUDE.contains(&name)
                && !code.contains(&format!("static {name}: ")) =>
            {
                library.insert(name);
            }
            _ => {}
        }
    }
    if calls_local_api(&code) {
        library.insert("LocalApi");
    }
    let mut text = String::new();
    let std: Vec<&str> = [
        (uses_env, "env"),
        (uses_lock, "sync::LazyLock"),
        (uses_duration, "time::Duration"),
    ]
    .into_iter()
    .filter_map(|(is_used, name)| is_used.then_some(name))
    .collect();
    match std.as_slice() {
        [] => {}
        [name] => text.push_str(&format!("use std::{name};\n\n")),
        names => text.push_str(&format!("use std::{{{}}};\n\n", names.join(", "))),
    }
    let own = SHARED.iter().fold(code.clone(), |code, method| {
        code.replace(&format!(".context.{method}("), "(")
    });
    if own != code {
        traits.retain(|name| {
            !matches!(*name, "Append" | "Assign" | "Take")
                || is_trait_used(name, &own) == Some(true)
        });
        traits.insert("AssignShared");
    }
    let unaccent = uses_unaccent.then_some("postgres_unaccent");
    let packages = [
        ("cargohold::mongodb_options", mongodb),
        ("cargohold::richtext", richtext),
        ("cargohold::sql", unaccent.into_iter().collect()),
        ("cargohold::storage", storage),
        ("cargohold::http", http),
    ];
    let mut all = vec![("cargohold", library), ("cargohold::js", traits)];
    all.extend(
        plugins
            .iter()
            .map(|(package, names)| (&**package, names.clone())),
    );
    all.extend(packages);
    for (package, names) in all {
        let names: Vec<&str> = names.into_iter().collect();
        match names.as_slice() {
            [] => {}
            [name] => text.push_str(&format!("use {package}::{name};\n")),
            _ => text.push_str(&format!("use {package}::{{{}}};\n", names.join(", "))),
        }
    }
    text
}

pub fn references(text: &str) -> impl Iterator<Item = ModuleId> {
    text.split('\u{e000}')
        .skip(1)
        .filter_map(|part| part.split_once('\u{e001}')?.0.parse().ok())
}

pub fn publish(modules: &mut [Module]) {
    let mut used: HashSet<(ModuleId, String)> = HashSet::new();
    for (id, module) in modules.iter().enumerate() {
        for definition in &module.definitions {
            for part in definition.body.split('\u{e000}').skip(1) {
                let Some((target, rest)) = part.split_once('\u{e001}') else {
                    continue;
                };
                let end = rest
                    .find(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
                    .unwrap_or(rest.len());
                if let Ok(target) = target.parse::<ModuleId>()
                    && target != id
                {
                    used.insert((target, rest[..end].into()));
                }
            }
        }
    }
    for (id, module) in modules.iter_mut().enumerate() {
        for definition in &mut module.definitions {
            definition.is_public |= used.contains(&(id, definition.name.clone()));
        }
    }
}

impl Definition {
    fn render(&self, own: ModuleId, aliases: &BTreeMap<ModuleId, String>) -> String {
        let mut text = String::new();
        for note in &self.notes {
            text.push_str(&format!("// Not ported yet: {note}\n"));
        }
        if let Some(original) = &self.original {
            text.push_str("//\n");
            for line in dedent(original) {
                text.push_str(format!("// {line}").trim_end());
                text.push('\n');
            }
        }
        let body = resolve(&self.body, own, aliases);
        text.push_str(&format!(
            "{}{}fn {}{} {{\n{body}\n}}\n",
            if self.is_public { "pub " } else { "" },
            if self.is_async { "async " } else { "" },
            self.name,
            self.signature,
        ));
        text
    }
}

fn resolve(body: &str, own: ModuleId, aliases: &BTreeMap<ModuleId, String>) -> String {
    let mut parts = body.split('\u{e000}');
    let mut text = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (target, rest) = part.split_once('\u{e001}').unwrap_or(("", part));
        let target = target.parse().unwrap_or(own);
        if target != own
            && let Some(alias) = aliases.get(&target)
        {
            text.push_str(alias);
            text.push_str("::");
        }
        text.push_str(rest);
    }
    text
}

pub fn dedent(text: &str) -> Vec<String> {
    let indent = text
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    text.lines()
        .enumerate()
        .map(|(number, line)| match number {
            0 => line.to_string(),
            _ => line.get(indent..).unwrap_or_default().to_string(),
        })
        .collect()
}
