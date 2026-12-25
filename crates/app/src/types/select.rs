fn is_word(char: char) -> bool {
    char.is_ascii_alphanumeric() || char == '_'
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(':')?;
    let name = key.trim_start().trim_matches(['\'', '"']);
    let kind = value.trim_start().strip_suffix(';')?;
    let is_name = |text: &str| !text.is_empty() && text.chars().all(is_word);
    let last = name.rsplit(|char| !is_word(char)).next()?;
    (is_name(last) && is_name(kind)).then_some((key, kind))
}

fn declaration(line: &str) -> String {
    line.replacen(" {", "<T extends boolean = true> {", 1)
}

fn selected(line: &str) -> String {
    let mut output = String::new();
    let mut rest = line;
    while let Some(start) = rest.find(is_word) {
        let end = rest[start..]
            .find(|char| !is_word(char))
            .map_or(rest.len(), |length| start + length);
        let word = &rest[start..end];
        let is_optional = output.ends_with('?') || rest[..start].ends_with('?');
        output.push_str(&rest[..start]);
        output.push_str(if word == "boolean" && !is_optional {
            "T"
        } else {
            word
        });
        rest = &rest[end..];
    }
    output.push_str(rest);
    with_parameters(&output)
}

fn with_parameters(line: &str) -> String {
    let mut output = String::new();
    let mut rest = line;
    while let Some(bar) = rest.find('|') {
        let left_end = rest[..bar].trim_end().len();
        let left_start = rest[..left_end]
            .rfind(|char| !is_word(char))
            .map_or(0, |start| start + 1);
        let right = rest[bar + 1..].trim_start();
        let right_end = right.find(|char| !is_word(char)).unwrap_or(right.len());
        let left = &rest[left_start..left_end];
        output.push_str(&rest[..left_start]);
        if left.is_empty() || right_end == 0 {
            output.push_str(&rest[left_start..=bar]);
            rest = &rest[bar + 1..];
        } else {
            output.push_str(&format!("{left} | {}<{left}>", &right[..right_end]));
            rest = &right[right_end..];
        }
    }
    output.push_str(rest);
    output
}

pub(super) fn add_generics(types: &str) -> String {
    let mut is_list = false;
    let mut is_select = false;
    let lines: Vec<_> = types
        .split('\n')
        .map(|line| {
            is_list |= matches!(line, "  collectionsSelect: {" | "  globalsSelect: {");
            is_select |= line
                .split_once("via the `definition` \"")
                .and_then(|(_, name)| name.split('"').next())
                .is_some_and(|name| name.ends_with("_select"));
            if is_select {
                is_select = line != "}";
                if line.starts_with("export interface") {
                    declaration(line)
                } else {
                    selected(line)
                }
            } else if is_list {
                is_list = line != "  };";
                match entry(line) {
                    Some((key, kind)) => format!("{key}: {kind}<false> | {kind}<true>;"),
                    None => line.to_owned(),
                }
            } else {
                line.to_owned()
            }
        })
        .collect();
    lines.join("\n")
}
