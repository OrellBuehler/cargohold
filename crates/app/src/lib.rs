mod base_fields;
mod data;
mod editors;
mod entity;
mod fields;
mod hierarchy;
mod hooks;
mod inflect;
mod input;
mod instructions;
mod joins;
mod labels;
mod merge;
mod orderable;
mod preferences;
mod presets;
mod settings;
mod system;
mod timezones;
mod types;
mod uploads;
mod widgets;

use std::{cell::RefCell, collections::HashSet, sync::Arc};

use cargohold_contracts::{
    Block, Collection, Config, Db, Drafts, Error, Field, FieldKind, Global, IdType, KvAdapter,
    Result, SanitizedConfig, Settings, Toggle, Widget,
};
use cargohold_files::{init_transformers, transform_schema};
use cargohold_services::database_kv;

use crate::{
    editors::{Editors, has_rich_text},
    entity::{sanitize_collection, sanitize_global},
    fields::{FieldSanitizer, Place, Shared},
};

pub use cargohold_fields::{created_by, slugify, updated_by};

pub use crate::{
    base_fields::object_id,
    data::{DataCall, check_args, only_writable, validation_errors},
    hierarchy::{folder_field, tag_field},
    inflect::{is_plural, plural, singular},
    input::{check_input, input_schema},
    labels::{format_labels, to_words},
    timezones::default_timezones,
    types::{config_schema, entity_schema, generate_rust_types, generate_types},
};

pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::configuration("InvalidConfiguration", message)
}

pub(crate) fn position_of(fields: &[Field], name: &str) -> Option<usize> {
    fields
        .iter()
        .position(|field| field.affects_data() && field.name() == Some(name))
}

fn login_collections(collections: &[Collection]) -> Vec<String> {
    collections
        .iter()
        .filter(|collection| collection.auth.is_enabled())
        .map(|collection| collection.slug.clone())
        .collect()
}

pub async fn sanitize(mut config: Config) -> Result<(SanitizedConfig, Db)> {
    let mut plugins = config.plugins.clone();
    plugins.sort_by_key(|plugin| plugin.order);
    for plugin in plugins {
        config = plugin.apply.call(config).await?;
    }
    config = init_transformers(config).await?;
    for storage in config.settings.storage.clone() {
        config = storage.init(config)?;
    }
    let Config {
        mut settings,
        db,
        mut collections,
        mut globals,
        mut blocks,
        ..
    } = config;

    collections.extend(match &settings.kv {
        Some(kv) => kv.collection(),
        None => database_kv().collection(),
    });
    settings::check(&settings)?;
    settings::add_defaults(&mut settings, &mut collections)?;
    let shared = shared(&settings, &collections);

    sanitize_widgets(&mut settings.admin.dashboard.widgets, &shared)?;
    let sanitizer = FieldSanitizer {
        shared: &shared,
        reserved: &[],
    };
    for block in &mut blocks {
        sanitizer.block(block, &Place::default())?;
    }

    let scheduled: Vec<String> = collections
        .iter()
        .filter(|one| is_scheduled(one.versions.get().map(|versions| &versions.drafts)))
        .map(|one| one.slug.clone())
        .collect();
    let scheduled_globals: Vec<String> = globals
        .iter()
        .filter(|one| is_scheduled(one.versions.get().map(|versions| &versions.drafts)))
        .map(|one| one.slug.clone())
        .collect();
    let mut slugs = HashSet::new();
    for collection in &mut collections {
        if !slugs.insert(collection.slug.clone()) {
            return Err(Error::configuration(
                "DuplicateCollection",
                format!("Collection slug already in use: \"{}\"", collection.slug),
            ));
        }
        sanitize_collection(collection, &shared)?;
    }
    for global in &mut globals {
        sanitize_global(global, &shared)?;
    }
    hierarchy::resolve(&mut settings, &mut collections);
    settings::check_sidebar_tabs(&settings)?;
    let orderable = joins::resolve(&mut collections)?;
    orderable::add(&mut settings, &mut collections, orderable, &shared)?;
    joins::resolve_virtual(&mut collections)?;

    if !scheduled.is_empty() || !scheduled_globals.is_empty() {
        settings.jobs.tasks.push(system::schedule_publish(
            &shared.users,
            scheduled,
            scheduled_globals,
        ));
    }
    add_system_entities(&settings, &shared, &mut collections, &mut globals)?;

    let mut widgets = widgets::default_widgets(&collections);
    sanitize_widgets(&mut widgets, &shared)?;
    settings.admin.dashboard.widgets.extend(widgets);
    settings
        .admin
        .dashboard
        .default_layout
        .get_or_insert_with(widgets::default_layout);
    settings::finish(&mut settings, &collections);
    if let Some(mut own) = instructions::add(&settings, &mut collections, &mut globals) {
        sanitize_collection(&mut own, &shared)?;
        collections.push(own);
    }

    let fields = (blocks.iter().map(|one| &one.fields))
        .chain(collections.iter().map(|one| &one.fields))
        .chain(globals.iter().map(|one| &one.fields));
    if settings.editor.is_some() || fields.into_iter().any(|fields| has_rich_text(fields)) {
        let mut draft = finish(&settings, &blocks, &collections, &globals)?;
        let translations = RefCell::default();
        if let Some(editor) = &settings.editor {
            let editors = Editors {
                config: &draft,
                default: None,
                shared: &shared,
                translations: &translations,
            };
            settings.editor = Some(editors.prepare(editor, true, false)?);
        }
        draft.settings.editor = settings.editor.clone();
        let editors = Editors {
            config: &draft,
            default: settings.editor.as_ref(),
            shared: &shared,
            translations: &translations,
        };
        editors.finish(&mut blocks, &mut collections, &mut globals)?;
        settings::add_translations(&mut settings, &translations.take());
    }
    let config = finish(&settings, &blocks, &collections, &globals)?;
    Ok((config, db))
}
fn shared(settings: &Settings, collections: &[Collection]) -> Shared {
    let mut relationships: HashSet<String> = collections
        .iter()
        .map(|collection| collection.slug.clone())
        .collect();
    let built_in = [system::JOBS, system::LOCKED_DOCUMENTS, system::PREFERENCES];
    relationships.extend(built_in.map(String::from));
    if collections.iter().any(|one| one.enable_query_presets) {
        relationships.insert(system::QUERY_PRESETS.into());
    }
    Shared {
        default_timezone: settings.admin.timezones.default_timezone.clone(),
        is_localized: settings.localization.is_some(),
        relationships,
        timezones: settings.admin.timezones.supported_timezones.clone(),
        upload_transforms: transform_schema(&settings.upload.transformers),
        users: login_collections(collections),
    }
}

fn sanitize_widgets(widgets: &mut [Widget], shared: &Shared) -> Result<()> {
    let sanitizer = FieldSanitizer {
        shared,
        reserved: &[],
    };
    for widget in widgets {
        sanitizer.all(&mut widget.fields, &Place::default())?;
    }
    Ok(())
}

fn is_scheduled(drafts: Option<&Toggle<Drafts>>) -> bool {
    drafts
        .and_then(Toggle::get)
        .is_some_and(|drafts| drafts.schedule_publish.is_enabled())
}

fn add_system_entities(
    settings: &Settings,
    shared: &Shared,
    collections: &mut Vec<Collection>,
    globals: &mut Vec<Global>,
) -> Result<()> {
    let add = |collections: &mut Vec<Collection>, mut collection: Collection| {
        sanitize_collection(&mut collection, shared)?;
        collections.push(collection);
        Ok::<_, Error>(())
    };
    let jobs = &settings.jobs;
    if !jobs.tasks.is_empty() || !jobs.workflows.is_empty() {
        let mut stats = system::job_stats();
        sanitize_global(&mut stats, shared)?;
        globals.push(stats);
        let own = system::jobs(jobs)?;
        let own = match &jobs.jobs_collection_overrides {
            Some(change) => change.call(own),
            None => own,
        };
        add(collections, own)?;
    }
    if let Some(locks) = system::locked_documents(&shared.users, collections, globals) {
        add(collections, locks)?;
    }
    if add_transfer_options(settings, collections) {
        add(collections, system::upload_sessions())?;
    }
    add(collections, system::preferences(&shared.users))?;
    add(collections, system::migrations())?;
    if collections.iter().any(|one| one.enable_query_presets) {
        let presets = presets::collection(settings, collections);
        add(collections, presets)?;
    }
    Ok(())
}

fn add_transfer_options(settings: &Settings, collections: &mut [Collection]) -> bool {
    let mut has_segments = false;
    for collection in collections {
        let Toggle::Enabled(upload) = &mut collection.upload else {
            continue;
        };
        let instructions = upload.upload_instructions.as_ref();
        if instructions.is_none_or(|instructions| instructions.segments.is_none()) {
            continue;
        }
        for (name, value) in &settings.upload.transfer {
            let own = upload.transfer.entry(name.clone());
            own.or_insert_with(|| value.clone());
        }
        has_segments = true;
    }
    has_segments
}

fn finish(
    settings: &Settings,
    blocks: &[Block],
    collections: &[Collection],
    globals: &[Global],
) -> Result<SanitizedConfig> {
    let collections = joins::finish(collections.to_vec())?;
    Ok(SanitizedConfig {
        settings: settings.clone(),
        collections: collections
            .into_iter()
            .map(|mut collection| {
                collection.custom_id_type = collection
                    .flattened_fields
                    .iter()
                    .find(|field| field.name() == Some("id"))
                    .map(|field| match field.kind {
                        FieldKind::Number(_) => IdType::Number,
                        _ => IdType::Text,
                    });
                Arc::new(collection)
            })
            .collect(),
        globals: globals
            .iter()
            .map(|global| Arc::new(global.clone().into()))
            .collect(),
        blocks: blocks
            .iter()
            .map(|block| Arc::new(block.clone().into()))
            .collect(),
    })
}
