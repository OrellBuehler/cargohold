use crate::{Access, AccessArgs, Error, Function, Result};

pub async fn execute_access(
    access: Option<&Function<AccessArgs, Access>>,
    args: AccessArgs,
    disable_errors: bool,
) -> Result<Access> {
    let i18n = args.req.i18n.clone();
    let result = match access {
        Some(access) => access.call(args).await?,
        None if args.user().is_some() => Access::Allow,
        None => Access::Deny,
    };
    if matches!(result, Access::Deny) && !disable_errors {
        return Err(Error::forbidden(&i18n));
    }
    Ok(result)
}
