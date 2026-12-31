use cargohold::{
    BoxFuture, Error, Result, Value,
    js::{Append, Assign, Js, Prop, add, run, run_async, sleep},
    json,
};

pub fn group_by(
    items: Option<&Value>,
    key: impl Fn(Option<&Value>) -> Option<Value>,
) -> Option<Value> {
    run(|| {
        let mut groups: Option<Value> = Some(json!({}));
        for item in items.list().into_iter().flatten() {
            groups = run(|| {
                let own = key(Some(item));
                let value = groups.prop(&own.to_text()).defined_or(json!([]));
                groups.assign(&own.to_text(), value);
                groups.append_at(&[&own.to_text()], item);
                groups
            });
        }
        groups
    })
}

pub fn chunk(items: Option<&Value>, size: Option<&Value>) -> Option<Value> {
    let mut chunks: Option<Value> = Some(json!([]));
    let mut index: Option<Value> = Some(json!(0));
    while index.is_below(items.length()) {
        chunks.append(items.slice(&index, add(&index, size)));
        index = Some(add(&index, size));
    }
    chunks
}

pub async fn retry<'f>(
    work: impl Fn() -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
    attempts: Option<&Value>,
    delay: Option<&Value>,
) -> Result<Option<Value>> {
    let attempts = attempts.given_or(3);
    let delay = delay.given_or(200);
    let mut last_error: Option<Error> = None;
    for attempt in 1..=attempts.to_number().floor() as i64 {
        match run_async(async { work().await }).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                last_error = Some(error);
                if (attempt as f64) < attempts.to_number() {
                    sleep(delay.to_number() * f64::powf(2.0, (attempt as f64) - 1.0)).await;
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| Error::internal("undefined")))
}
