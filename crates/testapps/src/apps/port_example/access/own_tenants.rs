use cargohold::{
    Access, AccessArgs, Value, field,
    js::{Js, Prop},
    json,
};

pub fn own_tenants(args: AccessArgs) -> Access {
    let tenants = args
        .req
        .user
        .prop("tenants")
        .truthy_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    if item.prop("tenant").type_of() == "object" {
                        item.prop("tenant").prop("id").cloned()
                    } else {
                        item.prop("tenant").cloned()
                    }
                })
                .collect::<Value>()
        });
    Access::Where(field("tenant").is_in(tenants.clone()))
}
