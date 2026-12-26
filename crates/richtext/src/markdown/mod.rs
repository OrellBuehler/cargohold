mod code;
mod export;
mod format;
mod import;
mod jsx;
mod list;
mod normalize;
mod pattern;
mod tree;

use std::{collections::HashSet, sync::Arc};

use cargohold_contracts::{Block, BlockJsx, Error, Result, Value};
use regress::Regex;

pub use code::code_converter;
pub use jsx::{
    Frontmatter, JsxTag, collect_top_level_jsx_in_lines, extract_frontmatter,
    extract_props_from_jsx_props_string, frontmatter_to_object, object_to_frontmatter,
    props_to_jsx_string,
};

use self::{
    format::{BOLD, CODE, ITALIC, STRIKETHROUGH, Tag},
    import::Import,
    pattern::compile_js,
    tree::Tree,
};

const MAX_NESTING: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListKind {
    Bullet,
    Check,
    Number,
}

impl ListKind {
    fn name(self) -> &'static str {
        match self {
            Self::Bullet => "bullet",
            Self::Check => "check",
            Self::Number => "number",
        }
    }
}

#[derive(Debug)]
pub(crate) struct BlockTag {
    slug: String,
    jsx: BlockJsx,
    start: Regex,
    end: Option<Regex>,
}

#[derive(Clone, Debug)]
pub(crate) enum Transformer {
    Block(Arc<BlockTag>),
    Format(Tag),
    Heading(Vec<usize>),
    InlineBlock(Arc<BlockTag>),
    Link,
    List(ListKind),
    Quote,
    Rule,
    Table,
    Upload,
}

impl Transformer {
    pub fn is_italic(&self) -> bool {
        matches!(self, Self::Format(tag) if tag.format & ITALIC != 0)
    }

    pub fn bold() -> Vec<Self> {
        Self::formats(&[
            ("**", BOLD),
            ("__", BOLD),
            ("___", BOLD | ITALIC),
            ("***", BOLD | ITALIC),
        ])
    }

    fn formats(marks: &[(&'static str, i64)]) -> Vec<Self> {
        let marks = marks.iter();
        marks
            .map(|(mark, format)| {
                Self::Format(Tag {
                    mark,
                    format: *format,
                })
            })
            .collect()
    }

    pub fn italic() -> Vec<Self> {
        Self::formats(&[("*", ITALIC), ("_", ITALIC)])
    }

    pub fn strikethrough() -> Vec<Self> {
        Self::formats(&[("~~", STRIKETHROUGH)])
    }

    pub fn inline_code() -> Vec<Self> {
        Self::formats(&[("`", CODE)])
    }

    pub fn heading(sizes: &[String]) -> Self {
        let levels = sizes.iter().filter_map(|size| size.strip_prefix('h'));
        Self::Heading(levels.filter_map(|level| level.parse().ok()).collect())
    }

    pub fn block(block: &Block, is_inline: bool) -> Result<Option<Self>> {
        let Some(jsx) = &block.jsx else {
            return Ok(None);
        };
        let start = jsx.custom_start_regex.as_ref().map(compile_js);
        let end = jsx.custom_end_regex.as_ref();
        let tag = Arc::new(BlockTag {
            slug: block.slug.clone(),
            start: start.unwrap_or_else(|| jsx::tag_start(&block.slug))?,
            end: end.map(|end| compile_js(end.pattern())).transpose()?,
            jsx: jsx.clone(),
        });
        Ok(Some(if is_inline {
            Self::InlineBlock(tag)
        } else {
            Self::Block(tag)
        }))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Markdown {
    transformers: Arc<[Transformer]>,
    kinds: Arc<HashSet<String>>,
    depth: usize,
}

impl Markdown {
    pub fn new(
        transformers: impl IntoIterator<Item = Transformer>,
        kinds: impl IntoIterator<Item = String>,
    ) -> Self {
        let core = ["linebreak", "paragraph", "root", "tab", "text"];
        let kinds = kinds.into_iter().chain(core.map(Into::into));
        Self {
            transformers: transformers.into_iter().collect(),
            kinds: Arc::new(kinds.collect()),
            depth: 0,
        }
    }

    fn inside(&self) -> Result<Self> {
        if self.depth == MAX_NESTING {
            return Err(Error::internal("The blocks are nested too deeply"));
        }
        Ok(Self {
            depth: self.depth + 1,
            ..self.clone()
        })
    }

    pub fn read(&self, markdown: &str) -> Result<Value> {
        let mut tree = Tree::new();
        Import::new(self, &mut tree).run(markdown, tree::ROOT)?;
        tree.tidy();
        Ok(tree.into_value())
    }
}
