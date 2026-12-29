use super::is_whole;

pub fn end_of(code: &str, at: usize) -> usize {
    let rest = &code[at..];
    let is_name = code[..at].ends_with(|letter: char| letter.is_alphanumeric() || letter == '_');
    if !is_name && let Some(text) = rest.strip_prefix("r#\"") {
        return at + 3 + text.find("\"#").map_or(text.len(), |end| end + 2);
    }
    if !is_name && let Some(text) = rest.strip_prefix("r\"") {
        return at + 2 + text.find('"').map_or(text.len(), |end| end + 1);
    }
    let mut letters = rest.char_indices();
    let Some((_, first)) = letters.next() else {
        return code.len();
    };
    match first {
        '"' => {
            while let Some((end, letter)) = letters.next() {
                match letter {
                    '\\' => {
                        letters.next();
                    }
                    '"' => return at + end + 1,
                    _ => {}
                }
            }
            code.len()
        }
        '\'' => {
            let is_letter = rest[1..].starts_with('\\') || rest.chars().nth(2) == Some('\'');
            match is_letter {
                true => at + 2 + rest[2..].find('\'').map_or(1, |end| end + 1),
                false => at + 1,
            }
        }
        '(' | '[' | '{' => {
            let mut at = at + 1;
            while at < code.len() && !code[at..].starts_with([')', ']', '}']) {
                at = end_of(code, at);
            }
            (at + 1).min(code.len())
        }
        letter => at + letter.len_utf8(),
    }
}

pub fn or_exit(code: &str) -> String {
    let inner = code
        .strip_prefix("Ok(")
        .and_then(|code| code.strip_suffix(')'))
        .filter(|inner| is_whole(inner))
        .filter(|inner| !["run(", "return "].iter().any(|own| inner.contains(own)));
    let Some(inner) = inner else {
        return match find(code, |rest| {
            rest.starts_with("Ok(") || rest.starts_with('{')
        }) {
            Some(_) => format!("run(|| -> Result<_> {{\n{code}\n}}).or_exit()"),
            None => format!("{code}.or_exit()"),
        };
    };
    let mut text = String::new();
    let mut at = 0;
    while at < inner.len() {
        let end = match inner[at..].starts_with(['(', '[', '{', '?']) {
            true => at + 1,
            false => end_of(inner, at),
        };
        text.push_str(match &inner[at..end] {
            "?" => ".or_exit()",
            part => part,
        });
        at = end;
    }
    text
}

pub fn first_failing(code: &str) -> Option<&str> {
    let whole = code
        .strip_prefix("Ok(")
        .and_then(|code| code.strip_suffix(')'))
        .filter(|inner| is_whole(inner));
    let Some(inner) = whole else {
        let is_call = find(code, |rest| rest.starts_with([' ', '?', '{'])).is_none();
        return is_call.then_some(code);
    };
    let end = find(inner, |rest| rest.starts_with('?'))?;
    let rest = find(&inner[end + 1..], |rest| rest.starts_with('?'));
    rest.is_none().then_some(&inner[..end])
}

fn find(code: &str, is_found: impl Fn(&str) -> bool) -> Option<usize> {
    let mut at = 0;
    while at < code.len() {
        if is_found(&code[at..]) {
            return Some(at);
        }
        at = end_of(code, at);
    }
    None
}

fn starts_block(code: &str) -> bool {
    let code = match code.strip_prefix('\'') {
        Some(rest) => rest.split_once(": ").map_or(rest, |(_, rest)| rest),
        None => code,
    };
    ["for ", "if ", "loop ", "match ", "while ", "{"]
        .iter()
        .any(|word| code.starts_with(word))
}

pub fn statements(code: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut start, mut at) = (0, 0);
    while at < code.len() {
        let end = end_of(code, at);
        let own = code[start..].trim_start();
        let next = code[end..].trim_start();
        let is_end = match code.as_bytes()[at] {
            b';' => true,
            b'{' => {
                starts_block(own)
                    && !next.starts_with(['.', '?', ';', ')'])
                    && !next.starts_with("else")
                    && !next.starts_with('{')
            }
            _ => false,
        };
        if is_end {
            found.push(code[start..end].trim());
            start = end;
        }
        at = end;
    }
    let last = code[start..].trim();
    if !last.is_empty() {
        found.push(last);
    }
    found
}

pub fn head_and_block(code: &str) -> Option<(&str, &str, &str)> {
    let at = find(code, |rest| rest.starts_with('{'))?;
    let end = end_of(code, at);
    Some((
        &code[..at],
        code[at + 1..end - 1].trim(),
        code[end..].trim(),
    ))
}

pub fn leaves(statement: &str) -> bool {
    ["break", "continue", "return"]
        .iter()
        .any(|word| statement.starts_with(word))
}

pub fn is_value(statement: &str) -> bool {
    if statement.ends_with(';') || statement.is_empty() {
        return false;
    }
    if !starts_block(statement) {
        return true;
    }
    if statement.starts_with("match ") {
        return head_and_block(statement).is_some_and(|(_, body, _)| {
            arms(body)
                .iter()
                .any(|(_, code)| statements(code).last().is_some_and(|last| is_value(last)))
        });
    }
    match statement.starts_with("if ") || statement.starts_with('{') {
        true => head_and_block(statement)
            .and_then(|(_, block, _)| statements(block).last().map(|last| is_value(last)))
            .unwrap_or_default(),
        false => false,
    }
}

pub fn arms(code: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = code.trim();
    while let Some(at) = find(rest, |rest| rest.starts_with("=>")) {
        let pattern = rest[..at].trim();
        let after = rest[at + 2..].trim_start();
        let end = match after.starts_with('{') {
            true => end_of(after, 0),
            false => find(after, |rest| rest.starts_with(',')).unwrap_or(after.len()),
        };
        let body = after[..end].trim();
        let inner = body
            .strip_prefix('{')
            .and_then(|body| body.strip_suffix('}'))
            .filter(|body| is_whole(body));
        found.push((pattern, inner.unwrap_or(body).trim()));
        rest = after[end..].trim_start().trim_start_matches(',').trim();
    }
    found
}

pub fn always_leaves(code: &str) -> bool {
    let statements = statements(code);
    let Some(last) = statements.last() else {
        return false;
    };
    if leaves(last) {
        return true;
    }
    if last.starts_with("match ") {
        return head_and_block(last)
            .is_some_and(|(_, body, _)| arms(body).iter().all(|(_, code)| always_leaves(code)));
    }
    if !last.starts_with("if ") && !last.starts_with('{') {
        return false;
    }
    let mut rest = *last;
    while let Some((head, block, after)) = head_and_block(rest) {
        if !always_leaves(block) {
            return false;
        }
        match after.strip_prefix("else") {
            Some(next) => rest = next.trim_start(),
            None => return head.is_empty(),
        }
    }
    false
}

pub fn before_returns(code: &str, steps: &str) -> String {
    with_returns(code, &|value| match value {
        Some(value @ ("Ok(value)" | "value")) => format!("{steps}\nreturn {value};"),
        Some(value) => format!("let value = {value};\n{steps}\nreturn value;"),
        None => format!("{steps}\nreturn;"),
    })
}

pub fn optional_returns(code: &str) -> String {
    with_returns(code, &|value| {
        let value = value.unwrap_or("Ok(())");
        let inner = value
            .strip_prefix("Ok(")
            .and_then(|value| value.strip_suffix(')'))
            .filter(|value| is_whole(value));
        match inner {
            Some(value) => format!("return Ok(Some({value}));"),
            None if value.starts_with("Err(") => format!("return {value};"),
            None => format!("return {value}.map(Some);"),
        }
    })
}

fn with_returns(code: &str, change: &impl Fn(Option<&str>) -> String) -> String {
    let lines = statements(code).into_iter().map(|statement| {
        if statement == "return;" {
            return change(None);
        }
        if let Some(value) = statement.strip_prefix("return ") {
            return change(Some(value.trim_end_matches(';')));
        }
        if !starts_block(statement) {
            return statement.into();
        }
        if statement.starts_with("match ")
            && let Some((head, body, after)) = head_and_block(statement)
        {
            let arms = arms(body).into_iter().map(|(pattern, code)| {
                let code = with_returns(code, change);
                format!("{pattern} => {{\n{code}\n}}\n")
            });
            return format!("{head}{{\n{}}}{after}", arms.collect::<String>());
        }
        let mut text = String::new();
        let mut rest = statement;
        while let Some((head, block, after)) = head_and_block(rest) {
            let block = with_returns(block, change);
            text.push_str(&format!("{head}{{\n{block}\n}}"));
            rest = after;
            if !rest.starts_with("else") {
                break;
            }
            text.push(' ');
        }
        text + rest
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_setting_ends_the_program() {
        assert_eq!(or_exit("setting(\"A\")"), "setting(\"A\").or_exit()");
        assert_eq!(
            or_exit("Ok(setting(\"(A)?\")?.found(pattern!(r\"(b)?\")).string())"),
            "setting(\"(A)?\").or_exit().found(pattern!(r\"(b)?\")).string()"
        );
        assert_eq!(
            or_exit("if is_on { Ok(None) } else { setting(\"A\") }"),
            "run(|| -> Result<_> {\nif is_on { Ok(None) } else { setting(\"A\") }\n}).or_exit()"
        );
    }

    #[test]
    fn a_check_keeps_only_what_can_fail() {
        assert_eq!(first_failing("setting(\"A\")"), Some("setting(\"A\")"));
        assert_eq!(
            first_failing("Ok(setting(\"A?\")?.to_number())"),
            Some("setting(\"A?\")")
        );
        assert_eq!(first_failing("Ok(either(first()?, second()?))"), None);
        assert_eq!(first_failing("Ok(None)"), None);
    }
}
