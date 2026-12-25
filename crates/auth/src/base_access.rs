use cargohold_contracts::{
    Access, AccessArgs, AdminAccessArgs, BaseAccess, CollectionAccess, Error, Function,
    GlobalAccess, Req, Result, Where, db::FindOne,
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

async fn combined(
    mut args: AccessArgs,
    slug: String,
    own: Rule,
    base: BaseRule,
    may_filter: bool,
) -> Result<Access> {
    args.slug = slug;
    let Some(base) = base(&args.req.cms.config.base_access).cloned() else {
        return own.call(args).await;
    };
    let base = base.call(args.clone()).await?;
    if base.is_denied() {
        return Ok(base);
    }
    if !may_filter && matches!(base, Access::Where(_)) {
        let message = "baseAccess must return a boolean for collection create operations.";
        return Err(Error::internal(message));
    }
    Ok(match (base, own.call(args).await?) {
        (Access::Where(base), Access::Where(own)) => base.and(own).into(),
        (base, Access::Allow) => base,
        (_, own) => own,
    })
}

fn with_base(slug: &str, own: Rule, base: BaseRule, may_filter: bool) -> Option<Rule> {
    let slug = slug.to_owned();
    Some(Function::new(move |args: AccessArgs| {
        combined(args, slug.clone(), own.clone(), base, may_filter)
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
