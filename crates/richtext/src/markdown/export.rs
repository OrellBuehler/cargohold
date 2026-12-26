use cargohold_contracts::{
    Document, Error, JsxExport, JsxExportArgs, Result, SyncFunction, Value, js_number,
};
use cargohold_fields::js::{is_truthy, to_text};

use super::{
    BlockTag, ListKind, Markdown, Transformer,
    format::{CODE, Tag},
    jsx::props_to_jsx_string,
    pattern::{LIST_NUMBER, find},
    tree::{is_blank_line, is_space, whole},
};
use crate::url::sanitize_url;

const FORMAT_NAMES: [(&str, i64); 11] = [
    ("bold", 1),
    ("italic", 2),
    ("strikethrough", 4),
    ("underline", 8),
    ("code", 16),
    ("subscript", 32),
    ("superscript", 64),
    ("highlight", 128),
    ("lowercase", 256),
    ("uppercase", 512),
    ("capitalize", 1024),
];

fn kind(node: &Value) -> &str {
    word(node, "type")
}

fn word<'a>(node: &'a Value, name: &str) -> &'a str {
    let word = node.get(name).and_then(Value::as_str);
    word.unwrap_or_default()
}

fn children(node: &Value) -> &[Value] {
    let children = node.get("children").and_then(Value::as_array);
    children.map_or(&[], Vec::as_slice)
}

fn is_text(node: &Value) -> bool {
    matches!(kind(node), "text" | "tab")
}

fn is_empty_paragraph(node: &Value) -> bool {
    kind(node) == "paragraph"
        && match children(node) {
            [] => true,
            [only] => is_text(only) && is_blank_line(word(only, "text")),
            _ => false,
        }
}

fn has_format(node: Option<&Value>, format: i64) -> bool {
    let node = node.filter(|node| is_text(node));
    let own = node.and_then(|node| node.get("format")?.as_i64());
    own.unwrap_or_default() & format != 0
}

fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

fn shows_format(node: Option<&Value>, format: i64) -> bool {
    has_format(node, format) && !node.is_some_and(|node| is_blank(word(node, "text")))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(char) = chars.next() {
        let next = chars.peek();
        let as_number = match char {
            '[' | ']' => true,
            '<' => next.is_none_or(|next| !is_space(*next)),
            '&' => next.is_none_or(|next| *next == '#'),
            _ => false,
        };
        if as_number {
            out += &format!("&#{};", u32::from(char));
            continue;
        }
        if "*_`~\\".contains(char) {
            out.push('\\');
        }
        out.push(char);
    }
    out
}

fn code_span(text: &str) -> String {
    let longest = text.split(|char| char != '`').map(str::len).max();
    let fence = "`".repeat(longest.unwrap_or_default() + 1);
    let is_padded = text.is_empty()
        || text.contains('`')
        || text.starts_with(is_space) && text.ends_with(is_space);
    if is_padded {
        format!("{fence} {text} {fence}")
    } else {
        format!("{fence}{text}{fence}")
    }
}

fn hard_break(node: &Value) -> &str {
    let state = node.get("$").map(|state| word(state, "mdHardLineBreak"));
    let is_marker = |marker: &&str| {
        *marker == "\\" || marker.len() >= 2 && marker.bytes().all(|byte| byte == b' ')
    };
    state.filter(is_marker).unwrap_or_default()
}

fn list_marker(node: &Value) -> &str {
    let state = node.get("$").map(|state| word(state, "mdListMarker"));
    let state = state.filter(|marker| matches!(*marker, "-" | "*" | "+"));
    state.unwrap_or("-")
}

fn is_simple(node: &Value) -> bool {
    let detail = node.get("detail").and_then(Value::as_i64);
    kind(node) == "text" && word(node, "mode") == "normal" && detail.unwrap_or_default() & 2 == 0
}

fn children_mut(node: &mut Value) -> Option<&mut Vec<Value>> {
    node.get_mut("children").and_then(Value::as_array_mut)
}

fn can_join(one: &Value, other: &Value) -> bool {
    kind(one) == "list" && kind(other) == "list" && word(one, "listType") == word(other, "listType")
}

fn join_lists(list: &mut Value, other: Value) {
    let Some(items) = children_mut(list) else {
        return;
    };
    let Value::Object(mut other) = other else {
        return;
    };
    let Some(Value::Array(others)) = other.remove("children") else {
        return;
    };
    let mut others = others.into_iter().peekable();
    if let (Some(last), Some(first)) = (items.last_mut(), others.peek_mut())
        && let ([last], [first]) = (
            children_mut(last).map_or(&mut [][..], Vec::as_mut_slice),
            children_mut(first).map_or(&mut [][..], Vec::as_mut_slice),
        )
        && can_join(last, first)
    {
        join_lists(last, first.take());
        others.next();
    }
    items.extend(others);
}

fn number(node: &Value, name: &str, default: f64) -> f64 {
    let number = match node.get(name) {
        Some(Value::String(text)) if !text.contains(is_space) => serde_json::from_str(text).ok(),
        value => value.and_then(Value::as_f64),
    };
    number.unwrap_or(default)
}

fn bits(node: &Value, name: &str, names: &[(&str, i64)]) -> Value {
    let own = word(node, name);
    let named = names.iter().find(|(name, _)| *name == own);
    named.map_or_else(
        || js_number(number(node, name, 0.0)),
        |(_, bit)| (*bit).into(),
    )
}

fn settle(node: &mut Value) {
    match kind(node) {
        "text" | "tab" => {
            node["format"] = bits(node, "format", &FORMAT_NAMES);
            node["detail"] = bits(node, "detail", &[("directionless", 1), ("unmergeable", 2)]);
            node["style"] = word(node, "style").into();
            if !matches!(word(node, "mode"), "token" | "segmented") {
                node["mode"] = "normal".into();
            }
        }
        "list" => {
            node["listType"] = match word(node, "listType") {
                "bullet" | "ul" => "bullet",
                "check" => "check",
                _ => "number",
            }
            .into();
            node["start"] = js_number(number(node, "start", 1.0));
        }
        "listitem" => {
            node["checked"] = (node.get("checked") == Some(&Value::Bool(true))).into();
        }
        "tablecell" => node["headerState"] = js_number(number(node, "headerState", 0.0)),
        _ => {}
    }
}

fn tidy(node: &mut Value) {
    let Some(own) = children_mut(node) else {
        return;
    };
    for mut child in std::mem::take(own) {
        settle(&mut child);
        if is_simple(&child) {
            if word(&child, "text").is_empty() {
                continue;
            }
            if let Some(last) = own.last_mut()
                && is_simple(last)
                && ["format", "style"]
                    .iter()
                    .all(|name| last.get(name) == child.get(name))
            {
                last["text"] = [word(last, "text"), word(&child, "text")].concat().into();
                continue;
            }
        }
        let had_children = !children(&child).is_empty();
        tidy(&mut child);
        if let Some(last) = own.last_mut()
            && can_join(last, &child)
        {
            join_lists(last, child);
            continue;
        }
        let is_link = matches!(kind(&child), "link" | "autolink");
        if !(is_link && had_children && children(&child).is_empty()) {
            own.push(child);
        }
    }
}

struct Export<'a> {
    markdown: &'a Markdown,
    tags: Vec<Tag>,
}

impl Markdown {
    pub fn write(&self, state: &Value) -> Result<String> {
        let mut tags = Vec::new();
        for transformer in &*self.transformers {
            if let Transformer::Format(tag) = transformer
                && tag.format.count_ones() == 1
                && tag.format != CODE
            {
                tags.push(*tag);
            }
        }
        let export = Export {
            markdown: self,
            tags,
        };
        let Some(root) = state.get("root").filter(|root| !root.is_null()) else {
            return Ok(String::new());
        };
        if kind(root) != "root" {
            return Err(unknown_kind(kind(root)));
        }
        let mut root = root.clone();
        tidy(&mut root);
        export.blocks(children(&root))
    }

    fn has_list(&self) -> bool {
        self.has(|own| matches!(own, Transformer::List(_)))
    }

    fn has(&self, is_wanted: impl Fn(&Transformer) -> bool) -> bool {
        self.transformers.iter().any(is_wanted)
    }
}

fn unknown_kind(kind: &str) -> Error {
    Error::internal(format!("parseEditorState: type \"{kind}\" + not found"))
}

impl Export<'_> {
    fn blocks(&self, nodes: &[Value]) -> Result<String> {
        let mut out = Vec::new();
        for (at, node) in nodes.iter().enumerate() {
            let Some(text) = self.block(node)? else {
                continue;
            };
            let is_apart =
                at > 0 && !is_empty_paragraph(node) && !is_empty_paragraph(&nodes[at - 1]);
            out.push(if is_apart { format!("\n{text}") } else { text });
        }
        Ok(out.join("\n"))
    }

    fn check(&self, node: &Value) -> Result<()> {
        let kind = kind(node);
        if self.markdown.kinds.contains(kind) {
            return Ok(());
        }
        Err(unknown_kind(kind))
    }

    fn block(&self, node: &Value) -> Result<Option<String>> {
        self.check(node)?;
        let markdown = self.markdown;
        let is_on = |is_wanted: fn(&Transformer) -> bool| markdown.has(is_wanted);
        let text = match kind(node) {
            "block" => match self.tag(node, false)? {
                Some(text) => text,
                None => self.leaf(node),
            },
            "heading" if is_on(|own| matches!(own, Transformer::Heading(_))) => {
                let tag = word(node, "tag");
                let level = (1..=6).find(|level| tag == format!("h{level}"));
                let mark = "#".repeat(level.unwrap_or(1));
                format!("{mark} {}", self.inline(children(node))?)
            }
            "quote" if is_on(|own| matches!(own, Transformer::Quote)) => {
                let text = self.inline(children(node))?;
                let lines = text.split('\n').map(|line| format!("> {line}"));
                lines.collect::<Vec<_>>().join("\n")
            }
            "list" if markdown.has_list() => self.list(node, 0)?,
            "horizontalrule" => "---".into(),
            "table" if is_on(|own| matches!(own, Transformer::Table)) => self.table(node)?,
            "upload" => self.upload(node),
            "linebreak" | "text" | "tab" => return Ok(None),
            _ if node.get("children").is_some() => self.inline(children(node))?,
            _ => self.leaf(node),
        };
        Ok(Some(text))
    }

    fn leaf(&self, node: &Value) -> String {
        match kind(node) {
            "block" | "inlineBlock" => "Block Field".into(),
            "horizontalrule" => "\n".into(),
            "relationship" => {
                let value = node.get("value");
                let id = match value {
                    Some(Value::Object(document)) => document.get("id"),
                    other => other.filter(|value| !value.is_null() && !value.is_array()),
                };
                let id = id.map_or("undefined".into(), to_text);
                format!("{} relation to {id}", word(node, "relationTo"))
            }
            _ => String::new(),
        }
    }

    fn upload(&self, node: &Value) -> String {
        let value = node.get("value");
        let text = |value: Option<&Value>| value.map_or("undefined".into(), to_text);
        if let Some(file) = value.and_then(Value::as_object)
            && let Some(url) = file.get("url")
        {
            let url = to_text(url);
            let named = |name: &str| file.get(name).filter(|value| is_truthy(Some(value)));
            let mime = named("mimeType").map(to_text);
            if mime.is_some_and(|mime| !mime.starts_with("image")) {
                let name = named("filename").map_or_else(|| url.clone(), to_text);
                return format!("[{name}]({url})");
            }
            let own = node.get("fields").and_then(|fields| fields.get("alt"));
            let alt = own.filter(|alt| is_truthy(Some(alt)));
            let alt = alt.or_else(|| named("alt")).or_else(|| named("filename"));
            return format!("![{}]({url})", alt.map(to_text).unwrap_or_default());
        }
        let id = match value {
            Some(Value::Object(file)) => file.get("id"),
            other => other.filter(|value| !value.is_null() && !value.is_array()),
        };
        format!("![{}:{}]()", text(node.get("relationTo")), text(id))
    }

    fn list(&self, list: &Value, depth: usize) -> Result<String> {
        let list_type = word(list, "listType");
        let start = list.get("start").and_then(Value::as_f64).unwrap_or(1.0);
        let marker = list_marker(list);
        let mut lines = Vec::new();
        let mut number = start;
        for item in children(list)
            .iter()
            .filter(|item| kind(item) == "listitem")
        {
            self.check(item)?;
            if let [only] = children(item)
                && kind(only) == "list"
            {
                let nested = self.list(only, depth + 1)?;
                if !nested.is_empty() {
                    lines.push(nested);
                }
                continue;
            }
            let mut text = self.inline(children(item))?;
            let prefix = if list_type == ListKind::Number.name() {
                format!("{}. ", to_text(&whole(number)))
            } else {
                if let Some(found) = find(&LIST_NUMBER, &text) {
                    text.insert(found.group(1).len(), '\\');
                }
                if list_type == ListKind::Check.name() {
                    let is_checked = is_truthy(item.get("checked"));
                    format!("{marker} [{}] ", if is_checked { 'x' } else { ' ' })
                } else {
                    format!("{marker} ")
                }
            };
            lines.push(format!("{}{prefix}{text}", "    ".repeat(depth)));
            number += 1.0;
        }
        Ok(lines.join("\n"))
    }

    fn table(&self, table: &Value) -> Result<String> {
        let mut lines = Vec::new();
        for row in children(table).iter().filter(|row| kind(row) == "tablerow") {
            let mut cells = Vec::new();
            let mut is_header = false;
            for cell in children(row)
                .iter()
                .filter(|cell| kind(cell) == "tablecell")
            {
                let text = self.blocks(children(cell))?.replace('\n', "\\n");
                cells.push(text.trim_matches(is_space).to_string());
                is_header |= cell.get("headerState").and_then(Value::as_i64) == Some(1);
            }
            lines.push(format!("| {} |", cells.join(" | ")));
            if is_header {
                lines.push(format!("| {} |", vec!["---"; cells.len()].join(" | ")));
            }
        }
        Ok(lines.join("\n"))
    }

    fn tag(&self, node: &Value, is_inline: bool) -> Result<Option<String>> {
        let Some(fields) = node.get("fields").and_then(Value::as_object) else {
            return Ok(None);
        };
        let slug = fields.get("blockType").and_then(Value::as_str);
        let slug = slug.unwrap_or_default();
        for transformer in &*self.markdown.transformers {
            let block = match transformer {
                Transformer::Block(block) if !is_inline => block,
                Transformer::InlineBlock(block) if is_inline => block,
                _ => continue,
            };
            if block.slug.to_lowercase() == slug.to_lowercase()
                && let Some(text) = self.write_tag(block, slug, fields, is_inline)?
            {
                return Ok(Some(text));
            }
        }
        Ok(None)
    }

    fn write_tag(
        &self,
        block: &BlockTag,
        slug: &str,
        fields: &Document,
        is_inline: bool,
    ) -> Result<Option<String>> {
        let Some(export) = &block.jsx.export else {
            return Ok(None);
        };
        let inside = self.markdown.inside()?;
        let exported = export.call(JsxExportArgs {
            fields: fields.clone(),
            lexical_to_markdown: SyncFunction::new(move |state: Value| inside.write(&state)),
        })?;
        let (inner, props) = match exported {
            None => return Ok(None),
            Some(JsxExport::Text(text)) => return Ok(Some(text)),
            Some(JsxExport::Tag { children, props }) => (children.unwrap_or_default(), props),
        };
        let mut opening = format!("<{slug}");
        if !props.is_empty() {
            opening.push(' ');
            opening += &props_to_jsx_string(&props);
        }
        if inner.is_empty() {
            return Ok(Some(opening + "/>"));
        }
        if is_inline {
            return Ok(Some(format!("{opening}>{inner}</{slug}>")));
        }
        let is_single = !inner.contains('\n');
        let lines = inner.split('\n').map(|line| {
            let has_margin = !block.jsx.do_not_trim_children && (is_single || !line.is_empty());
            format!("{}{line}\n", if has_margin { "  " } else { "" })
        });
        let lines: String = lines.collect();
        Ok(Some(format!("{opening}>\n{lines}</{slug}>")))
    }

    fn inline(&self, nodes: &[Value]) -> Result<String> {
        self.inline_inside(nodes, &mut Vec::new(), &[])
    }

    fn inline_inside(
        &self,
        nodes: &[Value],
        open: &mut Vec<Tag>,
        locked: &[Tag],
    ) -> Result<String> {
        let mut out = String::new();
        for (at, node) in nodes.iter().enumerate() {
            self.check(node)?;
            match kind(node) {
                "link" | "autolink"
                    if self.markdown.has(|own| matches!(own, Transformer::Link)) =>
                {
                    let locked: Vec<_> = locked.iter().chain(&*open).copied().collect();
                    let text = self.inline_inside(children(node), open, &locked)?;
                    let url = link_url(node).replace('(', "%28").replace(')', "%29");
                    out += &format!("[{text}]({url})");
                }
                "inlineBlock" => {
                    let tag = self.tag(node, true)?;
                    out += &tag.unwrap_or_else(|| self.leaf(node));
                }
                "linebreak" => {
                    out += hard_break(node);
                    out.push('\n');
                }
                "text" | "tab" => {
                    let previous = at.checked_sub(1).and_then(|at| nodes.get(at));
                    out += &self.text(node, previous, nodes.get(at + 1), open, locked);
                }
                _ if node.get("children").is_some() => {
                    out += &self.inline_inside(children(node), open, locked)?;
                }
                _ => out += &self.leaf(node),
            }
        }
        Ok(out)
    }

    fn text(
        &self,
        node: &Value,
        previous: Option<&Value>,
        next: Option<&Value>,
        open: &mut Vec<Tag>,
        locked: &[Tag],
    ) -> String {
        let text = word(node, "text");
        let is_code = has_format(Some(node), CODE);
        let written = if is_code {
            code_span(text)
        } else {
            escape(text)
        };
        let (leading, rest) = if is_code {
            ("", &*written)
        } else {
            let rest = written.trim_start_matches(is_space);
            (&written[..written.len() - rest.len()], rest)
        };
        let inner = if is_code {
            rest
        } else {
            rest.trim_end_matches(is_space)
        };
        let trailing = &rest[inner.len()..];

        let mut opening = String::new();
        let mut applied = 0;
        for tag in &self.tags {
            if inner.is_empty()
                || applied & tag.format != 0
                || !shows_format(Some(node), tag.format)
            {
                continue;
            }
            applied |= tag.format;
            let is_open = open.iter().any(|own| own.mark == tag.mark);
            if !shows_format(previous, tag.format) || !is_open {
                open.push(*tag);
                opening += tag.mark;
            }
        }

        let mut before = String::new();
        let mut after = String::new();
        let first = open
            .iter()
            .position(|tag| !has_format(Some(node), tag.format) || !has_format(next, tag.format));
        if let Some(first) = first {
            let is_in_node = has_format(Some(node), open[first].format);
            let is_in_next = has_format(next, open[first].format);
            for at in (first..open.len()).rev() {
                let tag = open[at];
                if locked.iter().any(|own| own.mark == tag.mark) {
                    continue;
                }
                if !is_in_node {
                    before += tag.mark;
                } else if !is_in_next {
                    after += tag.mark;
                }
                open.pop();
            }
        }
        if inner.is_empty() {
            return before + &written;
        }
        format!("{before}{leading}{opening}{inner}{after}{trailing}")
    }
}

fn link_url(node: &Value) -> String {
    let fields = node.get("fields").unwrap_or(&Value::Null);
    if word(fields, "linkType") != "internal" {
        return sanitize_url(word(fields, "url"));
    }
    match fields.get("doc").and_then(|doc| doc.get("frontendURL")) {
        Some(url) => sanitize_url(url.as_str().unwrap_or_default()),
        None => {
            tracing::warn!(
                "found an internal link without a frontend URL while writing Markdown, so the link will have an empty href"
            );
            String::new()
        }
    }
}
