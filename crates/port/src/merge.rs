use std::collections::{BTreeMap, HashSet};

use crate::{
    module::{JS_FUNCTIONS, is_trait_used, may_call_local_api},
    rust::{Before, names, without_texts},
};

#[derive(Default)]
pub struct Source {
    pub modules: Vec<String>,
    pub uses: Uses,
    pub items: Vec<CodeItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeItem {
    pub name: String,
    pub text: String,
}

impl CodeItem {
    fn is_named(&self, name: &str) -> bool {
        let rest = self.name.strip_prefix(name);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(" ("))
    }

    fn is_private_value(&self) -> bool {
        without_texts(&self.text).lines().any(|line| {
            ["fn ", "async fn ", "const ", "static "]
                .iter()
                .any(|start| line.starts_with(start))
        })
    }
}

#[derive(Default)]
pub struct Uses(BTreeMap<String, Uses>, bool);

pub type Hashes = BTreeMap<String, String>;

pub fn read(text: &str) -> Source {
    let mut source = Source::default();
    let code = without_texts(text);
    let mut lines = text.lines().zip(code.lines());
    let mut pending: Vec<&str> = Vec::new();
    while let Some((line, code)) = lines.next() {
        if line.trim().is_empty() {
            if !pending.is_empty() {
                pending.push(line);
            }
            continue;
        }
        let mut whole = vec![line];
        let mut depth = depth(code);
        let is_attribute = line.starts_with("#[");
        let is_comment = code.trim().is_empty();
        let mut last = code;
        while !is_comment && (depth > 0 || !is_attribute && !ends(code, last)) {
            let Some((line, code)) = lines.next() else {
                break;
            };
            whole.push(line);
            depth += self::depth(code);
            last = code;
        }
        if is_comment || is_attribute {
            pending.extend(whole);
            continue;
        }
        let code = whole.join("\n");
        if line.starts_with("use ") && pending.is_empty() {
            source.uses.add(code["use ".len()..].trim_end_matches(';'));
            continue;
        }
        let words = line.strip_prefix("pub ").unwrap_or(line);
        if let Some(name) = words
            .strip_prefix("mod ")
            .and_then(|name| name.strip_suffix(';'))
        {
            source.modules.push(name.into());
            pending.clear();
            continue;
        }
        let comments = pending.join("\n");
        pending.clear();
        let text = match comments.trim_end() {
            "" => code,
            comments => format!("{comments}\n{code}"),
        };
        let name = item_name(line);
        let count = source.items.iter().filter(|item| item.is_named(&name));
        source.items.push(CodeItem {
            name: match count.count() {
                0 => name,
                count => format!("{name} ({})", count + 1),
            },
            text,
        });
    }
    source
}

fn depth(code: &str) -> i32 {
    code.chars().fold(0, |depth, letter| match letter {
        '(' | '[' | '{' => depth + 1,
        ')' | ']' | '}' => depth - 1,
        _ => depth,
    })
}

fn ends(first: &str, last: &str) -> bool {
    let last = last.trim_end();
    let is_value =
        keyword(first).is_some_and(|(word, _)| matches!(word, "const" | "static" | "type"));
    last.ends_with(';') || last.ends_with('}') && !is_value
}

fn keyword(line: &str) -> Option<(&str, &str)> {
    let words: Vec<&str> = line
        .split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .filter(|word| !word.is_empty())
        .collect();
    let at = words.iter().position(|word| {
        matches!(
            *word,
            "fn" | "const" | "static" | "struct" | "enum" | "type" | "trait" | "macro_rules"
        )
    })?;
    let at = if words[at..].starts_with(&["const", "fn"]) {
        at + 1
    } else {
        at
    };
    Some((words[at], *words.get(at + 1)?))
}

fn item_name(line: &str) -> String {
    match keyword(line) {
        Some((_, name)) => name.into(),
        None => line.into(),
    }
}

impl Uses {
    pub fn add(&mut self, path: &str) {
        let path = path.trim();
        let (first, rest) = match path.find("::") {
            Some(at) if !path[..at].contains('{') => (&path[..at], &path[at + 2..]),
            _ => {
                if let Some(list) = path
                    .strip_prefix('{')
                    .and_then(|list| list.strip_suffix('}'))
                {
                    for part in split(list) {
                        self.add(part);
                    }
                } else if path == "self" {
                    self.1 = true;
                } else if !path.is_empty() {
                    self.0.entry(path.into()).or_default().1 = true;
                }
                return;
            }
        };
        self.0.entry(first.into()).or_default().add(rest);
    }

    fn merge(&mut self, other: Self, keep: &dyn Fn(&str) -> bool) {
        for (name, child) in other.0 {
            let is_kept = child.1 && keep(name.rsplit(' ').next().unwrap_or(&name));
            let entry = self.0.entry(name).or_default();
            entry.1 |= is_kept;
            entry.merge(child, keep);
        }
        self.0.retain(|_, child| child.1 || !child.0.is_empty());
    }

    fn retain(&mut self, keep: &dyn Fn(&str) -> bool) {
        for (name, child) in &mut self.0 {
            child.retain(keep);
            child.1 &= keep(name.rsplit(' ').next().unwrap_or(name));
        }
        self.0.retain(|_, child| child.1 || !child.0.is_empty());
    }

    fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for (name, child) in &self.0 {
            if child.1 {
                names.push(name.rsplit(' ').next().unwrap_or(name).into());
            }
            names.extend(child.names());
        }
        names
    }

    fn print(&self) -> Vec<String> {
        self.0
            .iter()
            .flat_map(|(name, child)| {
                let mut paths = Vec::new();
                if child.1 {
                    paths.push(name.clone());
                }
                match child.print().as_slice() {
                    [] => {}
                    [only] => paths.push(format!("{name}::{only}")),
                    many => paths.push(format!("{name}::{{{}}}", many.join(", "))),
                }
                paths
            })
            .collect()
    }

    fn sections(&self) -> String {
        let mut sections = [String::new(), String::new(), String::new()];
        for path in self.print() {
            let section = match path.split("::").next() {
                Some("std" | "core") => 0,
                Some("crate" | "super" | "self") => 2,
                _ => 1,
            };
            sections[section].push_str(&format!("use {path};\n"));
        }
        let sections: Vec<String> = sections
            .into_iter()
            .filter(|section| !section.is_empty())
            .collect();
        sections.join("\n")
    }
}

fn split(list: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, letter) in list.char_indices() {
        match letter {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&list[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&list[start..]);
    parts
}

pub fn hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{:08x}", hash >> 32 ^ hash & 0xffff_ffff)
}

pub const REMOVED: &str = "removed";

pub fn with_whole_items(mut lock: Hashes, text: &str) -> Hashes {
    let is_part =
        |name: &str| !name.starts_with(|first: char| first.is_alphabetic() || first == '_');
    if !lock.keys().any(|name| is_part(name)) {
        return lock;
    }
    let items = read(text).items;
    let mut later: HashSet<String> = HashSet::new();
    let mut whole = Vec::new();
    for item in items.iter().rev() {
        let mut is_same = true;
        for part in old_parts(&item.text).into_iter().rev() {
            is_same &=
                lock.get(&part.name) == Some(&hash(&part.text)) || later.contains(&part.name);
            later.insert(part.name);
        }
        if is_same {
            whole.push((item.name.clone(), hash(&item.text)));
        }
    }
    lock.extend(whole);
    lock.retain(|name, _| !is_part(name));
    lock
}

fn old_parts(text: &str) -> Vec<CodeItem> {
    let ends = |first: &str, last: &str, length: usize| match length {
        1 => first.ends_with([';', '}']),
        _ => last.starts_with('}') || last.ends_with(';') && !last.starts_with(' '),
    };
    let mut parts = Vec::new();
    let mut lines = text.lines();
    let mut comments: Vec<&str> = Vec::new();
    while let Some(line) = lines.next() {
        let is_comment = line.starts_with("//") || line.starts_with("#[");
        if is_comment || line.trim().is_empty() {
            if is_comment || !comments.is_empty() {
                comments.push(line);
            }
            continue;
        }
        let mut whole = vec![line];
        while !ends(line, whole[whole.len() - 1], whole.len()) {
            match lines.next() {
                Some(line) => whole.push(line),
                None => break,
            }
        }
        let code = whole.join("\n");
        let text = match comments.join("\n").trim_end() {
            "" => code,
            comments => format!("{comments}\n{code}"),
        };
        comments.clear();
        parts.push(CodeItem {
            name: item_name(line),
            text,
        });
    }
    parts
}

pub struct Merged {
    pub text: String,
    pub hashes: Hashes,
    pub kept: Vec<String>,
}

pub fn merge(new: &str, old: Option<&str>, lock: &Hashes, own_modules: &[String]) -> Merged {
    let mut new = read(new);
    let mut hashes: Hashes = new
        .items
        .iter()
        .map(|item| (item.name.clone(), hash(&item.text)))
        .collect();
    let generated = joined(&new.items);
    let is_there = old.is_some();
    let old = old.map(read).unwrap_or_default();
    new.items.retain(|item| {
        let is_removed = match lock.get(&item.name) {
            Some(hash) if hash == REMOVED => true,
            Some(_) => is_there,
            None => false,
        };
        let stays = !is_removed || old.items.iter().any(|own| own.name == item.name);
        if !stays {
            hashes.insert(item.name.clone(), REMOVED.into());
        }
        stays
    });
    let is_changed = |kept: &[String], hashes: &Hashes| {
        !kept.is_empty() || hashes.values().any(|hash| hash == REMOVED)
    };
    let mut kept = Vec::new();
    let mut previous: Option<&str> = None;
    for item in &old.items {
        let is_generated = lock.get(&item.name) == Some(&hash(&item.text));
        if !is_generated {
            match new.items.iter_mut().find(|own| own.name == item.name) {
                Some(own) if own.text == item.text => {}
                Some(own) => {
                    own.text.clone_from(&item.text);
                    kept.push(item.name.clone());
                    if let Some(known) = lock.get(&item.name) {
                        hashes.insert(item.name.clone(), known.clone());
                    }
                }
                None => {
                    let at = previous
                        .and_then(|name| new.items.iter().position(|own| own.name == name))
                        .map_or(0, |at| at + 1);
                    new.items.insert(at, item.clone());
                    kept.push(item.name.clone());
                }
            }
        }
        previous = Some(&item.name);
    }
    if is_changed(&kept, &hashes) {
        while let Some(at) = unused(&new.items, &old.items) {
            hashes.remove(&new.items.remove(at).name);
        }
    }
    let code = joined(&new.items);
    if is_changed(&kept, &hashes) {
        let old_code = joined(&old.items);
        let used = used_names(&code);
        let used_before: HashSet<&str> = [old_code.as_str(), generated.as_str()]
            .into_iter()
            .flat_map(used_names)
            .collect();
        let (by_hand, written): (Vec<CodeItem>, Vec<CodeItem>) = new
            .items
            .iter()
            .cloned()
            .partition(|item| kept.contains(&item.name));
        let (by_hand, written) = (joined(&by_hand), joined(&written));
        let known = old.uses.names();
        let used_in_written = used_names(&written);
        new.uses.retain(&|name| {
            let is_known = known.iter().any(|own| own == name);
            is_trait_used(name, &written)
                .unwrap_or_else(|| !is_known || used_in_written.contains(name))
        });
        let keep = |name: &str| {
            if name == "LocalApi" && may_call_local_api(&by_hand) {
                return true;
            }
            is_trait_used(name, &code)
                .unwrap_or_else(|| used.contains(name) || !used_before.contains(name))
        };
        new.uses.merge(old.uses, &keep);
        new.uses.retain(&keep);
        let near: HashSet<String> = ["self", "super"]
            .iter()
            .filter_map(|root| new.uses.0.get(*root))
            .flat_map(Uses::names)
            .collect();
        if let Some(far) = new.uses.0.get_mut("crate") {
            far.retain(&|name| !near.contains(name));
        }
        let shared = new
            .uses
            .0
            .get("cargohold")
            .and_then(|own| own.0.get("http"));
        let shared = shared.map(Uses::names).unwrap_or_default();
        if let Some(own) = new.uses.0.get_mut("http") {
            own.retain(&|name| !shared.iter().any(|known| known == name));
        }
    }
    for module in own_modules {
        if !new.modules.contains(module) {
            new.modules.push(module.clone());
        }
    }
    new.modules.sort();
    let modules: String = new
        .modules
        .iter()
        .map(|module| format!("pub mod {module};\n"))
        .collect();
    let parts: Vec<String> = [modules, new.uses.sections(), format!("{code}\n")]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect();
    Merged {
        text: parts.join("\n"),
        hashes,
        kept,
    }
}

fn unused(items: &[CodeItem], old: &[CodeItem]) -> Option<usize> {
    items.iter().position(|item| {
        item.is_private_value()
            && !old.iter().any(|own| own.name == item.name)
            && !items
                .iter()
                .filter(|other| other.name != item.name)
                .any(|other| names(&other.text).iter().any(|name| name.text == item.name))
    })
}

fn joined(items: &[CodeItem]) -> String {
    let texts: Vec<&str> = items.iter().map(|item| item.text.as_str()).collect();
    texts.join("\n\n")
}

fn used_names(code: &str) -> HashSet<&str> {
    names(code)
        .into_iter()
        .filter(|token| matches!(token.before, Before::Other))
        .filter(|token| token.after == Some('(') || !JS_FUNCTIONS.contains(&token.text))
        .map(|token| token.text)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENERATED: &str = "use cargohold::{Collection, Error, text};

pub fn posts() -> Collection {
    Collection::new(\"posts\").field(text(\"title\"))
}

// Not ported yet: a.ts:1
fn read() -> Result<bool> {
    Err(Error::not_implemented(\"a.ts:1\"))
}
";

    #[test]
    fn files_are_read_back() {
        let source = read(GENERATED);
        let names: Vec<_> = source.items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["posts", "read"]);
        let merged = merge(GENERATED, Some(GENERATED), &Hashes::new(), &[]);
        assert_eq!(merged.text, GENERATED);
        assert!(merged.kept.is_empty());
    }

    const TEXTS: &str = r##"use cargohold::sql;

#[derive(
    Clone,
)]
pub struct Own;

pub const fn wait() -> &'static str {
    match 'a' {
        '{' => "{",
        _ => r"\",
    }
}

const PAGE: Page = Page {
    text: "a very long text; \
that goes on
}
",
};

async fn send(req: &Req) -> Result<()> {
    let page = format!("a first line \
and a second one, {}", req.name);
    let docs = sql(r#"
select "}";
// no comment
"#);
    /* {
    */
    Ok(())
}

impl From<A> for Own {
    fn from() {}
}

impl From<A> for Own {
    fn from() {}
}

fn last() {}
"##;

    #[test]
    fn a_text_does_not_end_a_function() {
        let source = read(TEXTS);
        let names: Vec<_> = source.items.iter().map(|item| item.name.as_str()).collect();
        let own = "impl From<A> for Own {";
        assert_eq!(
            names,
            [
                "Own",
                "wait",
                "PAGE",
                "send",
                own,
                &format!("{own} (2)"),
                "last"
            ]
        );
        let merged = merge(TEXTS, Some(TEXTS), &Hashes::new(), &[]);
        assert_eq!(merged.text, TEXTS);
        assert!(merged.kept.is_empty());
        let lock = merged.hashes;
        let edited = TEXTS.replace("no comment", "still none");
        let merged = merge(TEXTS, Some(&edited), &lock, &[]);
        assert_eq!((merged.text, merged.kept), (edited, vec!["send".into()]));
    }

    #[test]
    fn an_older_lock_file_knows_what_was_changed() {
        let text = TEXTS.replace("#[derive(\n    Clone,\n)]\n", "");
        let lock: Hashes = old_parts(&text)
            .into_iter()
            .map(|part| (part.name, hash(&part.text)))
            .collect();
        assert!(lock.contains_key("    let docs = sql(r#\""));
        let known = with_whole_items(lock.clone(), &text);
        assert_eq!(
            known["send"],
            merge(&text, None, &Hashes::new(), &[]).hashes["send"]
        );
        let edited = text.replace("no comment", "still none");
        let known = with_whole_items(lock, &edited);
        let new = text.replace("very long", "short");
        let merged = merge(&new, Some(&edited), &known, &[]);
        assert_eq!(merged.kept, ["send"]);
        assert_eq!(merged.text, edited.replace("very long", "short"));
    }

    #[test]
    fn a_module_and_its_items_are_imported_once() {
        let mut uses = Uses::default();
        uses.add("super::shared");
        uses.add("super::shared::{self, is_on}");
        assert_eq!(uses.sections(), "use super::{shared, shared::is_on};\n");
    }

    #[test]
    fn functions_removed_by_hand_stay_away() {
        let lock = merge(GENERATED, None, &Hashes::new(), &[]).hashes;
        let edited = "use cargohold::{Collection, text};

pub fn posts() -> Collection {
    Collection::new(\"posts\").field(text(\"name\"))
}
";
        let merged = merge(GENERATED, Some(edited), &lock, &[]);
        assert_eq!(merged.text, edited);
        let again = merge(GENERATED, Some(edited), &merged.hashes, &[]);
        assert_eq!(again.text, edited);
        let without_file = merge(GENERATED, None, &merged.hashes, &[]);
        assert_eq!(without_file.text, edited.replace("\"name\"", "\"title\""));
        let everything = merge(GENERATED, Some(""), &lock, &[]);
        assert_eq!(everything.text.trim(), "");
        let again = merge(GENERATED, None, &everything.hashes, &[]);
        assert_eq!(again.text.trim(), "");
    }

    #[test]
    fn functions_that_only_a_replaced_function_needs_are_left_out() {
        let lock = merge(GENERATED, None, &Hashes::new(), &[]).hashes;
        let edited = GENERATED.replace(
            "Err(Error::not_implemented(\"a.ts:1\"))",
            "Err(Error::internal(\"no\"))",
        );
        let new = GENERATED.replace("Err(Error::not_implemented(\"a.ts:1\"))", "Ok(is_on())")
            + "
fn is_on() -> bool {
    LIMIT > 1
}

const LIMIT: i64 = 2;
";
        let merged = merge(&new, Some(&edited), &lock, &[]);
        assert_eq!(merged.text, edited);
        assert!(!merged.hashes.contains_key("is_on"));
    }

    #[test]
    fn a_name_is_not_imported_from_two_places() {
        let new = "use crate::app::blocks::code;

fn banner() {
    code::show()
}

fn picked() {
    code::pick()
}
";
        let lock = merge(new, None, &Hashes::new(), &[]).hashes;
        let edited = "use super::{code, near};

fn banner() {
    code::show()
}

fn picked() {
    near(code::pick())
}
";
        assert_eq!(merge(new, Some(edited), &lock, &[]).text, edited);
    }

    #[test]
    fn a_name_of_the_library_is_not_imported_again() {
        let new = "use cargohold::http::StatusCode;

fn found() -> StatusCode {
    StatusCode::OK
}
";
        let lock = merge(new, None, &Hashes::new(), &[]).hashes;
        let edited = "use http::{HeaderMap, StatusCode};

fn found() -> StatusCode {
    StatusCode::OK
}

fn read(headers: &HeaderMap) -> StatusCode {
    StatusCode::CREATED
}
";
        let merged = merge(new, Some(edited), &lock, &[]).text;
        let expected = "use cargohold::http::StatusCode;\nuse http::HeaderMap;\n";
        assert!(merged.starts_with(expected), "{merged}");
    }

    #[test]
    fn a_function_is_not_imported_with_its_module() {
        let new = "use crate::app::shared::prove;

fn config() {
    prove::handle()
}
";
        let lock = merge(new, None, &Hashes::new(), &[]).hashes;
        let edited = "use crate::app::shared::prove::prove;

fn config() {
    prove()
}
";
        assert_eq!(merge(new, Some(edited), &lock, &[]).text, edited);
    }

    #[test]
    fn only_imports_that_are_used_stay() {
        let new = "use cargohold::{Result, js::random};

fn read() -> Result<f64> {
    Ok(random())
}
";
        let lock = merge(new, None, &Hashes::new(), &[]).hashes;
        let edited = "use cargohold::{LocalApi, Req, Result};

async fn read(req: Req) -> Result<f64> {
    let random = req
        .cms
        .count(\"posts\")
        .await?;
    Ok(random as f64)
}
";
        assert_eq!(merge(new, Some(edited), &lock, &[]).text, edited);
    }

    #[test]
    fn functions_written_by_hand_survive() {
        let lock = merge(GENERATED, None, &Hashes::new(), &[]).hashes;
        let edited = "use cargohold::{Collection, DocumentExt, text};
use std::env;

pub fn posts() -> Collection {
    Collection::new(\"posts\").field(text(\"title\"))
}

fn helper() -> String {
    env::var(\"A\").unwrap_or_default()
}

fn read() -> bool {
    helper().is_empty()
}
";
        let new = GENERATED.replace("title", "name");
        let merged = merge(&new, Some(edited), &lock, &[]);
        assert_eq!(merged.kept, ["helper", "read"]);
        assert_eq!(merged.hashes["read"], lock["read"]);
        assert_eq!(
            merged.text,
            "use std::env;

use cargohold::{Collection, DocumentExt, text};

pub fn posts() -> Collection {
    Collection::new(\"posts\").field(text(\"name\"))
}

fn helper() -> String {
    env::var(\"A\").unwrap_or_default()
}

fn read() -> bool {
    helper().is_empty()
}
"
        );
    }
}
