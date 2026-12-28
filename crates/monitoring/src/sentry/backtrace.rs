use serde_json::{Value, json};

const HOOK: [&str; 2] = ["cargohold_monitoring::panics", "std::panicking"];
const FOREIGN: [&str; 6] = ["alloc::", "core::", "hyper", "std::", "tokio::", "tracing"];

struct Frame<'a> {
    function: &'a str,
    place: Option<&'a str>,
}

fn parse(text: &str) -> Vec<Frame<'_>> {
    let mut frames: Vec<Frame<'_>> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(place) = line.strip_prefix("at ") {
            if let Some(frame) = frames.last_mut() {
                frame.place = Some(place);
            }
        } else if let Some((number, function)) = line.split_once(": ")
            && number.parse::<usize>().is_ok()
        {
            frames.push(Frame {
                function,
                place: None,
            });
        }
    }
    frames
}

fn is_hook(function: &str) -> bool {
    HOOK.iter().any(|name| function.contains(name)) || function.starts_with("std::backtrace")
}

impl Frame<'_> {
    fn to_json(&self) -> Value {
        let function = self.function.trim_start_matches('<');
        let mut parts = self.place.unwrap_or_default().rsplitn(3, ':');
        let column = parts.next().and_then(|part| part.parse::<u32>().ok());
        let line = parts.next().and_then(|part| part.parse::<u32>().ok());
        let file = parts.next();
        let is_foreign = !function.contains("::")
            || FOREIGN.iter().any(|name| function.starts_with(name))
            || file.is_some_and(|file| file.contains("/rustc/") || file.contains("/registry/"));
        json!({
            "colno": column,
            "filename": file,
            "function": self.function,
            "in_app": !is_foreign,
            "lineno": line,
        })
    }
}

pub(crate) fn frames(text: &str) -> Vec<Value> {
    let frames = parse(text);
    let last_of_hook = frames.iter().rposition(|frame| is_hook(frame.function));
    let start = last_of_hook.map_or(0, |index| index + 1);
    frames[start..].iter().rev().map(Frame::to_json).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_start_with_the_oldest_and_leave_out_the_hook() {
        let text = "   0: std::backtrace::Backtrace::force_capture
             at /rustc/abc/library/std/src/backtrace.rs:312:9
   1: cargohold_monitoring::panics::report::{{closure}}
             at ./crates/monitoring/src/panics.rs:12:20
   2: std::panicking::panic_with_hook
   3: core::panicking::panic_fmt
   4: website::hooks::publish
             at ./src/hooks.rs:7:5
   5: tokio::runtime::task::core::poll";
        let frames = frames(text);
        let functions: Vec<_> = frames.iter().map(|frame| &frame["function"]).collect();
        assert_eq!(
            functions,
            [
                "tokio::runtime::task::core::poll",
                "website::hooks::publish",
                "core::panicking::panic_fmt",
            ]
        );
        let expected = json!({
            "colno": 5,
            "filename": "./src/hooks.rs",
            "function": "website::hooks::publish",
            "in_app": true,
            "lineno": 7,
        });
        assert_eq!(frames[1], expected);
        assert_eq!(frames[0]["in_app"], false);
    }
}
