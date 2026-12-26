use cargohold::{
    User, Value,
    js::{Js, Prop},
    json,
};

pub fn check_role(all_roles: Option<&Value>, user: Option<&User>) -> bool {
    let all_roles = all_roles.defined_or(json!([]));
    if user.is_some() {
        if all_roles.list().is_some_and(|items| {
            items.iter().any(|role| {
                user.prop("roles").list().is_some_and(|items| {
                    items.iter().any(|individual_role| individual_role.is(role))
                })
            })
        }) {
            return true;
        }
    }
    false
}
