use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, BeforeOperationArgs, BeforeValidateArgs, Collection, CollectionAdmin,
    Component, Context, Create, Document, Entity, Error, Field, FieldAccessArgs, FieldAdmin,
    FieldError, FieldHookArgs, FieldHookOutput, Find, FindById, Function, Global, Hidden, Hook,
    HookOperation, IntoFunction, Label, Labels, Operation, OperationArgs, Req, Result, Select,
    SelectArgs, Settings, Toggle, Value, Where, document, execute_access, field, rich_text, select,
    tabs, text, textarea, ui, unnamed_tab,
};

use crate::{
    base_fields::translated,
    system::{INSTRUCTIONS, deny},
};

const MENU_ITEM: &str = "@payloadcms/ui#LLMInstructionsMenuItem";

#[derive(Clone)]
struct Target {
    is_collection: bool,
    instructions: Option<String>,
    label: Label,
    slug: String,
}

impl Target {
    fn id(&self) -> String {
        format!("{}-{}", self.kind(), self.slug)
    }

    fn kind(&self) -> &'static str {
        if self.is_collection {
            "collection"
        } else {
            "global"
        }
    }
}

fn is_hidden(hidden: Option<&Hidden>) -> bool {
    matches!(hidden, Some(Hidden::Always(true)))
}

fn add_menu_item(components: &mut Document, name: &str) {
    let items = components
        .entry(name)
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(items) = items {
        items.retain(|item| item.as_str() != Some(MENU_ITEM));
        items.push(MENU_ITEM.into());
    }
}

pub(crate) fn add(
    settings: &Settings,
    collections: &mut [Collection],
    globals: &mut [Global],
) -> Option<Collection> {
    let options = match &settings.llm_instructions {
        Toggle::Disabled => return None,
        Toggle::Unset => None,
        Toggle::Enabled(options) => Some(options),
    };
    let mut targets = Vec::new();
    for collection in collections {
        if is_hidden(collection.admin.hidden.as_ref()) || collection.slug == INSTRUCTIONS {
            continue;
        }
        add_menu_item(&mut collection.admin.components, "listMenuItems");
        targets.push(Target {
            is_collection: true,
            instructions: collection.llm_instructions.clone(),
            label: collection
                .labels
                .as_ref()
                .map(|labels| labels.plural.clone())
                .unwrap_or_default(),
            slug: collection.slug.clone(),
        });
    }
    for global in globals {
        if is_hidden(global.admin.hidden.as_ref()) {
            continue;
        }
        let edit = global
            .admin
            .components
            .entry("edit")
            .or_insert_with(|| Document::new().into());
        if let Value::Object(edit) = edit {
            add_menu_item(edit, "editMenuItems");
        }
        targets.push(Target {
            is_collection: false,
            instructions: global.llm_instructions.clone(),
            label: global.label.clone().unwrap_or_default(),
            slug: global.slug.clone(),
        });
    }
    let targets: Arc<[Target]> = targets.into();
    let editor = options
        .and_then(|options| options.editor.clone())
        .or_else(|| settings.editor.as_ref()?.llm_instructions());
    let body = |name: &str| -> Field {
        match &editor {
            Some(editor) => rich_text(name).editor(editor.clone()).into(),
            None => textarea(name).into(),
        }
    };
    let never = || Some((|_: FieldAccessArgs| async { false }).into_function());
    let hidden = || FieldAdmin::new().hidden(true);

    let mut additional = body("additionalInstructions");
    additional.label = Some(translated("llmInstructions:additionalInstructions"));
    additional.admin.class_name = Some("llm-instructions__editor".into());
    additional.admin.components.cell = Some("@payloadcms/ui/rsc#LLMInstructionsCell".into());

    let mut system = body("systemInstructions");
    system.label = Some(translated("llmInstructions:systemInstructions"));
    system.access.create = never();
    system.access.update = never();
    system.admin.class_name =
        Some("llm-instructions__editor llm-instructions__editor--system".into());
    system.admin.read_only = Some(true);
    system.virtual_field = Some(cargohold_contracts::Virtual::Unstored(true));
    let own_targets = targets.clone();
    system.hooks.after_read = vec![Function::new(move |args: FieldHookArgs| {
        let target = find(&own_targets, args.data.as_deref());
        let markdown = target.and_then(|target| target.instructions.clone());
        let value = match (&editor, markdown) {
            (Some(editor), Some(markdown)) => editor.read_markdown(&markdown)?,
            (_, markdown) => markdown.map_or(Value::Null, Value::from),
        };
        Ok::<_, Error>(FieldHookOutput::value(value))
    })];

    let own_targets = targets.clone();
    Some(
        Collection::new(INSTRUCTIONS)
            .admin(
                CollectionAdmin::new()
                    .default_columns(["title", "updatedAt", "entityType", "additionalInstructions"])
                    .enable_rich_text_link(false)
                    .enable_rich_text_relationship(false)
                    .group(Label::Hidden)
                    .list_searchable_fields(["entitySlug"])
                    .use_as_title("entitySlug"),
            )
            .create_access(|args: AccessArgs| is_sync(&args.req))
            .delete_access(deny())
            .read_access(read_access(targets.clone()))
            .update_access(update_access(
                targets.clone(),
                options.and_then(|options| options.access.clone()),
            ))
            .disable_bulk_edit(true)
            .disable_duplicate(true)
            .field(text("id").admin(hidden()))
            .field(text("entitySlug").admin(hidden()).index().required())
            .field(
                text("title")
                    .admin(hidden())
                    .label(translated("llmInstructions:title"))
                    .virtual_field()
                    .after_read(move |args: FieldHookArgs| {
                        let target = find(&own_targets, args.data.as_deref());
                        let title = target.map(|target| {
                            let label = target.label.resolve(&args.req.i18n);
                            label.unwrap_or_else(|| target.slug.clone())
                        });
                        FieldHookOutput::value(title.unwrap_or_default())
                    }),
            )
            .field(
                select(
                    "entityType",
                    [
                        ("collection", translated("general:collection")),
                        ("global", translated("llmInstructions:global")),
                    ],
                )
                .admin(hidden())
                .label(translated("version:type"))
                .required(),
            )
            .field(
                tabs()
                    .admin(FieldAdmin::new().class_name("llm-instructions"))
                    .tab(
                        unnamed_tab(translated("llmInstructions:additionalInstructions"))
                            .field(description("additionalInstructionsDescription", false))
                            .field(additional),
                    )
                    .tab(
                        unnamed_tab(translated("llmInstructions:systemInstructions"))
                            .field(description("systemInstructionsDescription", true))
                            .field(system),
                    ),
            )
            .labels(Labels::new(
                translated("llmInstructions:instructions"),
                translated("llmInstructions:instructions"),
            ))
            .lock_documents(false)
            .select(|args: SelectArgs| {
                args.select.map(|mut select| {
                    let is_exclusion = select
                        .0
                        .values()
                        .any(|value| value.as_bool() == Some(false));
                    for name in ["entitySlug", "entityType"] {
                        if is_exclusion {
                            select.0.shift_remove(name);
                        } else {
                            select.0.insert(name.into(), true.into());
                        }
                    }
                    select
                })
            })
            .versions(false)
            .before_operation(add_missing(targets.clone()))
            .before_validate(check_target(targets)),
    )
}

const SYNC: &str = "syncLLMInstructions";

fn is_sync(req: &Req) -> bool {
    req.context.get(SYNC) == Some(true.into())
}

async fn allowed_targets(req: &Req, targets: &[Target], is_update: bool) -> Result<Access> {
    if req.user.is_none() {
        return Ok(Access::Deny);
    }
    let config = &req.cms.config;
    let mut allowed = Vec::new();
    for target in targets {
        let slug = target.slug.as_str();
        let rules = if target.is_collection {
            let collection = config.collections.iter().find(|one| one.slug == slug);
            collection.map(|one| (one.access.read.as_ref(), one.access.update.as_ref()))
        } else {
            let global = config.globals.iter().find(|one| one.slug == slug);
            global.map(|one| (one.access.read.as_ref(), one.access.update.as_ref()))
        };
        let Some((read, update)) = rules else {
            continue;
        };
        let args = AccessArgs::new(req, slug);
        if execute_access(read, args.clone(), true).await?.is_denied()
            || (is_update && execute_access(update, args, true).await?.is_denied())
        {
            continue;
        }
        let Where(mut target_is) = field("entitySlug").equals(slug);
        target_is.extend(field("entityType").equals(target.kind()).0);
        allowed.push(Where(target_is));
    }
    Ok(if allowed.is_empty() {
        Access::Deny
    } else {
        Where::any_of(allowed).into()
    })
}

fn read_access(targets: Arc<[Target]>) -> Function<AccessArgs, Access> {
    Function::new(move |args: AccessArgs| {
        let targets = targets.clone();
        async move {
            if is_sync(&args.req) {
                return Ok(Access::Allow);
            }
            allowed_targets(&args.req, &targets, false).await
        }
    })
}

fn update_access(
    targets: Arc<[Target]>,
    own: Option<Function<AccessArgs, Access>>,
) -> Function<AccessArgs, Access> {
    Function::new(move |args: AccessArgs| {
        let targets = targets.clone();
        let own = own.clone();
        async move {
            let req = args.req.clone();
            let manages = match own {
                Some(own) => own.call(args).await?,
                None => {
                    let admin = req.cms.config.admin.user.as_deref();
                    let user = req.user.as_ref();
                    user.is_some_and(|user| Some(user.collection()) == admin)
                        .into()
                }
            };
            if manages.is_denied() {
                return Ok::<_, Error>(Access::Deny);
            }
            let targets = allowed_targets(&req, &targets, true).await?;
            Ok(match (manages, targets) {
                (Access::Where(own), Access::Where(targets)) => own.and(targets).into(),
                (_, targets) => targets,
            })
        }
    })
}

fn add_missing(targets: Arc<[Target]>) -> Hook<BeforeOperationArgs, Option<OperationArgs>> {
    Function::new(move |args: BeforeOperationArgs| {
        let targets = targets.clone();
        async move {
            let req = args.req;
            if args.operation != HookOperation::Read || is_sync(&req) || req.user.is_none() {
                return Ok(None::<OperationArgs>);
            }
            let req = req.with(|parts| {
                parts.context = Context::default();
                parts.context.extend(req.context.to_document());
                parts.context.set(SYNC, true);
                parts.data_loader = (parts.cms.operations.data_loader)();
                parts.transaction = None;
            });
            let operations = &req.cms.operations;
            let find = Find::new(INSTRUCTIONS)
                .depth(0)
                .limit(0)
                .pagination(false)
                .select(Select::include(["id"]));
            let existing = operations.read.find(req.clone(), find).await?;
            for target in &*targets {
                let id = target.id();
                let has_id = |doc: &Document| doc.get("id") == Some(&id.as_str().into());
                if existing.docs.iter().any(has_id) {
                    continue;
                }
                let data = document! {
                    "id": id.as_str(),
                    "entitySlug": target.slug.as_str(),
                    "entityType": target.kind(),
                };
                let create = Create::new(INSTRUCTIONS, data).disable_transaction(true);
                let Err(error) = operations.write.create(req.clone(), create).await else {
                    continue;
                };
                let find = FindById::new(INSTRUCTIONS, id.as_str())
                    .depth(0)
                    .disable_errors(true);
                if operations
                    .read
                    .find_by_id(req.clone(), find)
                    .await?
                    .is_none()
                {
                    return Err(error);
                }
            }
            Ok(None)
        }
    })
}

fn check_target(targets: Arc<[Target]>) -> Hook<BeforeValidateArgs> {
    Function::new(move |args: BeforeValidateArgs| {
        let mut data = args.data;
        let original = args.original_doc.as_deref();
        let read = |name: &str| {
            let value = data.get(name).or_else(|| original?.get(name));
            value.and_then(Value::as_str).unwrap_or_default().to_owned()
        };
        let (slug, kind) = (read("entitySlug"), read("entityType"));
        if slug.is_empty() || kind.is_empty() {
            return Ok(data);
        }
        let refuse = |message: &str, path: &str| {
            let error = FieldError {
                label: None,
                locale: None,
                message: args.req.t(message),
                path: path.into(),
                table_name: None,
            };
            let entity = Some(Entity::Collection(INSTRUCTIONS));
            Err(Error::validation(&args.req.i18n, entity, None, vec![error]))
        };
        let target = targets
            .iter()
            .find(|target| target.slug == slug && target.kind() == kind);
        let Some(target) = target else {
            let is_known_kind = ["collection", "global"].contains(&kind.as_str());
            let path = if is_known_kind {
                "entitySlug"
            } else {
                "entityType"
            };
            return refuse("validation:invalidInput", path);
        };
        let id = Value::from(target.id());
        let stored = |name: &str| original.and_then(|doc| doc.get(name));
        if args.operation == Operation::Update && stored("id") != Some(&id) {
            let is_same_kind = stored("entityType") == Some(&kind.into());
            let path = if is_same_kind {
                "entitySlug"
            } else {
                "entityType"
            };
            return refuse("llmInstructions:targetCannotBeChanged", path);
        }
        data.insert("id".into(), id);
        Ok(data)
    })
}

fn find<'a>(targets: &'a [Target], data: Option<&Document>) -> Option<&'a Target> {
    let slug = data?.get("entitySlug")?.as_str()?;
    let is_collection = data?.get("entityType")?.as_str()? == "collection";
    targets
        .iter()
        .find(|target| target.slug == slug && target.is_collection == is_collection)
}

fn description(name: &str, is_system: bool) -> Field {
    const PATH: &str = "@payloadcms/ui#LLMInstructionsDescription";
    let mut field: Field = ui(name).into();
    field.admin.components.field = Some(if is_system {
        Component::with_props(PATH, document! { "isSystem": true })
    } else {
        PATH.into()
    });
    field
}
