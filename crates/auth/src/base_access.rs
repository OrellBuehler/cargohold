use cargohold_contracts::{
    Access, AccessArgs, AdminAccessArgs, BaseAccess, Clause, CollectionAccess, Condition, Error,
    Function, GlobalAccess, Id, Operator, Req, Result, SanitizedCollection, SanitizedGlobal, Where,
    db::FindOne, execute_access,
};

use crate::user::{context, without_trash};

type Rule = Function<AccessArgs, Access>;
type BaseRule = fn(&BaseAccess) -> Option<&Rule>;
type AdminRule = Function<AdminAccessArgs, bool>;

pub(crate) fn is_admin_user(req: &Req) -> bool {
    let user = req.user.as_ref();
    user.is_some_and(|user| req.cms.config.admin.user.as_deref() == Some(user.collection()))
}

fn admin_users() -> Rule {
    Function::new(|args: AccessArgs| is_admin_user(&args.req))
}

async fn combined<F: Future<Output = Result<Access>>>(
    args: AccessArgs,
    base: BaseRule,
    may_filter: bool,
    own: impl FnOnce(AccessArgs) -> F,
) -> Result<Access> {
    let Some(base) = base(&args.req.cms.config.base_access).cloned() else {
        return own(args).await;
    };
    let base = base.call(args.clone()).await?;
    if base.is_denied() {
        return Ok(base);
    }
    if !may_filter && matches!(base, Access::Where(_)) {
        let message = "baseAccess must return a boolean for collection create operations.";
        return Err(Error::internal(message));
    }
    Ok(match (base, own(args).await?) {
        (Access::Where(base), Access::Where(own)) => base.and(own).into(),
        (base, Access::Allow) => base,
        (_, own) => own,
    })
}

fn with_base(slug: &str, own: Rule, base: BaseRule, may_filter: bool) -> Option<Rule> {
    let slug = slug.to_owned();
    Some(Function::new(move |mut args: AccessArgs| {
        args.slug.clone_from(&slug);
        let own = own.clone();
        combined(args, base, may_filter, move |args| own.call(args))
    }))
}

async fn combined_admin(
    mut args: AdminAccessArgs,
    slug: String,
    own: Option<AdminRule>,
) -> Result<bool> {
    args.slug = slug;
    let base = args.req.cms.config.base_access.collections.admin.clone();
    if let Some(base) = base
        && !base.call(args.clone()).await?
    {
        return Ok(false);
    }
    match own {
        Some(own) => own.call(args).await,
        None => {
            let is_admin = args.req.cms.config.admin.user.as_ref() == Some(&args.slug);
            Ok(is_admin && args.req.user.is_some())
        }
    }
}

pub fn collection_access(slug: &str, access: CollectionAccess) -> CollectionAccess {
    let wrap = |own: Option<Rule>, base: BaseRule, may_filter: bool| {
        with_base(slug, own.unwrap_or_else(admin_users), base, may_filter)
    };
    let admin = access.admin;
    let own_slug = slug.to_owned();
    let validate = access.validate.or_else(|| access.update.clone());
    CollectionAccess {
        admin: Some(Function::new(move |args: AdminAccessArgs| {
            combined_admin(args, own_slug.clone(), admin.clone())
        })),
        create: wrap(
            access.create,
            |base| base.collections.create.as_ref(),
            false,
        ),
        delete: wrap(access.delete, |base| base.collections.delete.as_ref(), true),
        read: wrap(access.read, |base| base.collections.read.as_ref(), true),
        read_versions: access.read_versions.and_then(|own| {
            let base: BaseRule = |base| base.collections.read_versions.as_ref();
            with_base(slug, own, base, true)
        }),
        unlock: wrap(access.unlock, |base| base.collections.unlock.as_ref(), true),
        update: wrap(access.update, |base| base.collections.update.as_ref(), true),
        validate: wrap(
            validate,
            |base| {
                let base = &base.collections;
                base.validate.as_ref().or(base.update.as_ref())
            },
            true,
        ),
    }
}

pub fn global_access(slug: &str, access: GlobalAccess) -> GlobalAccess {
    let wrap = |own: Option<Rule>, base: BaseRule| {
        with_base(slug, own.unwrap_or_else(admin_users), base, true)
    };
    let validate = access.validate.or_else(|| access.update.clone());
    GlobalAccess {
        read: wrap(access.read, |base| base.globals.read.as_ref()),
        read_versions: access.read_versions.and_then(|own| {
            let base: BaseRule = |base| base.globals.read_versions.as_ref();
            with_base(slug, own, base, true)
        }),
        update: wrap(access.update, |base| base.globals.update.as_ref()),
        validate: wrap(validate, |base| {
            let base = &base.globals;
            base.validate.as_ref().or(base.update.as_ref())
        }),
    }
}

fn on_versions(filter: Where, is_global: bool) -> Where {
    let nested = |filters: Vec<Where>| {
        let filters = filters.into_iter();
        filters
            .map(|filter| on_versions(filter, is_global))
            .collect()
    };
    let clauses = filter.0.into_iter().map(|clause| match clause {
        Clause::And(filters) => Clause::And(nested(filters)),
        Clause::Or(filters) => Clause::Or(nested(filters)),
        Clause::Field(condition) if condition.path == "id" && is_global => {
            let is_missing = vec![(Operator::Exists, false.into())];
            Clause::Field(Condition::new("id", is_missing))
        }
        Clause::Field(mut condition) => {
            condition.path = match &*condition.path {
                "id" => "parent".into(),
                path => format!("version.{path}"),
            };
            Clause::Field(condition)
        }
        Clause::Invalid(path) => Clause::Invalid(format!("version.{path}")),
    });
    Where(clauses.collect())
}

async fn inherited(args: AccessArgs, read: Option<Rule>, is_global: bool) -> Result<Access> {
    Ok(match execute_access(read.as_ref(), args, true).await? {
        Access::Where(filter) => on_versions(filter, is_global).into(),
        access => access,
    })
}

pub async fn read_collection_versions(
    collection: &SanitizedCollection,
    args: AccessArgs,
) -> Result<Access> {
    let parent = args.id.clone();
    read_collection_version(collection, args, parent).await
}

pub async fn read_collection_version(
    collection: &SanitizedCollection,
    args: AccessArgs,
    parent: Option<Id>,
) -> Result<Access> {
    let access = &collection.access;
    if let Some(own) = &access.read_versions {
        return own.call(args).await;
    }
    let base: BaseRule = |base| base.collections.read_versions.as_ref();
    let read = access.read.clone();
    let own = |args| inherited(AccessArgs { id: parent, ..args }, read, false);
    combined(args, base, true, own).await
}

pub async fn read_global_versions(
    global: &SanitizedGlobal,
    mut args: AccessArgs,
) -> Result<Access> {
    let access = &global.access;
    if let Some(own) = &access.read_versions {
        return own.call(args).await;
    }
    args.id = None;
    let base: BaseRule = |base| base.globals.read_versions.as_ref();
    let read = access.read.clone();
    combined(args, base, true, |args| inherited(args, read, true)).await
}

pub async fn can_access_admin(req: &Req) -> Result<()> {
    let admin = req.cms.config.admin.user.as_deref();
    let is_allowed = match &req.user {
        Some(user) => {
            let slug = user.collection();
            let collection = req.cms.config.collection(slug);
            match collection.and_then(|collection| collection.access.admin.as_ref()) {
                Some(access) => {
                    let args = AdminAccessArgs {
                        req: req.clone(),
                        slug: slug.into(),
                    };
                    access.call(args).await?
                }
                None => admin == Some(slug),
            }
        }
        None => {
            let collection = req.cms.collection(admin.unwrap_or_default())?;
            let filter = without_trash(collection, Where::default());
            let find = FindOne::new(collection.slug.as_str()).filter(filter);
            req.cms.db.find_one(&context(req), find).await?.is_none()
        }
    };
    if is_allowed {
        Ok(())
    } else {
        Err(Error::unauthorized(&req.i18n))
    }
}
