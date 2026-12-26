mod access;
mod fields;
mod filters;
mod hooks;
mod panel;
mod tenants;

use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, Collection, Component, ComponentConfig, Config, DisabledIn, Document,
    Endpoint, Error, FieldAccess, FieldAccessArgs, FieldAdmin, FieldComponents, Function, Label,
    Plugin, Req, Result, SyncFunction, User, ui,
};
use indexmap::IndexMap;

pub use fields::{
    TenantFieldBuilder, TenantFieldOptions, TenantsArrayFieldOptions, tenant_field,
    tenants_array_field,
};
pub use filters::get_tenant_list_filter;
pub use panel::{GlobalViewRedirect, get_global_view_redirect};
pub use tenants::{Tenancy, get_tenant_access, get_tenant_from_cookie, get_user_tenant_ids};

use crate::{options::options, translations::read_translations};

options! {
    pub struct MultiTenantOptions {
        cleanup_after_tenant_delete: Option<bool>,
        collections: IndexMap<String, TenantCollection>,
        debug: bool,
        enabled: Option<bool>,
        tenant_field: fn(TenantFieldBuilder) -> TenantFieldBuilder,
        tenant_selector_label: Option<Label>,
        tenants_array_field: TenantsArrayFieldOptions,
        tenants_slug: Option<String>,
        translations: IndexMap<String, Document>,
        use_tenants_collection_access: Option<bool>,
        use_tenants_list_filter: Option<bool>,
        use_users_tenant_filter: Option<bool>,
        user_has_access_to_all_tenants: fn(User) -> bool,
        users_access_result_override: async fn(AccessResultArgs) -> Access,
    }
}

impl MultiTenantOptions {
    pub fn collection(mut self, slug: impl Into<String>, options: TenantCollection) -> Self {
        self.collections.insert(slug.into(), options);
        self
    }

    pub fn translation(mut self, language: impl Into<String>, texts: Document) -> Self {
        self.translations.insert(language.into(), texts);
        self
    }
}

options! {
    pub struct TenantCollection {
        access_result_override: async fn(AccessResultArgs) -> Access,
        custom_tenant_field: bool,
        is_global: bool,
        tenant_field_overrides: fn(TenantFieldBuilder) -> TenantFieldBuilder,
        use_base_filter: Option<bool>,
        use_base_list_filter: Option<bool>,
        use_tenant_access: Option<bool>,
    }
}

#[derive(Clone, Debug)]
pub struct AccessResultArgs {
    pub access_key: &'static str,
    pub access_result: Access,
    pub args: AccessArgs,
}

#[derive(Debug)]
struct Setup {
    options: MultiTenantOptions,
    tenancy: Tenancy,
    tenant_field: String,
    users: String,
    collections: Vec<String>,
    globals: Vec<String>,
    use_as_title: String,
}

pub fn multi_tenant_plugin(options: MultiTenantOptions) -> Plugin {
    Plugin::new(move |config: Config| {
        if options.enabled == Some(false) {
            return Ok(config);
        }
        extend(config, options.clone())
    })
    .slug("@payloadcms/plugin-multi-tenant")
}

fn setup(config: &Config, options: MultiTenantOptions) -> Result<Setup> {
    let problem = |message: String| Error::configuration("Error", message);
    let array = &options.tenants_array_field;
    let mut tenancy = Tenancy::new().user_has_access_to_all_tenants_with(
        options
            .user_has_access_to_all_tenants
            .clone()
            .unwrap_or_else(|| SyncFunction::new(|_| false)),
    );
    if let Some(slug) = &options.tenants_slug {
        tenancy = tenancy.tenants_collection_slug(slug.as_str());
    }
    if let Some(name) = &array.array_field_name {
        tenancy = tenancy.tenants_array_field_name(name.as_str());
    }
    if let Some(name) = &array.array_tenant_field_name {
        tenancy = tenancy.tenants_array_tenant_field_name(name.as_str());
    }
    let own_field = TenantFieldOptions {
        overrides: options.tenant_field.clone(),
        ..TenantFieldOptions::default()
    };
    let tenant_field = tenant_field(own_field).base.name.unwrap_or_default();

    let user = config.settings.admin.user.as_ref();
    let users = config.collections.iter().find(|collection| match user {
        Some(user) => collection.slug == *user,
        None => collection.auth.is_enabled(),
    });
    let users = users.ok_or_else(|| problem("An auth enabled collection was not found".into()))?;
    let users = users.slug.clone();
    let mut slugs = config.collections.iter();
    let tenants = slugs.find(|one| one.slug == tenancy.tenants_collection_slug);
    let tenants = tenants.ok_or_else(|| {
        let slug = &tenancy.tenants_collection_slug;
        problem(format!("Tenants collection not found with slug: {slug}"))
    })?;
    let use_as_title = tenants.admin.use_as_title.clone();
    let enabled = options
        .collections
        .iter()
        .filter(|(slug, _)| **slug != users);
    let (globals, collections): (Vec<_>, Vec<_>) = enabled.partition(|(_, own)| own.is_global);
    let slugs = |list: Vec<(&String, _)>| list.into_iter().map(|(slug, _)| slug.clone()).collect();
    Ok(Setup {
        collections: slugs(collections),
        globals: slugs(globals),
        tenancy,
        tenant_field,
        use_as_title: use_as_title.unwrap_or_else(|| "id".into()),
        users,
        options,
    })
}

fn extend(mut config: Config, options: MultiTenantOptions) -> Result<Config> {
    let setup = Arc::new(setup(&config, options)?);
    let options = &setup.options;
    let mut block_references = Vec::new();
    let mut found = Vec::new();
    for collection in &mut config.collections {
        if collection.slug == setup.users {
            extend_users(collection, &setup);
            if options.collections.contains_key(&collection.slug) {
                tracing::warn!(
                    "[plugin-multi-tenant] The admin users collection \"{}\" should not be listed in the collections of the plugin. It is already handled by the plugin.",
                    collection.slug
                );
            }
        }
        if collection.slug == setup.tenancy.tenants_collection_slug {
            extend_tenants(collection, &setup);
        } else if let Some(own) = options.collections.get(&collection.slug)
            && collection.slug != setup.users
        {
            found.push(collection.slug.clone());
            extend_collection(collection, own, &setup, &mut block_references)?;
        }
    }

    let mut index = 0;
    while let Some(slug) = block_references.get(index).cloned() {
        let mut blocks = config.blocks.iter_mut();
        if let Some(block) = blocks.find(|block| block.slug == slug) {
            filters::filter_relationships(&mut block.fields, &setup, &mut block_references)?;
        }
        index += 1;
    }

    let listed = setup.collections.iter().chain(&setup.globals);
    let missing: Vec<_> = listed.filter(|slug| !found.contains(slug)).collect();
    if !missing.is_empty() {
        tracing::error!(
            "WARNING (plugin-multi-tenant) missing collections {missing:?} try placing the multi-tenant plugin after other plugins."
        );
    }

    access::add(&mut config, &setup);
    add_texts(&mut config, &options.translations);
    panel::add_components(&mut config, &setup);
    Ok(config)
}

fn extend_users(users: &mut Collection, setup: &Arc<Setup>) {
    let array = &setup.options.tenants_array_field;
    if array.include_default_field != Some(false) {
        let sees_all = || {
            let tenancy = setup.tenancy.clone();
            Some(Function::new(move |args: FieldAccessArgs| {
                tenancy.has_access_to_all(args.req.user.as_ref())
            }))
        };
        let own = array.array_field_access.clone();
        let access = FieldAccess {
            create: own.create.or_else(sees_all),
            update: own.update.or_else(sees_all),
            ..own
        };
        let field = tenants_array_field(TenantsArrayFieldOptions {
            array_field_access: access,
            tenants_slug: Some(setup.tenancy.tenants_collection_slug.clone()),
            ..array.clone()
        });
        users.fields.push(field.into());
    }
    if setup.options.use_users_tenant_filter != Some(false) {
        filters::add_base_filter(users, setup, setup.users_field());
    }
}

fn extend_tenants(tenants: &mut Collection, setup: &Arc<Setup>) {
    let options = &setup.options;
    if options.use_tenants_list_filter != Some(false) {
        filters::add_base_filter(tenants, setup, "id".into());
    }
    if options.cleanup_after_tenant_delete != Some(false) {
        let own = setup.clone();
        let cleanup = Function::new(move |args| {
            let setup = own.clone();
            async move { hooks::clean_up(&setup, args).await }
        });
        tenants.hooks.after_delete.push(cleanup);
    }
    let own = setup.clone();
    let options = Endpoint::get("/populate-tenant-options", move |req: Req| {
        let setup = own.clone();
        async move { panel::tenant_options(&setup, req).await }
    });
    match tenants.endpoints.get_mut() {
        Some(endpoints) => endpoints.push(options),
        None => tenants.endpoints = vec![options].into(),
    }
    let watch = ui("_watchTenant").admin(
        FieldAdmin::new()
            .components(FieldComponents {
                field: Some(component("client#WatchTenantCollection")),
                ..FieldComponents::default()
            })
            .disabled(DisabledIn {
                bulk_edit: Some(true),
                column: Some(true),
                ..DisabledIn::default()
            }),
    );
    tenants.fields.push(watch.into());
}

fn extend_collection(
    collection: &mut Collection,
    own: &TenantCollection,
    setup: &Arc<Setup>,
    block_references: &mut Vec<String>,
) -> Result<()> {
    let options = &setup.options;
    if own.is_global {
        collection.disable_duplicate = Some(true);
    } else if !options.debug {
        let admin = std::mem::take(&mut collection.admin);
        collection.admin = admin.add_component(
            "edit.editMenuItems",
            component("client#AssignTenantFieldTrigger"),
        );
    }
    filters::filter_relationships(&mut collection.fields, setup, block_references)?;
    if !own.custom_tenant_field {
        let versions = collection.versions.get();
        let drafts = versions.and_then(|versions| versions.drafts.get());
        let mut field = tenant_field(TenantFieldOptions {
            admin_users_slug: Some(setup.users.clone()),
            debug: options.debug,
            is_autosave_enabled: drafts.is_some_and(|drafts| drafts.autosave.is_enabled()),
            overrides: own
                .tenant_field_overrides
                .clone()
                .or(options.tenant_field.clone()),
            tenancy: setup.tenancy.clone(),
            unique: own.is_global,
        });
        field.base.name = Some(setup.tenant_field.clone());
        collection.fields.insert(0, field.into());
    }
    collection
        .hooks
        .before_validate
        .push(hooks::enforce_membership(setup));
    if own
        .use_base_filter
        .or(own.use_base_list_filter)
        .unwrap_or(true)
    {
        filters::add_base_filter(collection, setup, setup.tenant_field.clone());
    }
    Ok(())
}

impl Setup {
    fn users_field(&self) -> String {
        let Tenancy {
            tenants_array_field_name,
            tenants_array_tenant_field_name,
            ..
        } = &self.tenancy;
        format!("{tenants_array_field_name}.{tenants_array_tenant_field_name}")
    }
}

fn component(name: &str) -> Component {
    ComponentConfig {
        path: format!("@payloadcms/plugin-multi-tenant/{name}"),
        ..ComponentConfig::default()
    }
    .into()
}

fn add_texts(config: &mut Config, own: &IndexMap<String, Document>) {
    const NAMESPACE: &str = "plugin-multi-tenant";
    let texts = read_translations(include_str!("../../translations/multi-tenant.json"));
    for (language, mut texts) in texts {
        let mut texts = texts.shift_remove(NAMESPACE).unwrap_or_default();
        if let (Some(texts), Some(own)) = (texts.as_object_mut(), own.get(&language)) {
            texts.extend(own.clone());
        }
        let translations = &mut config.settings.i18n.translations;
        translations
            .entry(language)
            .or_default()
            .insert(NAMESPACE.into(), texts);
    }
}
