use std::sync::{Arc, Mutex};

use cargohold::{
    AccessArgs, Auth, Cms, Collection, CollectionAdmin, Config, Create, DeleteById, Document,
    DocumentExt, Find, FindById, Id, LocalApi, Memory, Result, User, Validate, document,
    js::{Js, Prop},
    json,
    plugins::multi_tenant::{
        AccessResultArgs, MultiTenantOptions, TenantCollection, multi_tenant_plugin,
    },
    relationship, start, text,
};

fn options() -> MultiTenantOptions {
    MultiTenantOptions::new()
        .collection("posts", TenantCollection::new())
        .collection("home", TenantCollection::new().is_global(true))
        .user_has_access_to_all_tenants(|user: User| user.prop("name").is("admin"))
}

fn config(options: MultiTenantOptions) -> Config {
    let users = Collection::new("users")
        .auth(Auth::default())
        .field(text("name"));
    let tenants = Collection::new("tenants")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"));
    let posts = Collection::new("posts")
        .field(text("title"))
        .field(relationship("related", "posts"))
        .update_access(|args: AccessArgs| !args.req.context.get("locked").is(true));
    let home = Collection::new("home").field(text("title"));
    let mut config = Config::new("secret", Memory)
        .collections([users, tenants, posts, home])
        .plugin(multi_tenant_plugin(options));
    config.settings.auth.password_hash_iterations = 100_000;
    config
}

fn run(options: MultiTenantOptions, test: impl AsyncFnOnce(Cms) -> Result<()>) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let cms = start(config(options)).await.unwrap();
        test(cms).await.unwrap();
    });
}

async fn create(cms: &Cms, collection: &str, data: Document) -> Result<Document> {
    let create = Create::new(collection, data).depth(0).override_access(true);
    cms.create(create).await
}

async fn tenant(cms: &Cms, name: &str) -> Result<Id> {
    let tenant = create(cms, "tenants", document! { "name": name }).await?;
    Ok(tenant.id().unwrap())
}

async fn user(cms: &Cms, name: &str, tenants: &[&Id]) -> Result<User> {
    let tenants = tenants.iter().map(|id| json!({ "tenant": id }));
    let data = document! {
        "email": format!("{name}@example.com"),
        "name": name,
        "password": "a long password",
        "tenants": tenants.collect::<Vec<_>>(),
    };
    let user = create(cms, "users", data).await?;
    Ok(User::new("users", user))
}

async fn titles(cms: &Cms, user: &User) -> Result<Vec<String>> {
    let posts = cms.find(Find::new("posts").user(user.clone())).await?.docs;
    Ok(posts
        .iter()
        .map(|post| post.get("title").to_text())
        .collect())
}

#[test]
fn users_only_reach_their_tenants() {
    run(options(), async |cms| {
        let (one, two) = (tenant(&cms, "one").await?, tenant(&cms, "two").await?);
        for (title, tenant) in [("a", &one), ("b", &two)] {
            create(
                &cms,
                "posts",
                document! { "title": title, "tenant": tenant },
            )
            .await?;
        }
        let member = user(&cms, "member", &[&one]).await?;
        let stranger = user(&cms, "stranger", &[]).await?;
        let admin = user(&cms, "admin", &[]).await?;
        assert_eq!(titles(&cms, &member).await?, ["a"]);
        assert_eq!(titles(&cms, &admin).await?, ["b", "a"]);
        assert!(titles(&cms, &stranger).await.is_err());

        let users = Find::new("users").user(stranger.clone());
        assert_eq!(cms.find(users).await?.docs[0].id(), stranger.id());

        let move_to = async |user: &User, tenant: &Id| {
            let data = document! { "title": "c", "tenant": tenant };
            cms.create(Create::new("posts", data).user(user.clone()))
                .await
        };
        assert!(move_to(&member, &one).await.is_ok());
        let error = move_to(&member, &two).await.unwrap_err();
        assert_eq!(error.message, "The following field is invalid: tenant");
        assert!(move_to(&admin, &two).await.is_ok());
        Ok(())
    });
}

#[test]
fn documents_go_with_their_tenant() {
    run(options(), async |cms| {
        let (one, two) = (tenant(&cms, "one").await?, tenant(&cms, "two").await?);
        for collection in ["posts", "home"] {
            create(&cms, collection, document! { "tenant": one }).await?;
        }
        let member = user(&cms, "member", &[&one, &two]).await?;
        cms.delete_by_id(DeleteById::new("tenants", one).override_access(true))
            .await?;
        for collection in ["posts", "home"] {
            let left = cms.find(Find::new(collection).override_access(true));
            assert_eq!(left.await?.docs.len(), 0);
        }
        let find = FindById::new("users", member.id().unwrap()).depth(0);
        let member = cms.find_by_id(find.override_access(true)).await?;
        let tenants = member.prop("tenants");
        assert_eq!(tenants.length(), Some(1));
        assert!(tenants.prop(0).prop("tenant").is(two));
        Ok(())
    });
}

#[test]
fn an_app_can_change_the_access_result() {
    let results = Arc::new(Mutex::new(Vec::new()));
    let seen = results.clone();
    let posts = TenantCollection::new()
        .access_result_override(move |args: AccessResultArgs| {
            let is_denied = args.access_result.is_denied();
            seen.lock().unwrap().push((args.access_key, is_denied));
            args.access_result
        })
        .tenant_field_overrides(|field| field.has_many(true));
    run(options().collection("posts", posts), async |cms| {
        let one = tenant(&cms, "one").await?;
        let admin = user(&cms, "admin", &[]).await?;
        for (locked, is_valid) in [(true, false), (false, true)] {
            let data = document! { "tenant": [one], "title": "a" };
            let validate = Validate::new("posts")
                .data(data)
                .context(document! { "locked": locked })
                .user(admin.clone());
            assert_eq!(cms.validate(validate).await.is_ok(), is_valid);
        }
        Ok(())
    });
    let results = results.lock().unwrap();
    assert_eq!(*results, [("validate", true), ("validate", false)]);
}
