fn quoted_end(sql: &str, start: usize) -> usize {
    let bytes = sql.as_bytes();
    let closing = match bytes[start] {
        b'[' => b']',
        quote => quote,
    };
    let mut at = start + 1;
    while at < bytes.len() {
        if bytes[at] != closing {
            at += 1;
        } else if closing != b']' && bytes.get(at + 1) == Some(&closing) {
            at += 2;
        } else {
            return at + 1;
        }
    }
    sql.len()
}

fn group_end(sql: &str, start: usize) -> usize {
    let bytes = sql.as_bytes();
    let (mut depth, mut at) = (0, start);
    while at < bytes.len() {
        match bytes[at] {
            b'\'' | b'"' | b'`' | b'[' => {
                at = quoted_end(sql, at);
                continue;
            }
            b'(' => depth += 1,
            b')' if depth == 1 => return at + 1,
            b')' => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    sql.len()
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

pub fn tokens(sql: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(letter) = sql[at..].chars().next() {
        let end = match letter {
            letter if letter.is_whitespace() => {
                at += letter.len_utf8();
                continue;
            }
            '\'' | '"' | '`' | '[' => quoted_end(sql, at),
            '(' => group_end(sql, at),
            letter if is_word(letter) => {
                let length = sql[at..].find(|letter| !is_word(letter));
                length.map_or(sql.len(), |length| at + length)
            }
            letter => at + letter.len_utf8(),
        };
        tokens.push(&sql[at..end]);
        at = end;
    }
    tokens
}

pub fn inside(group: &str) -> &str {
    let group = group.strip_prefix('(').unwrap_or(group);
    group.strip_suffix(')').unwrap_or(group)
}

pub fn items(group: &str) -> Vec<Vec<&str>> {
    let tokens = tokens(inside(group));
    let items = tokens.split(|token| *token == ",");
    items.map(<[_]>::to_vec).collect()
}

pub fn unquoted(name: &str) -> String {
    let quote = name.chars().next().unwrap_or_default();
    let inner = |closing: char| {
        let name = name.strip_prefix(quote).unwrap_or(name);
        name.strip_suffix(closing).unwrap_or(name)
    };
    match quote {
        '[' => inner(']').into(),
        '"' | '`' => inner(quote).replace(&format!("{quote}{quote}"), &quote.to_string()),
        _ => name.into(),
    }
}

pub fn is(token: &str, word: &str) -> bool {
    token.eq_ignore_ascii_case(word)
}

pub fn joined(tokens: &[&str]) -> String {
    let mut text = String::new();
    for token in tokens {
        let token = match token.chars().next() {
            Some('(') => format!("({})", joined(&self::tokens(inside(token)))),
            Some('\'') => (*token).into(),
            Some('"' | '`' | '[') => unquoted(token),
            _ => token.to_ascii_lowercase(),
        };
        if text.ends_with(is_word) && token.starts_with(is_word) {
            text.push(' ');
        }
        text += &token;
    }
    text
}

pub fn normal(sql: &str) -> String {
    let mut tokens = tokens(sql);
    while let [group] = tokens.as_slice()
        && group.starts_with('(')
    {
        tokens = self::tokens(inside(group));
    }
    same_signs(&joined(&tokens))
}

fn same_signs(sql: &str) -> String {
    let mut text = String::new();
    let mut at = 0;
    while let Some(letter) = sql[at..].chars().next() {
        let rest = &sql[at..];
        let (sign, length) = match letter {
            '\'' => (&rest[..quoted_end(rest, 0)], quoted_end(rest, 0)),
            _ if rest.starts_with("<>") => ("!=", 2),
            _ if rest.starts_with("==") => ("=", 2),
            _ => (&rest[..letter.len_utf8()], letter.len_utf8()),
        };
        text += sign;
        at += length;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_sql_without_its_formatting() {
        let same = [
            (
                "(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
                "strftime ('%Y-%m-%dT%H:%M:%fZ','now')",
            ),
            ("- 3", "-3"),
            ("FALSE", "false"),
            ("((`a`.`b` + 1.5))", "a . \"b\"+1.5"),
            ("not  null", "NOT NULL"),
            ("a <> '<>' and (b == 1)", "a != '<>' AND (b = 1)"),
        ];
        for (one, other) in same {
            assert_eq!(normal(one), normal(other));
        }
        for (one, other) in [
            ("'A'", "'a'"),
            ("'a  b'", "'a b'"),
            ("'<>'", "'!='"),
            ("(a)+(b)", "a+b"),
        ] {
            assert_ne!(normal(one), normal(other));
        }
    }

    #[test]
    fn splits_a_table_into_its_items() {
        let sql = "CREATE TABLE `a` (\n\t`i,d` text(36) DEFAULT 'x'',(' NOT NULL,\n\tCHECK(b in (1, 2))\n)";
        let tokens = tokens(sql);
        let items = items(tokens.last().unwrap());
        assert_eq!(
            items,
            [
                vec!["`i,d`", "text", "(36)", "DEFAULT", "'x'',('", "NOT", "NULL"],
                vec!["CHECK", "(b in (1, 2))"],
            ]
        );
        assert_eq!(unquoted("`i``d`"), "i`d");
    }
}
