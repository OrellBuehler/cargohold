use cargohold_contracts::{Document, Value};
use cargohold_js::{Js, Pattern};

const LONGEST_URI: usize = 1_000_000;

enum Part {
    Text(String),
    Expression {
        operator: Option<char>,
        names: Vec<String>,
        is_exploded: bool,
    },
}

pub(super) struct UriTemplate(Vec<Part>);

pub(super) fn is_template(uri: &str) -> bool {
    let mut rest = uri;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((inside, after)) = after.split_once('}') else {
            return false;
        };
        if !inside.is_empty() && !inside.contains(char::is_whitespace) {
            return true;
        }
        rest = after;
    }
    false
}

impl UriTemplate {
    pub fn new(template: &str) -> Self {
        let mut parts = Vec::new();
        let mut rest = template;
        while let Some((text, after)) = rest.split_once('{') {
            let Some((expression, after)) = after.split_once('}') else {
                break;
            };
            if !text.is_empty() {
                parts.push(Part::Text(text.into()));
            }
            let operator = expression.chars().next();
            let operator = operator.filter(|first| "+#./?&".contains(*first));
            let names = expression.strip_prefix(|first| Some(first) == operator);
            let names = names.unwrap_or(expression);
            parts.push(Part::Expression {
                operator,
                names: names
                    .split(',')
                    .map(|name| name.trim().replace('*', ""))
                    .filter(|name| !name.is_empty())
                    .collect(),
                is_exploded: expression.contains('*'),
            });
            rest = after;
        }
        if !rest.is_empty() {
            parts.push(Part::Text(rest.into()));
        }
        Self(parts)
    }

    pub fn matches(&self, uri: &str) -> Option<Document> {
        if uri.len() > LONGEST_URI {
            return None;
        }
        let mut pattern = String::from("^");
        let mut names_in_uri: Vec<(&str, bool)> = Vec::new();
        for part in &self.0 {
            match part {
                Part::Text(text) => pattern += &escaped(text),
                Part::Expression {
                    operator: Some(operator @ ('?' | '&')),
                    names,
                    is_exploded,
                } => {
                    for (index, name) in names.iter().enumerate() {
                        let start = if index == 0 { *operator } else { '&' };
                        pattern += &format!("\\{start}{}=([^&]+)", escaped(name));
                        names_in_uri.push((name, *is_exploded));
                    }
                }
                Part::Expression {
                    operator,
                    names,
                    is_exploded,
                } => {
                    pattern += match (operator, is_exploded) {
                        (Some('+' | '#'), _) => "(.+)",
                        (Some('.'), _) => "\\.([^/,]+)",
                        (Some('/'), true) => "/([^/,]+(?:,[^/,]+)*)",
                        (Some('/'), false) => "/([^/,]+)",
                        (_, true) => "([^/,]+(?:,[^/,]+)*)",
                        (_, false) => "([^/,]+)",
                    };
                    let name = names.first().map_or("", String::as_str);
                    names_in_uri.push((name, *is_exploded));
                }
            }
        }
        pattern.push('$');
        let pattern = Pattern::new(&pattern, "").ok()?;
        let matched = Js::found(uri, &pattern)?;
        let matched = matched.as_array()?;
        let values = names_in_uri
            .iter()
            .enumerate()
            .map(|(index, (name, is_list))| {
                let value = matched
                    .get(index + 1)
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let value = match value.contains(',') && *is_list {
                    true => value.split(',').collect(),
                    false => value.into(),
                };
                ((*name).to_owned(), value)
            });
        Some(values.collect())
    }
}

fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for letter in text.chars() {
        if ".*+?^${}()|[]\\".contains(letter) {
            escaped.push('\\');
        }
        escaped.push(letter);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn templates_find_the_values_of_an_address() {
        let read = |template: &str, uri: &str| UriTemplate::new(template).matches(uri);
        let id = || Some(document! { "id": "5" });
        assert_eq!(read("data://app/{id}", "data://app/5"), id());
        assert_eq!(read("data://app/{id}", "data://app/5/6"), None);
        assert_eq!(read("data://app{/id}", "data://app/5"), id());
        assert_eq!(read("data://app{?id}", "data://app?id=5"), id());
        assert_eq!(
            read("data://app/{+path}", "data://app/a/b"),
            Some(document! { "path": "a/b" })
        );
        assert_eq!(
            read("data://app/{list*}", "data://app/a,b"),
            Some(document! { "list": ["a", "b"] })
        );
        assert!(is_template("data://app/{id}") && !is_template("data://app/{ }"));
    }
}
