use cargohold::{
    BeforeOperationArgs, Block, Error, Field, FieldHookArgs, FieldOperation, Id, OperationArgs,
    Result, Value,
    db::IdType,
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
        return Some(Value::from(random_uuid()));
    }
    args.value
}
