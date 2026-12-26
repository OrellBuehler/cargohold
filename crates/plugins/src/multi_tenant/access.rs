use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, CollectionAccess, Config, Error, Function, Result, User, Where, field, json,
};
use indexmap::IndexMap;

use super::{AccessResultArgs, Setup, tenants::get_user_tenant_ids};

type Rule = Function<AccessArgs, Access>;
type Rules = fn(&mut CollectionAccess) -> &mut Option<Rule>;

const RULES: [(&str, Rules); 7] = [
    ("create", |access| &mut access.create),
    ("read", |access| &mut access.read),
    ("update", |access| &mut access.update),
    ("delete", |access| &mut access.delete),
    ("readVersions", |access| &mut access.read_versions),
    ("unlock", |access| &mut access.unlock),
    ("validate", |access| &mut access.validate),
];

#[derive(Clone, Debug)]
struct Limit {
    change: Option<Function<AccessResultArgs, Access>>,
    slug: String,
    field_name: String,
    setup: Arc<Setup>,
}

pub(super) fn add(config: &mut Config, setup: &Arc<Setup>) {
    let options = &setup.options;
    let limit = |slug: &str, field_name: &str, change: &Option<_>| Limit {
        change: change.clone(),
        slug: slug.into(),
        field_name: field_name.into(),
        setup: setup.clone(),
    };
    let mut limits = vec![limit(
        &setup.users,
        &setup.users_field(),
        &options.users_access_result_override,
    )];
    for collection in &config.collections {
        let slug = collection.slug.as_str();
        if slug == setup.tenancy.tenants_collection_slug {
            if options.use_tenants_collection_access != Some(false) {
                limits.push(limit(slug, "id", &None));
            }
        } else if let Some(own) = options.collections.get(slug)
            && slug != setup.users
            && own.use_tenant_access != Some(false)
        {
            let change = &own.access_result_override;
            limits.push(limit(slug, &setup.tenant_field, change));
        }
    }
    let limits = limits.into_iter().map(|limit| (limit.slug.clone(), limit));
    let (changed, plain): (IndexMap<_, _>, IndexMap<_, _>) =
        limits.partition(|(_, limit)| limit.change.is_some());
    for collection in &mut config.collections {
        if let Some(limit) = changed.get(&collection.slug) {
            limit_collection(&mut collection.access, limit);
        }
    }
    if !plain.is_empty() {
        let base = &mut config.settings.base_access.collections;
        limit_all_collections(base, &Arc::new(plain));
    }
}

fn limit_all_collections(base: &mut CollectionAccess, limits: &Arc<IndexMap<String, Limit>>) {
    let update = base.update.clone();
    for (key, rule) in RULES {
        let own = rule(base).take();
        let own = own.or_else(|| update.clone().filter(|_| key == "validate"));
        let limits = limits.clone();
        *rule(base) = Some(Function::new(move |args: AccessArgs| {
            let own = own.clone();
            let limits = limits.clone();
            async move {
                let access = match own {
                    Some(own) => own.call(args.clone()).await?,
                    None => Access::Allow,
                };
                let Some(limit) = limits.get(&args.slug) else {
                    return Ok(access);
                };
                let is_create = key == "create";
                if access.is_denied() || (is_create && matches!(access, Access::Where(_))) {
                    return Ok(access);
                }
                let access = limit.apply(key, access, args).await?;
                Ok::<_, Error>(match is_create {
                    true => (!access.is_denied()).into(),
                    false => access,
                })
            }
        }));
    }
}

fn limit_collection(access: &mut CollectionAccess, limit: &Limit) {
    let update = access.update.clone();
    for (key, rule) in RULES {
        let own = rule(access).take();
        let own = own.or_else(|| update.clone().filter(|_| key == "validate"));
        let limit = limit.clone();
        *rule(access) = Some(Function::new(move |args: AccessArgs| {
            let own = own.clone();
            let limit = limit.clone();
            async move {
                let access = match own {
                    Some(own) => own.call(args.clone()).await?,
                    None => args.req.user.is_some().into(),
                };
                limit.apply(key, access, args).await
            }
        }));
    }
}

impl Limit {
    async fn apply(&self, key: &'static str, access: Access, args: AccessArgs) -> Result<Access> {
        let access = match args.req.user.as_ref().filter(|_| !access.is_denied()) {
            Some(user) => self.limited(key, access, user),
            None => access,
        };
        match &self.change {
            Some(change) => {
                let args = AccessResultArgs {
                    access_key: key,
                    access_result: access,
                    args,
                };
                change.call(args).await
            }
            None => Ok(access),
        }
    }

    fn limited(&self, key: &str, access: Access, user: &User) -> Access {
        let Setup { tenancy, users, .. } = &*self.setup;
        if user.collection() != users || tenancy.has_access_to_all(Some(user)) {
            return access;
        }
        let itself = || field("id").equals(user.get("id").cloned().unwrap_or_default());
        let is_user = self.slug == user.collection();
        let tenants = get_user_tenant_ids(Some(user), tenancy);
        if tenants.is_empty() {
            return if is_user {
                itself().into()
            } else {
                Access::Deny
            };
        }
        let field_name = match key {
            "readVersions" => format!("version.{}", self.field_name),
            _ => self.field_name.clone(),
        };
        let own = field(field_name).is_in(json!(tenants));
        let own = match is_user {
            true => Where::any_of([itself(), own]),
            false => own,
        };
        Access::Where(match access {
            Access::Where(filter) => Where::all_of([filter, own]),
            _ => own,
        })
    }
}
