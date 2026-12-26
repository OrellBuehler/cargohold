use cargohold_contracts::{Access, Component};
use cargohold_contracts::{
    ArrayField, ComponentConfig, Count, DefaultValue, DefaultValueArgs, DisabledIn, Document,
    Error, Field, FieldAccess, FieldAccessArgs, FieldAdmin, FieldBuilder, FilterOptions,
    FilterOptionsArgs, Find, Function, Position, RelationshipField, Result, Select, ValidateArgs,
    Validity, Value, array, field, json, relationship,
};
use cargohold_js::Js;
use cargohold_local_api::LocalApi;

use super::tenants::{Tenancy, get_tenant_from_cookie, get_user_tenant_ids, is_valid_assignment};
use crate::{options::options, translations::translated};

pub type TenantFieldBuilder = FieldBuilder<RelationshipField>;

options! {
    pub struct TenantFieldOptions {
        admin_users_slug: Option<String>,
        debug: bool,
        is_autosave_enabled: bool,
        overrides: fn(TenantFieldBuilder) -> TenantFieldBuilder,
        tenancy: Tenancy,
        unique: bool,
    }
}

options! {
    pub struct TenantsArrayFieldOptions {
        array_field_access: FieldAccess,
        array_field_name: Option<String>,
        array_tenant_field_name: Option<String>,
        include_default_field: Option<bool>,
        row_fields: Vec<Field>,
        tenant_field_access: FieldAccess,
        tenants_slug: Option<String>,
    }
}

pub fn tenants_array_field(options: TenantsArrayFieldOptions) -> FieldBuilder<ArrayField> {
    let name = |own: Option<String>, name: &str| own.unwrap_or_else(|| name.into());
    let mut tenant = relationship(
        name(options.array_tenant_field_name, "tenant"),
        name(options.tenants_slug, "tenants"),
    )
    .index()
    .required()
    .save_to_jwt();
    tenant.base.access = options.tenant_field_access;
    let fields = std::iter::once(tenant.into()).chain(options.row_fields);
    let mut tenants = array(name(options.array_field_name, "tenants"))
        .fields(fields.collect::<Vec<Field>>())
        .save_to_jwt();
    tenants.base.access = options.array_field_access;
    tenants
}

pub fn tenant_field(options: TenantFieldOptions) -> TenantFieldBuilder {
    let TenantFieldOptions {
        admin_users_slug,
        debug,
        is_autosave_enabled,
        overrides,
        tenancy,
        unique,
    } = options;
    let slug = tenancy.tenants_collection_slug.as_str();
    let mut own = relationship("tenant", slug);
    if let Some(overrides) = overrides {
        own = overrides.call(own);
    }
    own = own.index().relation_to(slug);
    own.base.unique = unique;
    let base = &mut own.base;
    if let Some(users) = admin_users_slug {
        let is_admin = || {
            let users = users.clone();
            Some(Function::new(move |args: FieldAccessArgs| {
                let user = args.req.user.as_ref();
                user.is_some_and(|user| user.collection() == users)
            }))
        };
        base.access.create = base.access.create.take().or_else(is_admin);
        base.access.update = base.access.update.take().or_else(is_admin);
    }
    fill_admin(&mut base.admin, debug, unique);
    base.label
        .get_or_insert_with(|| translated("plugin-multi-tenant:field-assignedTenant-label"));
    let has_many = own.kind.has_many;
    let is_hidden = base.admin.hidden;
    base.default_value.get_or_insert_with(|| {
        let tenancy = tenancy.clone();
        DefaultValue::function(move |args: DefaultValueArgs| {
            let tenancy = tenancy.clone();
            async move {
                let tenant =
                    default_tenant(&tenancy, &args, is_hidden, is_autosave_enabled).await?;
                Ok::<_, Error>(Some(match tenant {
                    Some((tenant, true)) if has_many => json!([tenant]),
                    Some((tenant, _)) => tenant,
                    None => Value::Null,
                }))
            }
        })
    });
    base.validate = Some(validation(base.validate.take(), tenancy.clone()));
    own.kind.filter_options.get_or_insert_with(|| {
        FilterOptions::function(move |args: FilterOptionsArgs| {
            let tenants = get_user_tenant_ids(args.req.user.as_ref(), &tenancy);
            match tenants.is_empty() {
                true => Access::Allow,
                false => field("id").is_in(json!(tenants)).into(),
            }
        })
    });
    own
}

fn fill_admin(admin: &mut FieldAdmin, debug: bool, unique: bool) {
    admin.allow_create.get_or_insert(false);
    admin.allow_edit.get_or_insert(false);
    admin.position.get_or_insert(Position::Sidebar);
    if admin.disabled.is_unset() {
        admin.disabled = DisabledIn {
            column: Some(true),
            filter: Some(true),
            group_by: Some(true),
            ..DisabledIn::default()
        }
        .into();
    }
    let mut component = match admin.components.field.take() {
        Some(Component::WithProps(own)) => *own,
        _ => ComponentConfig {
            path: "@payloadcms/plugin-multi-tenant/client#TenantField".into(),
            ..ComponentConfig::default()
        },
    };
    let props = component.client_props.get_or_insert_with(Document::new);
    if debug {
        props.insert("debug".into(), true.into());
    }
    props.insert("unique".into(), unique.into());
    admin.components.field = Some(component.into());
}

async fn default_tenant(
    tenancy: &Tenancy,
    args: &DefaultValueArgs,
    is_hidden: bool,
    is_autosave_enabled: bool,
) -> Result<Option<(Value, bool)>> {
    let req = &args.req;
    let slug = tenancy.tenants_collection_slug.as_str();
    if let Some(tenant) = get_tenant_from_cookie(&req.headers, tenancy.id_type(req)) {
        let count = Count::new(slug)
            .filter(field("id").is_in(json!([tenant])))
            .req(req);
        if req.cms.count(count).await?.total_docs > 0 {
            return Ok(Some((tenant.into(), false)));
        }
    }
    let Some(user) = &req.user else {
        return Ok(None);
    };
    if is_hidden && tenancy.has_access_to_all(Some(user)) {
        let find = Find::new(slug)
            .depth(0)
            .limit(2)
            .req(req)
            .select(Select::include(["id"]));
        let mut tenants = req.cms.find(find).await?.docs;
        if let (Some(mut tenant), true) = (tenants.pop(), tenants.is_empty()) {
            let id = tenant.shift_remove("id").unwrap_or_default();
            return Ok(Some((id, true)));
        }
    }
    let first = is_autosave_enabled
        .then(|| get_user_tenant_ids(Some(user), tenancy).into_iter().next())
        .flatten();
    Ok(first.map(|tenant| (tenant.into(), false)))
}

fn validation(
    own: Option<Function<ValidateArgs, Validity>>,
    tenancy: Tenancy,
) -> Function<ValidateArgs, Validity> {
    Function::new(move |args: ValidateArgs| {
        let own = own.clone();
        let tenancy = tenancy.clone();
        async move {
            if let Some(own) = own
                && let Validity::Invalid(message) = own.call(args.clone()).await?
            {
                return Ok(Validity::Invalid(message));
            }
            let value = args.value.as_ref();
            let is_empty = args.field.has_many() && value.length() == Some(0);
            if !value.is_truthy() || is_empty {
                return Ok(args.req.t("validation:required").into());
            }
            let previous = args.previous_value.as_ref();
            Ok::<_, Error>(
                match is_valid_assignment(&args.req, &tenancy, value, previous) {
                    true => Validity::Valid,
                    false => args.req.t("validation:invalidSelection").into(),
                },
            )
        }
    })
}
