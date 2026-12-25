use std::hash::{BuildHasher, Hasher, RandomState};

use cargohold::{
    BeforeOperationArgs, Block, Error, Field, FieldHookArgs, FieldOperation, Id, OperationArgs,
    Result, Value, db::IdType, js::Js, rich_text, text,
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

pub fn posts_before_operation(args: BeforeOperationArgs) -> Result<()> {
    let uses_numbers = args.req.cms.db.default_id_type() == IdType::Number;
    match &args.args {
        OperationArgs::UpdateById(update) if uses_numbers && matches!(update.id, Id::Text(_)) => {
            Err(Error::internal("ID was not sanitized to a number properly"))
        }
        _ => Ok(()),
    }
}

pub fn select_db_name(args: Option<String>) -> String {
    format!("{}_customSelect", args.unwrap_or_default())
}

pub fn id_before_change(args: FieldHookArgs) -> Option<Value> {
    if args.operation == Some(FieldOperation::Create) {
        return Some(uuid().into());
    }
    args.value
}

fn uuid() -> String {
    let random = || RandomState::new().build_hasher().finish();
    let (high, low) = (random(), random());
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        high >> 32,
        (high >> 16) & 0xffff,
        high & 0xfff,
        low >> 52,
        low & 0xffff_ffff_ffff
    )
}
