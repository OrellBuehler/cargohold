use std::sync::Arc;

use cargohold_contracts::{
    AfterOperationArgs, BeforeOperationArgs, EntityConfig, Error, Hook, HookOperation,
    OperationArgs, OperationResult, Req, Result, SanitizedCollection, SanitizedGlobal,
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
    let entity = || EntityConfig::Collection(collection.clone());
    let operation = operation.before_operation_name();
    change_args(req, hooks, entity, operation, override_access, args).await
}

pub async fn before_global_operation<T>(
    req: &Req,
    global: &Arc<SanitizedGlobal>,
    operation: HookOperation,
    override_access: bool,
    args: T,
) -> Result<T>
where
    T: Into<OperationArgs> + TryFrom<OperationArgs, Error = Error>,
{
    let hooks = &global.hooks.before_operation;
    let entity = || EntityConfig::Global(global.clone());
    change_args(req, hooks, entity, operation, override_access, args).await
}

async fn change_args<T>(
    req: &Req,
    hooks: &[Hook<BeforeOperationArgs, Option<OperationArgs>>],
    entity: impl Fn() -> EntityConfig,
    operation: HookOperation,
    override_access: bool,
    args: T,
) -> Result<T>
where
    T: Into<OperationArgs> + TryFrom<OperationArgs, Error = Error>,
{
    if hooks.is_empty() {
        return Ok(args);
    }
    run_hooks(hooks, args.into(), |args| BeforeOperationArgs {
        req: with_file(req, &args),
        args,
        operation,
        entity: entity(),
        override_access,
    })
    .await?
    .try_into()
}

fn with_file(req: &Req, args: &OperationArgs) -> Req {
    let file = match args {
        OperationArgs::Create(args) => &args.file,
        OperationArgs::Update(args) => &args.file,
        OperationArgs::UpdateById(args) => &args.file,
        _ => return req.clone(),
    };
    match (file, &req.file) {
        (None, None) => req.clone(),
        _ => req.with(|parts| parts.file = file.clone().map(Arc::new)),
    }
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
