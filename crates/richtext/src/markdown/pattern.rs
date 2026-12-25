use std::sync::LazyLock;

use cargohold_contracts::{JsPattern, JsxMatch, Result};
use regress::Regex;

use crate::feature::wrong;

#[derive(Clone, Debug)]
pub(super) struct Found {
    pub start: usize,
    pub end: usize,
    pub groups: Vec<Option<String>>,
}

impl Found {
    pub fn group(&self, index: usize) -> &str {
        let group = self.groups.get(index).and_then(Option::as_deref);
        group.unwrap_or_default()
    }

    pub fn in_line(&self, input: &str) -> JsxMatch {
        JsxMatch {
            groups: self.groups.clone(),
            input: input.into(),
        }
    }
}

pub(super) fn find(pattern: &Regex, text: &str) -> Option<Found> {
    let found = pattern.find(text)?;
    let groups = found.groups();
    Some(Found {
        start: found.start(),
        end: found.end(),
        groups: groups
            .map(|group| group.and_then(|group| text.get(group)).map(Into::into))
            .collect(),
    })
}

pub(super) fn is_match(pattern: &Regex, text: &str) -> bool {
    pattern.find(text).is_some()
}

pub(super) fn compile(pattern: &str, flags: &str) -> Result<Regex> {
    Regex::with_flags(pattern, flags).map_err(|error| {
        wrong(format!(
            "The pattern /{pattern}/{flags} is not valid: {error}"
        ))
    })
}

pub(super) fn compile_js(pattern: &JsPattern) -> Result<Regex> {
    compile(&pattern.source, &pattern.flags)
}

macro_rules! patterns {
    ($($name:ident = $pattern:literal $flags:literal;)+) => {
        $(pub(super) static $name: LazyLock<Regex> = LazyLock::new(|| {
            Regex::with_flags($pattern, $flags).expect("the pattern is valid")
        });)+
    };
}

patterns! {
    CHECK_LIST = r"^(\s*)(?:[-*+]\s)?\s?(\[(\s|x)?\])\s" "i";
    CODE_FENCE_END = r"^[ \t]*`{3,}$" "";
    CODE_FENCE_START = r"^([ \t]*`{3,})([\w-]+)?[ \t]?" "";
    CODE_LINE = r"^[ \t]*```[^`]+(?:(?:`{1,2}|`{4,})[^`]+)*```(?:[^`]|$)" "";
    FRONTMATTER = r"^---\s*\n[\s\S]*?\n---\s*\n" "";
    HEADING = r"^(#{1,6})\s" "";
    LINK = r#"(?<!!)\[([^[]+)\]\(([^()\s]+)(?:\s"((?:[^"]*\\")*[^"]*)"\s*)?\)"# "";
    LIST_NUMBER = r"^(\s{0,3}\d+)(\.\s)" "";
    ORDERED_LIST = r"^(\s*)(\d{1,})\.\s" "";
    QUOTE = r"^>\s" "";
    RULE = r"^---\s*$" "";
    TABLE_DIVIDER = r"^(\| ?:?-*:? ?)+\|\s?$" "";
    TABLE_ROW = r"^\|(.+)\|\s?$" "";
    UNORDERED_LIST = r"^(\s*)[-*+]\s" "";
    UPLOAD = r"!\[([^\]:]+):([^\]]+)\]\(\)" "";

    OWN_CHECK_LIST = r"^(\s*)(?:-\s)?\s?(\[(\s|x)?\])\s" "i";
    OWN_CODE_START = r"^[ \t]*(\\`\\`\\`|```)(\w+)?" "";
    OWN_TAG_END = r"^[ \t]*<\/[a-z_][\w-]*\s*>" "i";
    OWN_TAG_START = r"^[ \t]*<[a-z_][\w-]*(?:\s[^<>]*)?\/?>" "i";
}
