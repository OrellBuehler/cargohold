use cargohold::{Count, FieldHookArgs, FieldOperation, LocalApi, Result, Value, js::Js};

pub async fn count_orders(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.operation == Some(FieldOperation::Create) && !args.value.is_truthy() {
        let source = args
            .req
            .cms
            .count(Count::new("orders").req(&args.req))
            .await?;
        return Ok(Some(Value::from(format!(
            "A-{}",
            ((source.total_docs as f64) + 1.0)
                .to_text()
                .pad_start(6, "0")
                .to_text()
        ))));
    }
    Ok(args.value)
}
