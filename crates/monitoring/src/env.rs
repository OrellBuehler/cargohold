use std::env;

pub(crate) fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

pub(crate) fn is_exported(signal: &str, problems: &mut Vec<String>) -> bool {
    if var("OTEL_SDK_DISABLED").is_some_and(|value| value.eq_ignore_ascii_case("true")) {
        return false;
    }
    let name = format!("OTEL_{signal}_EXPORTER");
    match var(&name).as_deref() {
        Some("otlp") => true,
        Some("none") => false,
        Some(other) => {
            problems.push(format!(
                "{name}={other} is not supported, only otlp and none"
            ));
            false
        }
        None => var("OTEL_EXPORTER_OTLP_ENDPOINT")
            .or_else(|| var(&format!("OTEL_EXPORTER_OTLP_{signal}_ENDPOINT")))
            .is_some(),
    }
}
