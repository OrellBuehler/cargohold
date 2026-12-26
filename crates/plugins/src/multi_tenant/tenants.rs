use cargohold_contracts::{
    Find, Id, IdType, Req, Result, Select, SyncFunction, User, Value, Where, field, json,
};
use cargohold_js::{Header, Js, Prop};
use cargohold_local_api::LocalApi;
use http::HeaderMap;

const COOKIE: &str = "payload-tenant";

#[derive(Clone, Debug)]
pub struct Tenancy {
    pub tenants_collection_slug: String,
    pub tenants_array_field_name: String,
    pub tenants_array_tenant_field_name: String,
    pub user_has_access_to_all_tenants: Option<SyncFunction<User, bool>>,
}

impl Default for Tenancy {
    fn default() -> Self {
        Self {
            tenants_collection_slug: "tenants".into(),
            tenants_array_field_name: "tenants".into(),
            tenants_array_tenant_field_name: "tenant".into(),
            user_has_access_to_all_tenants: None,
        }
    }
}

impl Tenancy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tenants_collection_slug(mut self, slug: impl Into<String>) -> Self {
        self.tenants_collection_slug = slug.into();
        self
    }

    pub fn tenants_array_field_name(mut self, name: impl Into<String>) -> Self {
        self.tenants_array_field_name = name.into();
        self
    }

    pub fn tenants_array_tenant_field_name(mut self, name: impl Into<String>) -> Self {
        self.tenants_array_tenant_field_name = name.into();
        self
    }

    pub fn user_has_access_to_all_tenants(
        self,
        has_access: impl Fn(User) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.user_has_access_to_all_tenants_with(SyncFunction::new(has_access))
    }

    pub(super) fn user_has_access_to_all_tenants_with(
        mut self,
        has_access: SyncFunction<User, bool>,
    ) -> Self {
        self.user_has_access_to_all_tenants = Some(has_access);
        self
    }

    pub(super) fn has_access_to_all(&self, user: Option<&User>) -> bool {
        let (Some(user), Some(has_access)) = (user, &self.user_has_access_to_all_tenants) else {
            return false;
        };
        has_access.call(user.clone())
    }

    pub(super) fn id_type(&self, req: &Req) -> IdType {
        let collection = req.cms.config.collection(&self.tenants_collection_slug);
        collection
            .and_then(|collection| collection.custom_id_type)
            .unwrap_or_else(|| req.cms.db.default_id_type())
    }
}

pub fn get_tenant_from_cookie(headers: &HeaderMap, id_type: IdType) -> Option<Id> {
    let tenant = headers.cookie(COOKIE).filter(|tenant| !tenant.is_empty())?;
    let number = (id_type == IdType::Number).then(|| tenant.trim().parse().ok());
    Some(number.flatten().map_or(Id::Text(tenant), Id::Number))
}

pub(super) fn id_of(value: &Value) -> Option<Id> {
    match value {
        Value::Object(tenant) => tenant.get("id").and_then(Id::from_value),
        value => Id::from_value(value),
    }
}

pub fn get_user_tenant_ids(user: Option<&User>, tenancy: &Tenancy) -> Vec<Id> {
    let rows = user.prop(&tenancy.tenants_array_field_name);
    let rows = rows.and_then(Value::as_array).into_iter().flatten();
    rows.filter_map(|row| row.get(&tenancy.tenants_array_tenant_field_name))
        .filter_map(id_of)
        .collect()
}

pub fn get_tenant_access(user: Option<&User>, field_name: &str, tenancy: &Tenancy) -> Where {
    field(field_name).is_in(json!(get_user_tenant_ids(user, tenancy)))
}

pub(super) fn is_valid_assignment(
    req: &Req,
    tenancy: &Tenancy,
    value: Option<&Value>,
    previous: Option<&Value>,
) -> bool {
    if tenancy.has_access_to_all(req.user.as_ref()) {
        return true;
    }
    if req.user.is_none() && req.api == cargohold_contracts::Api::Local {
        return true;
    }
    let submitted = ids_in(value);
    let stored = ids_in(previous);
    if submitted.len() == stored.len() && submitted.iter().all(|id| stored.contains(id)) {
        return true;
    }
    let assigned = get_user_tenant_ids(req.user.as_ref(), tenancy);
    let assigned: Vec<_> = assigned.iter().map(Js::to_text).collect();
    !submitted.is_empty() && submitted.iter().all(|id| assigned.contains(id))
}

fn ids_in(value: Option<&Value>) -> Vec<String> {
    let text = |value: &Value| id_of(value).map(|id| id.to_text()).unwrap_or_default();
    match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(values)) => values.iter().map(text).collect(),
        Some(value) => vec![text(value)],
    }
}

pub(super) struct Tenant {
    pub label: String,
    pub id: Value,
}

pub(super) async fn tenants_of(
    req: &Req,
    tenancy: &Tenancy,
    use_as_title: &str,
) -> Result<Vec<Tenant>> {
    let Some(user) = &req.user else {
        return Ok(Vec::new());
    };
    let slug = tenancy.tenants_collection_slug.as_str();
    let is_orderable = req.cms.collection(slug)?.orderable;
    let mut names = vec![use_as_title];
    names.extend(is_orderable.then_some("_order"));
    let mut find = Find::new(slug)
        .depth(0)
        .limit(0)
        .select(Select::include(names))
        .sort(if is_orderable { "_order" } else { use_as_title })
        .user(user.clone());
    if !tenancy.has_access_to_all(Some(user)) {
        let own = get_user_tenant_ids(Some(user), tenancy);
        if own.is_empty() {
            return Ok(Vec::new());
        }
        find = find.filter(field("id").is_in(json!(own)));
    }
    let tenants = req.cms.find(find).await?.docs.into_iter();
    Ok(tenants
        .map(|tenant| Tenant {
            label: tenant.get(use_as_title).to_text(),
            id: tenant.get("id").cloned().unwrap_or_default(),
        })
        .collect())
}
