use cargohold::{
    Value,
    js::{Js, pattern},
};

pub fn escape(value: Option<&Value>) -> String {
    if value.is_null() || value.is_undefined() {
        return "".into();
    }
    let text = value.to_text();
    if pattern!(r#"[",\n]"#).test(&text) {
        format!(
            "\"{}\"",
            text.replaced(pattern!(r#"""#, "g"), "\"\"").to_text()
        )
    } else {
        text.to_string()
    }
}
