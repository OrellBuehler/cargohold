use std::{
    collections::HashMap,
    env, fs,
    path::Path,
    process::{Command, ExitCode},
};

use cargohold_contracts::Result;

const MAX_DEPTH: usize = 16;

fn is_key(char: char) -> bool {
    char.is_ascii_alphanumeric() || "_.-".contains(char)
}

fn closing_quote(text: &str, quote: char) -> Option<usize> {
    let mut is_escaped = false;
    text.char_indices().skip(1).find_map(|(index, char)| {
        let is_closing = char == quote && !is_escaped;
        is_escaped = char == '\\' && !is_escaped;
        is_closing.then_some(index)
    })
}

fn value_end(text: &str) -> usize {
    text.find(['#', '\n']).unwrap_or(text.len())
}

fn parse(text: &str) -> Vec<(String, String)> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut values = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let line = rest.strip_prefix("export ").unwrap_or(rest).trim_start();
        let key = &line[..line.find(|char| !is_key(char)).unwrap_or(line.len())];
        let after = &line[key.len()..];
        let value = after
            .trim_start_matches([' ', '\t'])
            .strip_prefix('=')
            .or_else(|| after.strip_prefix(": "));
        let mut end = rest;
        if let Some(value) = value.filter(|_| !key.is_empty()) {
            let value = value.trim_start_matches([' ', '\t']);
            let quote = value.chars().next().filter(|char| "'\"`".contains(*char));
            let closing = quote.and_then(|quote| closing_quote(value, quote));
            let own = match closing {
                Some(closing) => {
                    end = &value[closing + 1..];
                    value[1..closing].to_owned()
                }
                None => value[..value_end(value)].trim().to_owned(),
            };
            let own = match quote.zip(closing) {
                Some(('"', _)) => own.replace("\\n", "\n").replace("\\r", "\r"),
                _ => own,
            };
            values.push((key.to_owned(), own));
        }
        let next = end.find('\n').map_or("", |index| &end[index..]);
        rest = next.trim_start();
    }
    values
}

struct Reference<'a> {
    key: &'a str,
    default: Option<&'a str>,
    end: usize,
}

fn reference(text: &str) -> Option<Reference<'_>> {
    let has_brace = text.starts_with('{');
    let start = usize::from(has_brace);
    let is_name = |char: char| char.is_ascii_alphanumeric() || "_.".contains(char);
    let name = &text[start..];
    let key = &name[..name.find(|char| !is_name(char)).unwrap_or(name.len())];
    if key.is_empty() {
        return None;
    }
    let mut end = start + key.len();
    if !has_brace {
        return Some(Reference {
            key,
            default: None,
            end,
        });
    }
    let mut depth = 1;
    let closing = text[end..].char_indices().find_map(|(index, char)| {
        match char {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(end + index)
    })?;
    let default = text[end..closing].trim_start_matches(':').strip_prefix('-');
    end = closing + 1;
    Some(Reference { key, default, end })
}

fn expand(
    text: &str,
    known: &HashMap<String, String>,
    own: &HashMap<String, String>,
    depth: usize,
) -> String {
    let mut expanded = String::new();
    let mut rest = text;
    while let Some(index) = rest.find('$') {
        let (before, after) = (&rest[..index], &rest[index + 1..]);
        if let Some(before) = before.strip_suffix('\\') {
            expanded.push_str(before);
            expanded.push('$');
            rest = after;
            continue;
        }
        expanded.push_str(before);
        let Some(Reference { key, default, end }) = reference(after) else {
            expanded.push('$');
            rest = after;
            continue;
        };
        let value = |values: &HashMap<String, String>| {
            values.get(key).filter(|value| !value.is_empty()).cloned()
        };
        let value = value(known)
            .or_else(|| value(own))
            .or_else(|| default.map(String::from))
            .unwrap_or_default();
        expanded.push_str(&match depth < MAX_DEPTH && value != text {
            true => expand(&value, known, own, depth + 1),
            false => value,
        });
        rest = &after[end..];
    }
    expanded + rest
}

fn read_files(
    folder: &Path,
    mode: &str,
    known: &mut HashMap<String, String>,
) -> Result<Option<Vec<(String, String)>>> {
    let mut names = vec![format!(".env.{mode}.local")];
    if mode != "test" {
        names.push(".env.local".into());
    }
    names.extend([format!(".env.{mode}"), ".env".into()]);
    let mut added = None;
    for path in names.iter().map(|name| folder.join(name)) {
        if !path.exists() {
            continue;
        }
        let added = added.get_or_insert_with(Vec::new);
        let values = parse(&fs::read_to_string(path)?);
        let own: HashMap<_, _> = values.iter().cloned().collect();
        for (key, value) in values {
            if !known.contains_key(&key) {
                let value = expand(&value, known, &own, 0);
                known.insert(key.clone(), value.clone());
                added.push((key, value));
            }
        }
    }
    Ok(added)
}

fn missing_variables() -> Result<Vec<(String, String)>> {
    let mut known: HashMap<_, _> = env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect();
    let mode = known.get("NODE_ENV").filter(|mode| !mode.is_empty());
    let mode = mode.cloned().unwrap_or_else(|| {
        match cfg!(debug_assertions) {
            true => "development",
            false => "production",
        }
        .into()
    });
    let folder = env::current_dir()?;
    for folder in folder.ancestors() {
        if let Some(added) = read_files(folder, &mode, &mut known)? {
            return Ok(added);
        }
    }
    Ok(Vec::new())
}

pub fn load_env() -> Result<Option<ExitCode>> {
    let missing = missing_variables()?;
    if missing.is_empty() {
        return Ok(None);
    }
    let mut command = Command::new(env::current_exe()?);
    command.args(env::args_os().skip(1)).envs(missing);
    restart(command).map(Some)
}

#[cfg(unix)]
fn restart(mut command: Command) -> Result<ExitCode> {
    use std::os::unix::process::CommandExt;

    if let Some(name) = env::args_os().next() {
        command.arg0(name);
    }
    Err(command.exec().into())
}

#[cfg(not(unix))]
fn restart(mut command: Command) -> Result<ExitCode> {
    let status = command.status()?;
    let code = status.code().and_then(|code| u8::try_from(code).ok());
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_files_are_read_like_dotenv_does() {
        let text = "# comment\nA=1\nexport B = two words # comment\nC='#not a comment' # comment\nD=\"a\\nb\"\nE=\nF: yes\nnonsense\nG=\"first\nsecond\"\nH=`it's \"fine\"`\r\nI=a=b";
        let values = parse(text);
        let values: Vec<_> = values
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        assert_eq!(
            values,
            [
                ("A", "1"),
                ("B", "two words"),
                ("C", "#not a comment"),
                ("D", "a\nb"),
                ("E", ""),
                ("F", "yes"),
                ("G", "first\nsecond"),
                ("H", "it's \"fine\""),
                ("I", "a=b"),
            ]
        );
    }

    #[test]
    fn values_may_name_other_variables() {
        let map = |values: &[(&str, &str)]| {
            let values = values.iter();
            values
                .map(|(key, value)| ((*key).into(), (*value).into()))
                .collect::<HashMap<String, String>>()
        };
        let known = map(&[("USER", "me"), ("EMPTY", "")]);
        let own = map(&[("HOST", "${USER}.test"), ("SELF", "$SELF")]);
        for (text, expected) in [
            ("$USER", "me"),
            ("http://${HOST}/a", "http://me.test/a"),
            ("${NONE:-other}", "other"),
            ("${NONE:-${USER}}!", "me!"),
            ("${EMPTY-other}", "other"),
            ("\\$USER", "$USER"),
            ("$SELF", "$SELF"),
            ("a$", "a$"),
            ("$(date)", "$(date)"),
        ] {
            assert_eq!(expand(text, &known, &own, 0), expected, "{text}");
        }
    }
}
