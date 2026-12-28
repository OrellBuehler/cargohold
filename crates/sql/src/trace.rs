use tracing::Span;

pub fn statement_span(system: &'static str, text: &str) -> Span {
    cargohold_contracts::statement_span(system, Some(text), || summary(text))
}

fn summary(text: &str) -> (String, Option<&str>) {
    let mut words = words(text);
    let operation = words.next().unwrap_or_default().to_ascii_uppercase();
    let table = match operation.as_str() {
        "SELECT" | "DELETE" => words
            .skip_while(|word| !word.eq_ignore_ascii_case("from"))
            .nth(1)
            .filter(|word| *word != "as"),
        "INSERT" => words.nth(1),
        "UPDATE" => words.next(),
        _ => None,
    };
    (operation, table)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    let mut depth = 0_usize;
    std::iter::from_fn(move || {
        loop {
            let first = rest.chars().next()?;
            let quote = matches!(first, '"' | '\'').then_some(first);
            let start = &rest[first.len_utf8()..];
            let (word, after) = match quote {
                Some(quote) => start.split_once(quote)?,
                None if first.is_ascii_alphabetic() => {
                    let is_end = |letter: char| !letter.is_ascii_alphanumeric() && letter != '_';
                    rest.split_at(rest.find(is_end).unwrap_or(rest.len()))
                }
                None => {
                    match first {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    rest = start;
                    continue;
                }
            };
            rest = after;
            if depth == 0 && quote != Some('\'') {
                return Some(word);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_are_named_after_their_table() {
        for (text, operation, table) in [
            (
                "select json_build_array(\"doc\".\"id\", (select 1 from \"posts_rels\")) \
                 from \"posts\" as doc where a = ')'",
                "SELECT",
                Some("posts"),
            ),
            ("select count(*) from posts", "SELECT", Some("posts")),
            ("insert into \"users\" (\"id\")", "INSERT", Some("users")),
            ("update \"users\" set a = 1", "UPDATE", Some("users")),
            ("delete from \"users\"", "DELETE", Some("users")),
            ("select 'from' \"x", "SELECT", None),
            ("SELECT * FROM (select 1) as rows", "SELECT", None),
            ("commit", "COMMIT", None),
            ("", "", None),
        ] {
            assert_eq!(summary(text), (operation.into(), table), "{text}");
        }
    }
}
