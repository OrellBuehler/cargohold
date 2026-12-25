use std::io::Read;

use cargohold_contracts::{Error, Result, SanitizedConfig};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut data = String::new();
    std::io::stdin().read_to_string(&mut data)?;
    let (config, db): (SanitizedConfig, _) =
        cargohold_app::sanitize(serde_json::from_str(&data)?).await?;
    match cargohold_graphql::print_schema(&config, db.default_id_type(), db.allow_id_on_create()) {
        Ok(schema) => print!("{schema}"),
        Err(error) => return Err(Error::internal(error.message.clone())),
    }
    Ok(())
}
