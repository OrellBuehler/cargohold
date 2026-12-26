use std::sync::Arc;

use cargohold_contracts::{
    AfterDeleteArgs, BeforeValidateArgs, Delete, Document, Entity, Error, Find, Function, Hook,
    Result, UpdateById, Value, field, json,
};
use cargohold_js::{Js, Prop, add_response_header, field_error, generate_cookie, now_ms};
use cargohold_local_api::LocalApi;

use super::{
    Setup,
    tenants::{get_tenant_from_cookie, is_valid_assignment},
};

pub(super) fn enforce_membership(setup: &Arc<Setup>) -> Hook<BeforeValidateArgs, Option<Document>> {
    let setup = setup.clone();
    Function::new(move |args: BeforeValidateArgs| {
        let name = &setup.tenant_field;
        let Some(value) = args.data.get(name) else {
            return Ok(());
        };
        let previous = args.original_doc.as_ref().and_then(|doc| doc.get(name));
        if is_valid_assignment(&args.req, &setup.tenancy, Some(value), previous) {
            return Ok(());
        }
        let message = args.req.t("validation:invalidSelection");
        let entity = Entity::Collection(&args.collection.slug);
        let errors = vec![field_error(name, message)];
        Err(Error::validation(
            &args.req.i18n,
            Some(entity),
            None,
            errors,
        ))
    })
}

pub(super) async fn clean_up(setup: &Setup, args: AfterDeleteArgs) -> Result<()> {
    let AfterDeleteArgs { id, req, .. } = args;
    let tenancy = &setup.tenancy;
    if get_tenant_from_cookie(&req.headers, tenancy.id_type(&req)).as_ref() == Some(&id) {
        let expired = generate_cookie(json!({
            "name": "payload-tenant",
            "expires": now_ms() - 1000.0,
            "path": "/",
            "value": "",
        }));
        add_response_header(&req, "set-cookie", expired)?;
    }
    for slug in setup.collections.iter().chain(&setup.globals) {
        let delete = Delete::new(slug.as_str())
            .filter(field(setup.tenant_field.as_str()).is_in(json!([id])))
            .override_access(true)
            .req(&req);
        req.cms.delete(delete).await?;
    }
    let users = Find::new(setup.users.as_str())
        .depth(0)
        .filter(field(setup.users_field()).is_in(json!([id])))
        .limit(0)
        .override_access(true)
        .req(&req);
    let users = match req.cms.find(users).await {
        Ok(users) => users.docs,
        Err(error) => {
            tracing::error!("Error deleting tenants from users: {error}");
            return Ok(());
        }
    };
    let array = &tenancy.tenants_array_field_name;
    for user in users {
        let rows = user.prop(array).and_then(Value::as_array);
        let others = rows.into_iter().flatten().filter(|row| {
            let tenant = row.prop(&tenancy.tenants_array_tenant_field_name);
            tenant.is_truthy() && !tenant.is(&id)
        });
        let others: Value = others.cloned().collect();
        let data = Document::from_iter([(array.clone(), others)]);
        let update = UpdateById::new(setup.users.as_str(), user.prop("id").to_id(), data)
            .override_access(true)
            .req(&req);
        req.cms.update_by_id(update).await?;
    }
    Ok(())
}
