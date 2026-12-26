use std::sync::Arc;

use cargohold_contracts::{
    Component, ComponentConfig, ComponentData, ComponentDataArgs, Config, Create, Document,
    DocumentExt, Error, Find, Id, Req, Response, Result, Select, Value, document, field, json,
};
use cargohold_js::{Header, Js, text_response};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{
    Setup, component,
    tenants::{Tenancy, Tenant, tenants_of},
};

const REDIRECT: &str = "@payloadcms/plugin-multi-tenant/rsc#GlobalViewRedirect";
const PROVIDER: &str = "@payloadcms/plugin-multi-tenant/rsc#TenantSelectionProvider";

fn options(tenants: &[Tenant]) -> Value {
    let options = tenants.iter();
    options
        .map(|tenant| json!({ "label": tenant.label, "value": tenant.id }))
        .collect()
}

pub(super) async fn tenant_options(setup: &Setup, req: Req) -> Result<Response> {
    if req.user.is_none() {
        return Err(Error::api("Unauthorized", StatusCode::UNAUTHORIZED));
    }
    let tenancy = &setup.tenancy;
    let tenants = tenants_of(&req, tenancy, &setup.use_as_title).await?;
    let answer = json!({
        "hasAccessToAllTenants": tenancy.has_access_to_all(req.user.as_ref()),
        "tenantOptions": options(&tenants),
    });
    text_response(StatusCode::OK, answer.to_string())
}

pub(super) fn add_components(config: &mut Config, setup: &Arc<Setup>) {
    let function = json!({ "$function": true });
    let names = document! {
        "tenantsArrayFieldName": setup.tenancy.tenants_array_field_name,
        "tenantsArrayTenantFieldName": setup.tenancy.tenants_array_tenant_field_name,
        "tenantsCollectionSlug": setup.tenancy.tenants_collection_slug,
        "useAsTitle": setup.use_as_title,
        "userHasAccessToAllTenants": function,
    };
    let mut admin = std::mem::take(&mut config.settings.admin);
    if !setup.globals.is_empty() {
        let mut props = document! {
            "globalSlugs": setup.globals,
            "tenantFieldName": setup.tenant_field,
        };
        props.extend(names.clone());
        let redirect = ComponentConfig {
            path: REDIRECT.into(),
            server_props: Some(props),
            ..ComponentConfig::default()
        };
        let own = setup.clone();
        admin = admin
            .add_component("actions", redirect)
            .load_component_data(REDIRECT, move |args| {
                let setup = own.clone();
                async move { redirect_data(&setup, args).await }
            });
    }
    let enabled = setup.collections.iter().chain(&setup.globals);
    let own = [&setup.users, &setup.tenancy.tenants_collection_slug];
    let enabled: Vec<_> = enabled.chain(own).collect();
    let mut props = document! { "enabledSlugs": enabled };
    if let Some(label) = &setup.options.tenant_selector_label {
        props.insert("label".into(), json!(label));
    }
    let with_props = |name: &str, props: Document| match component(name) {
        Component::WithProps(config) => ComponentConfig {
            client_props: Some(props),
            ..*config
        },
        _ => ComponentConfig::default(),
    };
    let own = setup.clone();
    config.settings.admin = admin
        .add_component("beforeNav", with_props("rsc#TenantSelector", props))
        .add_component(
            "providers",
            with_props("rsc#TenantSelectionProvider", names),
        )
        .load_component_data(PROVIDER, move |args: ComponentDataArgs| {
            let setup = own.clone();
            async move { provider_data(&setup, &args.req).await }
        });
}

async fn provider_data(setup: &Setup, req: &Req) -> Result<Document> {
    let has_access_to_all = setup.tenancy.has_access_to_all(req.user.as_ref());
    let tenants = tenants_of(req, &setup.tenancy, &setup.use_as_title).await?;
    let cookie = req.headers.cookie("payload-tenant");
    let selected = tenants
        .iter()
        .find(|tenant| cookie.as_ref() == Some(&tenant.id.to_text()));
    let selected = match &tenants[..] {
        [only] if !has_access_to_all => selected.or(Some(only)),
        _ => selected,
    };
    let mut props = document! {
        "initialHasAccessToAllTenants": has_access_to_all,
        "initialTenantOptions": options(&tenants),
    };
    if let Some(selected) = selected {
        props.insert("initialValue".into(), selected.id.clone());
    }
    Ok(props)
}

async fn redirect_data(setup: &Setup, args: ComponentDataArgs) -> Result<ComponentData> {
    let slug = args
        .collection_slug
        .filter(|slug| setup.globals.contains(slug));
    let Some(slug) = slug else {
        return Ok(ComponentData::Props(Document::new()));
    };
    let redirect = get_global_view_redirect(GlobalViewRedirect {
        slug,
        doc_id: args.id,
        req: args.req,
        tenancy: setup.tenancy.clone(),
        tenant_field_name: setup.tenant_field.clone(),
        use_as_title: setup.use_as_title.clone(),
        view: args.view_type.unwrap_or_default(),
    });
    Ok(match redirect.await? {
        Some(url) => ComponentData::Redirect(url),
        None => ComponentData::Props(Document::new()),
    })
}

#[derive(Clone, Debug)]
pub struct GlobalViewRedirect {
    pub slug: String,
    pub doc_id: Option<Id>,
    pub req: Req,
    pub tenancy: Tenancy,
    pub tenant_field_name: String,
    pub use_as_title: String,
    pub view: String,
}

pub async fn get_global_view_redirect(args: GlobalViewRedirect) -> Result<Option<String>> {
    let req = &args.req;
    let Some(user) = &req.user else {
        return Err(Error::unauthorized(&req.i18n));
    };
    let selected = req.headers.cookie("payload-tenant");
    let tenants = tenants_of(req, &args.tenancy, &args.use_as_title).await?;
    let is_selected = |tenant: &&Tenant| selected.as_ref() == Some(&tenant.id.to_text());
    let tenant = tenants.iter().find(is_selected).or(tenants.first());
    let Some(tenant) = tenant.map(|tenant| tenant.id.clone()) else {
        return Ok(Some(admin_url(req, "")));
    };
    let find = Find::new(args.slug.as_str())
        .depth(0)
        .filter(field(args.tenant_field_name.as_str()).is_in(json!([tenant])))
        .select(Select::include(["id"]))
        .user(user.clone());
    let doc = match req.cms.find_one(find).await {
        Ok(doc) => doc.and_then(|doc| doc.id()),
        Err(error) => {
            tracing::error!("{error} - Multi Tenant Redirect Error");
            return Ok(None);
        }
    };
    let path = match (args.view.as_str(), doc, &args.doc_id) {
        ("document", Some(id), current) if current.as_ref() == Some(&id) => return Ok(None),
        ("document" | "list", Some(id), _) => format!("/collections/{}/{id}", args.slug),
        ("document", None, Some(_)) | ("list", None, _) => create_path(&args, tenant).await?,
        _ => return Ok(None),
    };
    Ok(Some(admin_url(req, &path)))
}

async fn create_path(args: &GlobalViewRedirect, tenant: Value) -> Result<String> {
    let GlobalViewRedirect { slug, req, .. } = args;
    let versions = req.cms.collection(slug)?.versions.get();
    let drafts = versions.and_then(|versions| versions.drafts.get());
    if !drafts.is_some_and(|drafts| drafts.autosave.is_enabled()) {
        return Ok(format!("/collections/{slug}/create"));
    }
    let data = Document::from_iter([(args.tenant_field_name.clone(), tenant)]);
    let create = Create::new(slug.as_str(), data)
        .depth(0)
        .draft(true)
        .select(Select::include(["id"]))
        .user(req.user.clone());
    Ok(match req.cms.create(create).await {
        Ok(doc) => format!("/collections/{slug}/{}", doc.get("id").to_text()),
        Err(error) => {
            tracing::error!(
                "Error creating autosave global multi tenant document for {slug}: {error}"
            );
            "/".into()
        }
    })
}

fn admin_url(req: &Req, path: &str) -> String {
    let config = &req.cms.config;
    let route = config.routes.admin.trim_end_matches('/');
    let url = format!("{route}{path}");
    let url = if url.is_empty() { "/".into() } else { url };
    match config.trailing_slash && !url.ends_with("/") {
        true => format!("{url}/"),
        false => url,
    }
}
