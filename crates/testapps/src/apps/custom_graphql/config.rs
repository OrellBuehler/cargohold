use cargohold::{
    Config, GraphqlConfig, GraphqlOperation, GraphqlOperationArgs, Result, TransactionId,
    TypescriptConfig, Value, json,
};

async fn resolve_transaction_id(args: GraphqlOperationArgs) -> Result<Value> {
    let transaction = args
        .req
        .transaction(|req| async move { Ok(req.transaction.clone()) })
        .await?;
    Ok(json!(transaction.as_ref().map(TransactionId::as_str)))
}

fn transaction_id(name: &str) -> GraphqlOperation {
    GraphqlOperation::new(name, "String").resolve(resolve_transaction_id)
}

pub fn config(config: Config) -> Config {
    config
        .graphql(
            GraphqlConfig::new()
                .mutations([
                    transaction_id("MutateTransactionID1"),
                    transaction_id("MutateTransactionID2"),
                ])
                .queries([
                    GraphqlOperation::new("foo", "JSON").resolve(|_| json!("json test")),
                    transaction_id("TransactionID1"),
                    transaction_id("TransactionID2"),
                ]),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
