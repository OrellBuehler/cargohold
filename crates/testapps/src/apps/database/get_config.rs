use cargohold::{
    BeforeOperationArgs, Block, Error, Field, FieldHookArgs, FieldOperation, OperationArgs, Result,
    Value,
    js::{Js, random_uuid},
    rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

pub fn default_value_field() -> Field {
    text("defaultValue")
        .default_value("default value from database")
        .into()
}

fn caption() -> Block {
    Block::new("caption").field(text("text"))
}

fn column() -> Block {
    Block::new("column")
        .field(rich_text("content").editor(lexical().feature(blocks_feature().block(caption()))))
}

fn section() -> Block {
    Block::new("section")
        .field(rich_text("content").editor(lexical().feature(blocks_feature().block(column()))))
}

pub fn block_first() -> Block {
    Block::new("block-first")
        .field(text("text"))
        .field(rich_text("richText").editor(lexical().feature(blocks_feature().block(section()))))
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

pub fn id_before_change(args: FieldHookArgs) -> Option<Value> {
    if args.operation == Some(FieldOperation::Create) {
        return Some(Value::from(random_uuid()));
    }
    args.value
}
