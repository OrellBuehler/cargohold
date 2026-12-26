use cargohold_contracts::{
    Access, AccessArgs, Error, FieldAccess, FieldAccessArgs, Function, IntoFunction, Result, Where,
};

use crate::options::options;

pub type AccessFunction = Function<AccessArgs, Access>;
pub type FieldAccessFunction = Function<FieldAccessArgs, bool>;

options! {
    pub struct EcommerceAccess {
        admin_only_field_access: async fn(FieldAccessArgs) -> bool,
        admin_or_published_status: async fn(AccessArgs) -> Access,
        customer_only_field_access: async fn(FieldAccessArgs) -> bool,
        is_admin: async fn(AccessArgs) -> Access,
        is_authenticated: async fn(AccessArgs) -> Access,
        is_customer: async fn(FieldAccessArgs) -> bool,
        is_document_owner: async fn(AccessArgs) -> Access,
        public_access: async fn(AccessArgs) -> Access,
    }
}

impl EcommerceAccess {
    pub(super) fn check(&self) -> Result<()> {
        let required = [
            (
                "admin_only_field_access",
                self.admin_only_field_access.is_some(),
            ),
            (
                "admin_or_published_status",
                self.admin_or_published_status.is_some(),
            ),
            ("is_admin", self.is_admin.is_some()),
            ("is_document_owner", self.is_document_owner.is_some()),
        ];
        match required.into_iter().find(|(_, is_set)| !is_set) {
            None => Ok(()),
            Some((name, _)) => Err(Error::configuration(
                "InvalidConfiguration",
                format!("The ecommerce plugin needs the access function `{name}`."),
            )),
        }
    }

    pub(super) fn admin(&self) -> AccessFunction {
        or_deny(&self.is_admin)
    }

    pub(super) fn admin_or_owner(&self) -> AccessFunction {
        access_or([self.admin(), self.owner()])
    }

    pub(super) fn admin_or_published(&self) -> AccessFunction {
        or_deny(&self.admin_or_published_status)
    }

    pub(super) fn authenticated(&self) -> AccessFunction {
        let default = || Function::new(|args: AccessArgs| args.req.user.is_some());
        self.is_authenticated.clone().unwrap_or_else(default)
    }

    pub(super) fn customer(&self) -> Option<FieldAccessFunction> {
        let functions = [&self.is_customer, &self.customer_only_field_access];
        functions.into_iter().flatten().next().cloned()
    }

    pub(super) fn owner(&self) -> AccessFunction {
        or_deny(&self.is_document_owner)
    }

    pub(super) fn public(&self) -> AccessFunction {
        let default = || Function::new(|_| true);
        self.public_access.clone().unwrap_or_else(default)
    }

    pub(super) fn admin_only_field(&self) -> FieldAccess {
        let own = self.admin_only_field_access.clone();
        let access = Some(own.unwrap_or_else(|| Function::new(|_| false)));
        FieldAccess {
            create: access.clone(),
            read: access.clone(),
            update: access,
            validate: None,
        }
    }
}

fn or_deny(function: &Option<AccessFunction>) -> AccessFunction {
    let deny = || Function::new(|_| false);
    function.clone().unwrap_or_else(deny)
}

pub fn access_or(functions: impl IntoIterator<Item = AccessFunction>) -> AccessFunction {
    joined(functions, true)
}

pub fn access_and(functions: impl IntoIterator<Item = AccessFunction>) -> AccessFunction {
    joined(functions, false)
}

fn joined(functions: impl IntoIterator<Item = AccessFunction>, is_or: bool) -> AccessFunction {
    let functions: Vec<_> = functions.into_iter().collect();
    Function::new(move |args: AccessArgs| {
        let functions = functions.clone();
        async move {
            let mut filters = Vec::new();
            for function in functions {
                match function.call(args.clone()).await? {
                    Access::Allow if is_or => return Ok(Access::Allow),
                    Access::Deny if !is_or => return Ok(Access::Deny),
                    Access::Where(filter) => filters.push(filter),
                    Access::Allow | Access::Deny => {}
                }
            }
            if filters.is_empty() {
                return Ok((!is_or).into());
            }
            filters.retain(|filter| !filter.is_empty());
            Ok::<_, Error>(Access::Where(match (filters.is_empty(), is_or) {
                (true, _) => Where::default(),
                (false, true) => Where::any_of(filters),
                (false, false) => Where::all_of(filters),
            }))
        }
    })
}

pub fn conditional<M, N>(
    condition: impl Fn(&AccessArgs) -> bool + Send + Sync + 'static,
    access: impl IntoFunction<AccessArgs, Access, M>,
    fallback: impl IntoFunction<AccessArgs, Access, N>,
) -> AccessFunction {
    let (access, fallback) = (access.into_function(), fallback.into_function());
    Function::new(move |args: AccessArgs| match condition(&args) {
        true => access.call(args),
        false => fallback.call(args),
    })
}
