use cargohold_contracts::{
    Document, JsxImportArgs, JsxMatch, Result, SyncFunction, Value, document,
};
use cargohold_fields::js::is_truthy;

use super::{
    BlockTag, ListKind, Markdown, Transformer,
    format::{CODE, FoundFormat, Tag, find_format, unescape},
    jsx::{extract_props_from_jsx_props_string, read_tag},
    normalize::{hard_break, normalize},
    pattern::{
        CHECK_LIST, Found, HEADING, LINK, ORDERED_LIST, QUOTE, RULE, TABLE_DIVIDER, TABLE_ROW,
        UNORDERED_LIST, UPLOAD, find, is_match,
    },
    tree::{Id, Kind, Tree, is_space},
};
use crate::ids::object_id;

pub(super) struct Import<'a> {
    markdown: &'a Markdown,
    pub(super) tree: &'a mut Tree,
    pub(super) columns: Vec<usize>,
    tags: Vec<Tag>,
}

enum FoundMatch<'a> {
    Link(Found),
    Block(&'a BlockTag, Found, usize),
}

impl FoundMatch<'_> {
    fn range(&self) -> (usize, usize) {
        match self {
            Self::Link(found) => (found.start, found.end),
            Self::Block(_, found, end) => (found.start, *end),
        }
    }
}

fn without_margin(content: &str) -> String {
    if !content.contains('\n') {
        return format!("{}\n", content.strip_prefix("  ").unwrap_or(content));
    }
    let lines = content.split('\n').map(|line| match line {
        "" => Some(line),
        line => line.strip_prefix("  "),
    });
    match lines.collect::<Option<Vec<_>>>() {
        Some(lines) => lines.join("\n"),
        None => content.strip_suffix('\n').unwrap_or(content).into(),
    }
}

impl<'a> Import<'a> {
    pub fn new(markdown: &'a Markdown, tree: &'a mut Tree) -> Self {
        let mut tags: Vec<Tag> = Vec::new();
        for transformer in &*markdown.transformers {
            if let Transformer::Format(tag) = transformer {
                match tags.iter_mut().find(|own| own.mark == tag.mark) {
                    Some(own) => *own = *tag,
                    None => tags.push(*tag),
                }
            }
        }
        Self {
            markdown,
            tree,
            columns: Vec::new(),
            tags,
        }
    }

    pub fn run(mut self, markdown: &str, container: Id) -> Result<()> {
        let lines = normalize(markdown);
        let mut at = 0;
        while let Some(line) = lines.get(at) {
            match self.multiline(&lines[at..], container)? {
                Some(count) => at += count,
                None => {
                    self.line(line, container)?;
                    at += 1;
                }
            }
        }
        for child in self.tree.children(container).to_vec() {
            if self.tree.is_empty_paragraph(child) && self.tree.children(container).len() > 1 {
                self.tree.detach(child);
            } else {
                self.tree.split_tabs(child);
            }
        }
        Ok(())
    }

    fn multiline(&mut self, lines: &[String], container: Id) -> Result<Option<usize>> {
        let markdown = self.markdown;
        for transformer in &*markdown.transformers {
            let Transformer::Block(block) = transformer else {
                continue;
            };
            let Some(opening) = find(&block.start, &lines[0]) else {
                continue;
            };
            if block.end.is_none() {
                return self.tag(block, &opening, lines, container);
            }
            if let Some(count) = self.fence(block, &opening, lines, container)? {
                return Ok(Some(count));
            }
        }
        Ok(None)
    }

    fn block_fields(
        &self,
        block: &BlockTag,
        children: String,
        props: &str,
        open_match: JsxMatch,
        close_match: Option<JsxMatch>,
    ) -> Result<Option<Document>> {
        let Some(import) = &block.jsx.import else {
            return Ok(None);
        };
        let inside = self.markdown.inside()?;
        let fields = import.call(JsxImportArgs {
            children,
            close_match,
            markdown_to_lexical: SyncFunction::new(move |text: String| inside.read(&text)),
            open_match,
            props: extract_props_from_jsx_props_string(props)?,
        })?;
        Ok(fields.map(|mut fields| {
            fields.insert("blockType".into(), block.slug.clone().into());
            if !is_truthy(fields.get("id")) {
                fields.insert("id".into(), object_id().into());
            }
            fields
        }))
    }

    fn append_block(&mut self, fields: Document, container: Id) {
        let block = self.tree.leaf(document! {
            "type": "block",
            "fields": fields,
            "format": "",
            "version": 1,
        });
        self.tree.append(container, block);
    }

    fn append_markdown(&mut self, markdown: &str, container: Id, most: usize) -> Result<()> {
        let mut state = self.markdown.inside()?.read(markdown)?;
        if let Some(children) = state["root"]["children"].as_array_mut() {
            for child in children.iter_mut().take(most) {
                if let Some(child) = self.tree.parse(child.take()) {
                    self.tree.append(container, child);
                }
            }
        }
        Ok(())
    }

    fn tag(
        &mut self,
        block: &BlockTag,
        opening: &Found,
        lines: &[String],
        container: Id,
    ) -> Result<Option<usize>> {
        let tag = read_tag(lines, opening.end)?;
        let content = if block.jsx.do_not_trim_children {
            let content = tag.content.strip_suffix('\n');
            content.unwrap_or(&tag.content).into()
        } else {
            without_margin(&tag.content)
        };
        let open_match = opening.in_line(&lines[0]);
        let Some(fields) = self.block_fields(block, content, &tag.props, open_match, None)? else {
            return Ok(None);
        };
        if opening.start > 0 {
            self.append_markdown(&lines[0][..opening.start], container, 1)?;
        }
        self.append_block(fields, container);
        if !tag.after.is_empty() {
            self.append_markdown(&tag.after, container, usize::MAX)?;
        }
        Ok(Some(tag.last_line + 1))
    }

    fn fence(
        &mut self,
        block: &BlockTag,
        opening: &Found,
        lines: &[String],
        container: Id,
    ) -> Result<Option<usize>> {
        let is_optional = block.jsx.custom_end_regex.as_ref();
        let is_optional = is_optional.is_some_and(|end| end.is_optional());
        let mut last = 0;
        let closing = loop {
            let Some(line) = lines.get(last) else {
                return Ok(None);
            };
            match block.end.as_ref().and_then(|end| find(end, line)) {
                None if is_optional && last + 1 == lines.len() => break None,
                Some(closing) if last > 0 || closing.start != opening.start => break Some(closing),
                _ => last += 1,
            }
        };

        let opened = opening.end - opening.start;
        let closed = closing.as_ref().map(|closing| closing.end - closing.start);
        let without_end = |line: &str| {
            let end = closed.map_or(line.len(), |closed| line.len() - closed);
            line.get(..end).unwrap_or_default().to_string()
        };
        let first = |line: &str| line.get(opened..).unwrap_or_default().to_string();
        let content: Vec<_> = if last == 0 {
            vec![first(&without_end(&lines[0]))]
        } else {
            let between = lines[1..last].iter().cloned();
            [first(&lines[0])]
                .into_iter()
                .chain(between)
                .chain([without_end(&lines[last])])
                .collect()
        };
        let mut content = content.join("\n");
        if !block.jsx.do_not_trim_children {
            content = content.trim_matches(is_space).into();
        }
        let props = opening.group(1).trim_matches(is_space);
        let open_match = opening.in_line(&lines[0]);
        let close_match = closing.map(|closing| closing.in_line(&lines[last]));
        let fields = self.block_fields(block, content, props, open_match, close_match)?;
        Ok(fields.map(|fields| {
            self.append_block(fields, container);
            last + 1
        }))
    }

    fn line(&mut self, line: &str, container: Id) -> Result<()> {
        let text = self.tree.text(line, 0);
        let paragraph = self.tree.paragraph();
        self.tree.append(paragraph, text);
        self.tree.append(container, paragraph);

        let markdown = self.markdown;
        for transformer in &*markdown.transformers {
            let pattern = match transformer {
                Transformer::Heading(_) => &HEADING,
                Transformer::List(ListKind::Bullet) => &UNORDERED_LIST,
                Transformer::List(ListKind::Check) => &CHECK_LIST,
                Transformer::List(ListKind::Number) => &ORDERED_LIST,
                Transformer::Quote => &QUOTE,
                Transformer::Rule => &RULE,
                Transformer::Table => &TABLE_ROW,
                Transformer::Upload => &UPLOAD,
                _ => continue,
            };
            let Some(found) = find(pattern, line) else {
                continue;
            };
            if matches!(transformer, Transformer::Heading(levels) if !levels.contains(&found.group(1).len()))
            {
                continue;
            }
            let rest = line.get(found.end - found.start..).unwrap_or_default();
            self.tree.set(text, "text", rest);
            match transformer {
                Transformer::Heading(_) => {
                    let own = document! { "tag": format!("h{}", found.group(1).len()) };
                    let heading = self.tree.element(Kind::Element, "heading", own);
                    self.tree.append(heading, text);
                    self.tree.replace(paragraph, heading);
                }
                Transformer::List(kind) => self.list(*kind, paragraph, text, &found),
                Transformer::Quote => self.quote(paragraph, text),
                Transformer::Rule => {
                    let rule = document! { "type": "horizontalrule", "version": 1 };
                    let rule = self.tree.leaf(rule);
                    self.tree.replace(paragraph, rule);
                }
                Transformer::Table => self.table(paragraph, found.group(0))?,
                _ => self.upload(paragraph, &found),
            }
            break;
        }
        self.format(text)?;
        if self.tree.parent(paragraph).is_some() && !line.is_empty() {
            self.join_previous(paragraph);
        }
        Ok(())
    }

    fn quote(&mut self, paragraph: Id, text: Id) {
        let previous = self.tree.previous(paragraph);
        match previous.filter(|id| self.tree.kind(*id) == Kind::Quote) {
            Some(previous) => {
                self.append_line_break(previous);
                self.tree.append(previous, text);
                self.tree.detach(paragraph);
            }
            None => {
                let quote = self.tree.element(Kind::Quote, "quote", Document::new());
                self.tree.append(quote, text);
                self.tree.replace(paragraph, quote);
            }
        }
    }

    fn upload(&mut self, paragraph: Id, found: &Found) {
        let value = found.group(2);
        let is_number = value.bytes().all(|byte| byte.is_ascii_digit());
        let id = value.parse::<i64>().ok().filter(|_| is_number);
        let upload = self.tree.leaf(document! {
            "type": "upload",
            "id": object_id(),
            "fields": {},
            "format": "",
            "relationTo": found.group(1),
            "value": id.map_or_else(|| Value::from(value), Value::from),
            "version": 1,
        });
        self.tree.replace(paragraph, upload);
    }

    fn cells(&mut self, line: &str) -> Result<Option<Vec<Id>>> {
        let Some(row) = find(&TABLE_ROW, line) else {
            return Ok(None);
        };
        let cells = row.group(1).split('|').map(|text| self.cell(text));
        cells.collect::<Result<_>>().map(Some)
    }

    fn cell(&mut self, text: &str) -> Result<Id> {
        let own = document! {
            "backgroundColor": null,
            "colSpan": 1,
            "headerState": 0,
            "rowSpan": 1,
        };
        let cell = self.tree.element(Kind::Element, "tablecell", own);
        let text = text.replace("\\n", "\n");
        Import::new(self.markdown, self.tree).run(&text, cell)?;
        Ok(cell)
    }

    fn table(&mut self, paragraph: Id, line: &str) -> Result<()> {
        let is_table = |tree: &Tree, id: &Id| tree.kind(*id) == Kind::Table;
        let above = self.tree.previous(paragraph);
        if is_match(&TABLE_DIVIDER, line) {
            let table = above.filter(|id| is_table(self.tree, id));
            let row = table.and_then(|table| self.tree.children(table).last().copied());
            if let Some(row) = row {
                for cell in self.tree.children(row).to_vec() {
                    self.tree.set(cell, "headerState", 1);
                }
                self.tree.detach(paragraph);
            }
            return Ok(());
        }
        let Some(cells) = self.cells(line)? else {
            return Ok(());
        };
        let mut rows = vec![cells];
        let mut above = above;
        while let Some(id) = above.filter(|id| self.tree.kind(*id) == Kind::Paragraph) {
            let [only] = *self.tree.children(id) else {
                break;
            };
            if self.tree.kind(only) != Kind::Text {
                break;
            }
            let text = self.tree.word(only, "text").to_string();
            let Some(cells) = self.cells(&text)? else {
                break;
            };
            rows.insert(0, cells);
            above = self.tree.previous(id);
            self.tree.detach(id);
        }

        let width = rows.iter().map(Vec::len).max().unwrap_or_default();
        let mut finished = Vec::new();
        for mut cells in rows {
            while cells.len() < width {
                cells.push(self.cell("")?);
            }
            let row = self
                .tree
                .element(Kind::Element, "tablerow", Document::new());
            for cell in cells {
                self.tree.append(row, cell);
            }
            finished.push(row);
        }
        let above = self.tree.previous(paragraph);
        let above = above.filter(|id| is_table(self.tree, id)).filter(|table| {
            let first = self.tree.children(*table).first();
            first.is_some_and(|row| self.tree.children(*row).len() == width)
        });
        let table = match above {
            Some(table) => {
                self.tree.detach(paragraph);
                table
            }
            None => {
                let table = self.tree.element(Kind::Table, "table", Document::new());
                self.tree.replace(paragraph, table);
                table
            }
        };
        for row in finished {
            self.tree.append(table, row);
        }
        Ok(())
    }

    fn append_line_break(&mut self, target: Id) {
        let mut marker = None;
        let last = self.tree.children(target).last().copied();
        if let Some(last) = last.filter(|id| self.tree.kind(*id) == Kind::Text) {
            let text = self.tree.word(last, "text").to_string();
            if let Some((text, own)) = hard_break(&text) {
                marker = Some(own.to_string());
                self.tree.set(last, "text", text);
            } else if text.len() >= 2
                && text.bytes().all(|byte| byte == b' ')
                && self.has_words_in_last_line(target)
            {
                self.tree.set(last, "text", "");
                marker = Some(text);
            }
        }
        let line_break = self.tree.line_break(marker);
        self.tree.append(target, line_break);
    }

    fn has_words_in_last_line(&self, target: Id) -> bool {
        let children = self.tree.children(target).iter().rev().skip(1);
        let mut children = children.take_while(|id| self.tree.kind(**id) != Kind::LineBreak);
        children.any(|id| self.tree.has_words(*id))
    }

    fn join_previous(&mut self, paragraph: Id) {
        let Some(previous) = self.tree.previous(paragraph) else {
            return;
        };
        let target = match self.tree.kind(previous) {
            Kind::Paragraph | Kind::Quote => Some(previous),
            Kind::List => self.tree.last_item(previous),
            _ => None,
        };
        if let Some(target) = target.filter(|target| self.tree.has_text(*target)) {
            self.append_line_break(target);
            for child in self.tree.children(paragraph).to_vec() {
                self.tree.append(target, child);
            }
            self.tree.detach(paragraph);
        }
    }

    fn find_match(&self, text: &str) -> Result<Option<FoundMatch<'a>>> {
        let mut best: Option<FoundMatch<'a>> = None;
        for transformer in &*self.markdown.transformers {
            let found = match transformer {
                Transformer::Link => find(&LINK, text).map(FoundMatch::Link),
                Transformer::InlineBlock(block) => match find(&block.start, text) {
                    Some(opening) => {
                        let tag = read_tag(&[text], opening.end)?;
                        Some(FoundMatch::Block(block, opening, tag.end))
                    }
                    None => None,
                },
                _ => None,
            };
            let Some(found) = found else {
                continue;
            };
            let (start, end) = found.range();
            let is_better = best.as_ref().is_none_or(|best| {
                let best = best.range();
                start < best.0 && (end > best.1 || end <= best.0)
            });
            if is_better {
                best = Some(found);
            }
        }
        Ok(best)
    }

    fn format(&mut self, text: Id) -> Result<()> {
        let mut open = vec![text];
        while let Some(id) = open.pop() {
            let text = self.tree.word(id, "text").to_string();
            let mut format = find_format(&text, &self.tags);
            let mut found = self.find_match(&text)?;
            if let (Some(own), Some(other)) = (&format, &found) {
                let (start, end) = other.range();
                let is_format_first = if own.format == CODE {
                    start > own.start || end < own.end
                } else {
                    own.start <= start && own.end >= end || start > own.end
                };
                if is_format_first {
                    found = None;
                } else {
                    format = None;
                }
            }
            if let Some(format) = format {
                self.apply_format(id, &text, format, &mut open);
            } else if let Some(found) = found {
                self.apply_match(id, &text, &found, &mut open)?;
            } else {
                self.tree.set(id, "text", unescape(&text));
            }
        }
        Ok(())
    }

    fn cut(&mut self, id: Id, (start, end): (usize, usize), open: &mut Vec<Id>) -> Id {
        let parts = self.tree.split(id, &[start, end]);
        let own = if start == 0 { 0 } else { 1 };
        let part = parts.get(own).copied().unwrap_or(id);
        open.extend(parts.into_iter().filter(|other| *other != part));
        part
    }

    fn apply_format(&mut self, id: Id, text: &str, found: FoundFormat, open: &mut Vec<Id>) {
        let part = if found.start == 0 && found.end == text.len() {
            id
        } else {
            self.cut(id, (found.start, found.end), open)
        };
        let format = self.tree.format(part) | found.format;
        self.tree.set(part, "text", found.content);
        self.tree.set(part, "format", format);
        if format & CODE == 0 {
            open.push(part);
        }
    }

    fn apply_match(
        &mut self,
        id: Id,
        line: &str,
        found: &FoundMatch<'_>,
        open: &mut Vec<Id>,
    ) -> Result<()> {
        let part = self.cut(id, found.range(), open);
        match found {
            FoundMatch::Link(found) => {
                let link = self.tree.element(
                    Kind::Element,
                    "link",
                    document! {
                        "fields": {
                            "linkType": "custom",
                            "newTab": false,
                            "url": found.group(2),
                        },
                        "id": object_id(),
                    },
                );
                let text = self.tree.text(found.group(1), self.tree.format(part));
                self.tree.append(link, text);
                self.tree.replace(part, link);
                open.push(text);
            }
            FoundMatch::Block(block, opening, _) => {
                let text = self.tree.word(part, "text").to_string();
                let tag = read_tag(&[&text], opening.end - opening.start)?;
                let open_match = opening.in_line(line);
                let fields = self.block_fields(block, tag.content, &tag.props, open_match, None)?;
                match fields {
                    Some(fields) => {
                        let block = self.tree.leaf(document! {
                            "type": "inlineBlock",
                            "fields": fields,
                            "version": 1,
                        });
                        self.tree.replace(part, block);
                    }
                    None => self.tree.set(part, "text", unescape(&text)),
                }
            }
        }
        Ok(())
    }
}
