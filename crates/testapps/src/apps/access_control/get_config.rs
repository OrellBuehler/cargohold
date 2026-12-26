use std::time::Duration;

use cargohold::{
    Access, AccessArgs, AdminAccessArgs, BeforeDeleteArgs, Document, DocumentExt, FieldAccessArgs,
    FindGlobal, Id, IdType, LocalApi, Req, Result, User, Value, Where, field,
};

pub fn public_readability_access(args: FieldAccessArgs) -> bool {
    let sibling = args.sibling_data;
    args.req.user.is_some() || sibling.is_some_and(|data| is_on(&data, "allowPublicReadability"))
}

pub fn use_request_headers_access(args: AccessArgs) -> bool {
    let header = args.req.headers.get("authorization");
    header.is_some_and(|header| header == "Bearer testBearerToken")
}

pub fn read_versions(_: AccessArgs) -> bool {
    true
}

pub async fn users_admin_access(args: AdminAccessArgs) -> bool {
    let email = args.req.user.as_ref().and_then(|user| user.text("email"));
    if email == Some("no-admin-access@payloadcms.com") {
        return false;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    true
}

pub fn users_unlock_access(args: AccessArgs) -> Access {
    match args.user() {
        Some(user) if user.collection() == "users" => field("id").equals(user["id"].clone()).into(),
        _ => Access::Deny,
    }
}

pub fn roles_create_access(args: FieldAccessArgs) -> bool {
    is_admin(&args.req)
}

pub fn roles_update_access(args: FieldAccessArgs) -> bool {
    is_admin(&args.req)
}

pub fn posts_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("title").not_equals("archived"))
}

pub fn user_restricted_collection_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("name").not_equals("archived"))
}

pub fn user_restricted_collection_update_access(args: AccessArgs) -> Where {
    let email = args.user().and_then(|user| user.get("email")).cloned();
    field("name").equals(email)
}

pub fn restricted_versions_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("hidden").not_equals(true))
}

pub fn restricted_versions_read_versions_access(args: AccessArgs) -> Access {
    user_or(&args, field("version.hidden").not_equals(true))
}

pub fn restricted_versions_admin_panel_read_access(args: AccessArgs) -> bool {
    args.user().is_some()
}

pub fn approved_title_update_access(args: FieldAccessArgs) -> bool {
    !args.doc.is_some_and(|doc| is_on(&doc, "lockTitle"))
}

pub fn doc_level_access_before_delete(args: BeforeDeleteArgs) {
    let context = &args.req.context;
    if let Some(Value::Array(mut calls)) = context.get("beforeDeleteCalls") {
        calls.push(args.id.into());
        context.set("beforeDeleteCalls", calls);
    }
}

pub fn hidden_access_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("hidden").not_equals(true))
}

pub fn hidden_access_count_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("hidden").not_equals(true))
}

fn has_id(args: &AccessArgs) -> bool {
    match args.id {
        Some(Id::Number(id)) => id != 0,
        Some(Id::Text(ref id)) => {
            let number = id.parse::<f64>();
            args.req.cms.db.default_id_type() == IdType::Text
                || number.is_ok_and(|number| !number.is_nan() && number != 0.0)
        }
        None => false,
    }
}

pub fn inherited_read_versions_read_access(args: AccessArgs) -> Access {
    if has_id(&args) {
        return Access::Deny;
    }
    field("secret").equals("allowed").into()
}

pub fn restricted_update_access(args: FieldAccessArgs) -> bool {
    !args.data.is_some_and(|data| is_on(&data, "isRestricted"))
}

pub fn where_cache_same_delete_access(args: AccessArgs) -> Access {
    admin_role(&args, "userRole")
}

pub fn where_cache_same_read_access(args: AccessArgs) -> Access {
    admin_role(&args, "userRole")
}

pub fn where_cache_same_update_access(args: AccessArgs) -> Access {
    admin_role(&args, "userRole")
}

pub fn where_cache_unique_delete_access(args: AccessArgs) -> Access {
    admin_role(&args, "deleteRole")
}

pub fn where_cache_unique_read_access(args: AccessArgs) -> Access {
    admin_role(&args, "readRole")
}

pub fn where_cache_unique_update_access(args: AccessArgs) -> Access {
    admin_role(&args, "updateRole")
}

pub async fn parent_field_read_access(args: FieldAccessArgs) -> bool {
    tokio::time::sleep(Duration::from_millis(1)).await;
    is_admin(&args.req)
}

pub async fn parent_field_update_access(args: FieldAccessArgs) -> bool {
    tokio::time::sleep(Duration::from_millis(1)).await;
    is_admin(&args.req)
}

pub fn access_relation_parent_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("status").equals("published"))
}

pub fn access_relation_child_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("createdAt").exists(true))
}

pub fn self_referential_read_access(args: AccessArgs) -> Access {
    user_or(&args, field("isPublic").equals(true))
}

pub fn inherited_read_versions_global_read_access(args: AccessArgs) -> Access {
    if has_id(&args) {
        return Access::Deny;
    }
    field("visible").equals(true).into()
}

pub async fn test_read_access(args: AccessArgs) -> Result<bool> {
    let find = FindGlobal::new("settings").override_access(true);
    let settings = args.req.cms.find_global(find).await?;
    Ok(settings.is_some_and(|settings| is_on(&settings, "test")))
}

pub fn user_restricted_global_update_access(args: AccessArgs) -> bool {
    let name = args.data.as_ref().and_then(|data| data.get("name"));
    name == args.user().and_then(|user| user.get("email"))
}

fn is_admin(req: &Req) -> bool {
    let user = req.user.as_ref();
    user.is_some_and(|user| user.collection() == "users" && has_role(user, "admin"))
}

fn has_role(user: &User, role: &str) -> bool {
    let roles = user.get("roles").and_then(Value::as_array);
    roles.is_some_and(|roles| roles.iter().any(|own| own == role))
}

fn is_on(data: &Document, name: &str) -> bool {
    data.get(name) == Some(&Value::Bool(true))
}

fn user_or(args: &AccessArgs, filter: Where) -> Access {
    match args.user() {
        Some(_) => Access::Allow,
        None => filter.into(),
    }
}

fn admin_role(args: &AccessArgs, name: &str) -> Access {
    match is_admin(&args.req) {
        true => field(name).equals("admin").into(),
        false => Access::Deny,
    }
}
