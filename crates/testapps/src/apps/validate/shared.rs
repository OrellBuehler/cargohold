use cargohold::{Error, Result, ValidateArgs, Validity};

// Not ported yet: validate/shared.ts:40
//
// (
//   _value,
//   { operation, previousValue, req },
// ) => {
//   if (
//     operation === 'validate' &&
//     req.context.requireAfterReadPreviousValue === true &&
//     previousValue !== 'after-read:stored'
//   ) {
//     return 'Validation must use the after-read previous value'
//   }
//
//   return true
// }
pub fn validate_after_read_previous_value(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/shared.ts:40"))
}
