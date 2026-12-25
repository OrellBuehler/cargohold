use cargohold::{
    BeforeOperationArgs, Block, Error, Field, FieldHookArgs, FieldHookOutput, OperationArgs,
    Result, Value, js::Js, rich_text, text,
};

pub fn default_value_field() -> Field {
    text("defaultValue")
        .default_value("default value from database")
        .into()
}

// Not ported yet: rich_text: editor (lexicalEditor), database/getConfig.ts:46
pub fn block_first() -> Block {
    Block::new("block-first")
        .field(text("text"))
        .field(rich_text("richText"))
}

pub fn throw_after_change_after_change(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.value.is_truthy() {
        return Err(Error::internal("throw after change").with_name("Error"));
    }
    Ok(None)
}

// Not ported yet: database/getConfig.ts:549
//
// ({ args, operation, req }) => {
//   if (operation === 'update') {
//     const defaultIDType = req.payload.db.defaultIDType
//
//     if (defaultIDType === 'number' && typeof args.id === 'string') {
//       throw new Error('ID was not sanitized to a number properly')
//     }
//   }
//
//   return args
// }
pub fn posts_before_operation(_: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("database/getConfig.ts:549"))
}

// Not ported yet: database/getConfig.ts:812
//
// ({ tableName }) => `${tableName}_customSelect`
pub fn select_db_name(args: Option<String>) -> String {
    args.unwrap_or_default()
}

// Not ported yet: database/getConfig.ts:1044
//
// ({ operation, value }) => {
//   if (operation === 'create') {
//     return randomUUID()
//   }
//   return value
// }
pub fn id_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("database/getConfig.ts:1044"))
}
