use std::env;

use cargohold::{
    Error, Result, Value,
    js::{Js, log, run},
    json,
};

pub fn require_env(name: Option<&Value>, fallback: Option<&Value>) -> Result<Option<Value>> {
    let value = env::var(name.to_text())
        .ok()
        .truthy_or(if env::var("STRICT").ok().is_truthy() {
            None
        } else {
            fallback.cloned()
        });
    if !value.is_truthy() {
        return Err(Error::internal(format!("{} is not set", name.to_text())).with_name("Error"));
    }
    Ok(value)
}

fn fail(name: Option<&Value>) -> Result<()> {
    Err(Error::internal(format!("{} is missing", name.to_text())).with_name("Error"))
}

pub fn check_settings() -> Result<()> {
    run(|| -> Result<_> {
        if env::var("STRICT").ok().is_truthy() {
            Ok(match env::var("MAIL_KEY").ok().to_json() {
                value if !value.is_nullish() => value,
                _ => {
                    fail(Some(&Value::from("MAIL_KEY")))?;
                    None::<Value>
                }
            })
        } else {
            Ok(Some(Value::from("none")))
        }
    })?;
    for name in json!(["ORIGINS", "SERVER_URL"]).each().iter() {
        if env::var("STRICT").ok().is_truthy() && !env::var(name.to_text()).ok().is_truthy() {
            return Err(
                Error::internal(format!("{} is missing", name.to_text())).with_name("Error")
            );
        }
    }
    if env::var("STRICT").ok().is("maybe") {
        log::error("STRICT is on or off");
        std::process::exit(1);
    }
    Ok(())
}
