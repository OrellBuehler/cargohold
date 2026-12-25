use std::sync::Arc;

use cargohold_contracts::{
    AfterOperationArgs, BeforeOperationArgs, EntityConfig, Error, Hook, HookOperation,
    OperationArgs, OperationResult, Req, Result, SanitizedCollection,
};

pub async fn run_hooks<A, T: Clone>(
    hooks: &[Hook<A, Option<T>>],
    mut value: T,
    args: impl Fn(T) -> A,
) -> Result<T> {
    for hook in hooks {
        if let Some(changed) = hook.call(args(value.clone())).await? {
            value = changed;
        }
    }
    Ok(value)
}

pub async fn before_operation<T>(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    operation: HookOperation,
    override_access: bool,
    args: T,
) -> Result<T>
where
    T: Into<OperationArgs> + TryFrom<OperationArgs, Error = Error>,
{
    let hooks = &collection.hooks.before_operation;
    if hooks.is_empty() {
        return Ok(args);
    }
    run_hooks(hooks, args.into(), |args| BeforeOperationArgs {
        args,
        operation: operation.before_operation_name(),
        entity: EntityConfig::Collection(collection.clone()),
        override_access,
        req: req.clone(),
    })
    .await?
    .try_into()
}

pub async fn after_operation<T>(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    operation: HookOperation,
    override_access: bool,
    args: &OperationArgs,
    result: T,
) -> Result<T>
where
    T: Into<OperationResult> + TryFrom<OperationResult, Error = Error>,
{
    let hooks = &collection.hooks.after_operation;
    if hooks.is_empty() {
        return Ok(result);
    }
    run_hooks(hooks, result.into(), |result| AfterOperationArgs {
        args: args.clone(),
        result,
        operation,
        collection: collection.clone(),
        override_access,
        req: req.clone(),
    })
    .await?
    .try_into()
}
