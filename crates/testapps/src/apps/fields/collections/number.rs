use cargohold::{
    Block, Collection, CollectionAdmin, Error, Result, ValidateArgs, Validity, array, blocks,
    number,
};

pub fn number_fields() -> Collection {
    Collection::new("number-fields")
        .admin(CollectionAdmin::new().use_as_title("number"))
        .field(number("number"))
        .field(number("min").min(10))
        .field(number("max").max(10))
        .field(number("positiveNumber").min(0))
        .field(number("negativeNumber").max(0))
        .field(number("decimalMin").min(0.5))
        .field(number("decimalMax").max(0.5))
        .field(number("defaultNumber").default_value(5))
        .field(number("hasMany").has_many(true).min(5).max(100))
        .field(
            number("validatesHasMany")
                .has_many(true)
                .validate(validates_has_many_validate),
        )
        .field(number("localizedHasMany").has_many(true).localized())
        .field(number("withMinRows").has_many(true).min_rows(2))
        .field(array("array").field(number("numbers").has_many(true)))
        .field(blocks("blocks").block(block_with_number()))
        .versions(false)
}

// Not ported yet: fields/collections/Number/index.ts:63
//
// (value) => {
//   if (value && !Array.isArray(value)) {
//     return 'value should be an array'
//   }
//   return true
// }
fn validates_has_many_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "fields/collections/Number/index.ts:63",
    ))
}

fn block_with_number() -> Block {
    Block::new("blockWithNumber").field(number("numbers").has_many(true))
}
