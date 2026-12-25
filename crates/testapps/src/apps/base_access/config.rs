use cargohold::{
    Access, AccessArgs, AdminAccessArgs, BaseAccess, Collection, CollectionAccess, Config, Global,
    GlobalAccess, Req, TypescriptConfig, field, text,
};

fn admin(args: AdminAccessArgs) -> bool {
    !(is_denied(&args.req) && args.slug == "users")
}

fn create(args: AccessArgs) -> bool {
    !(is_denied(&args.req) && ["base-access-posts", "users"].contains(&&*args.slug))
}

fn read(args: AccessArgs) -> Access {
    let tenant = args
        .req
        .headers
        .get("x-base-access-tenant")
        .and_then(|tenant| tenant.to_str().ok());
    match tenant.filter(|tenant| args.slug == "base-access-posts" && !tenant.is_empty()) {
        Some(tenant) => field("tenant").equals(tenant).into(),
        None => Access::Allow,
    }
}

fn update(args: AccessArgs) -> bool {
    !(is_denied(&args.req) && args.slug == "base-access-posts")
}

fn update_2(args: AccessArgs) -> bool {
    !(is_denied(&args.req) && args.slug == "base-access-settings")
}

fn base_access_posts() -> Collection {
    Collection::new("base-access-posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| field("status").equals("published"))
        .update_access(|_| true)
        .field(text("title"))
        .field(text("tenant"))
        .field(text("status"))
        .versions(false)
}

fn base_access_settings() -> Global {
    Global::new("base-access-settings")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .base_access(
            BaseAccess::new()
                .collections(
                    CollectionAccess::default()
                        .admin(admin)
                        .create(create)
                        .read(read)
                        .update(update),
                )
                .globals(GlobalAccess::default().update(update_2)),
        )
        .collection(base_access_posts())
        .global(base_access_settings())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}

fn is_denied(req: &Req) -> bool {
    req.headers
        .get("x-deny-base-access")
        .is_some_and(|value| value == "true")
}
