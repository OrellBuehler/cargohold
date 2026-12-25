mod endpoint;
mod error;
mod execute;
mod language;
mod playground;
mod resolve;
mod schema;
#[cfg(test)]
mod tests;
mod text;
mod validate;
mod values;

pub use endpoint::endpoints;

use cargohold_contracts::{IdType, Result, SanitizedConfig};

pub fn print_schema(
    config: &SanitizedConfig,
    default_id_type: IdType,
    allow_id_on_create: bool,
) -> Result<String> {
    let schema = schema::Schema::from_config(config, default_id_type, allow_id_on_create)
        .map_err(|error| cargohold_contracts::Error::internal(error.message))?;
    Ok(schema.print())
}
