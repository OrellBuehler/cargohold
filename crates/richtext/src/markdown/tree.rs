use cargohold_contracts::{Document, Value, document, json};

pub(super) type Id = usize;

pub(super) const ROOT: Id = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Element,
    Item,
    Leaf,
    LineBreak,
    List,
    Paragraph,
    Quote,
    Tab,
    Table,
    Text,
}

#[derive(Debug)]
struct Node {
    kind: Kind,
    data: Document,
    parent: Option<Id>,
    children: Vec<Id>,
}

#[derive(Debug)]
pub(super) struct Tree {
    nodes: Vec<Node>,
}

pub(super) fn is_space(char: char) -> bool {
    char.is_whitespace() && char != '\u{85}' || char == '\u{feff}'
}

pub(super) fn is_blank_line(text: &str) -> bool {
    text.chars().count() <= 3 && text.chars().all(is_space)
}

impl Tree {
    pub fn new() -> Self {
        let mut tree = Self { nodes: Vec::new() };
        tree.element(Kind::Element, "root", Document::new());
        tree
    }

    fn add(&mut self, kind: Kind, data: Document) -> Id {
        self.nodes.push(Node {
            kind,
            data,
            parent: None,
            children: Vec::new(),
        });
        self.nodes.len() - 1
    }

    pub fn element(&mut self, kind: Kind, name: &str, own: Document) -> Id {
        let mut data = document! {
            "type": name,
            "children": [],
            "direction": null,
            "format": "",
            "indent": 0,
            "version": 1,
        };
        data.extend(own);
        self.add(kind, data)
    }

    pub fn leaf(&mut self, data: Document) -> Id {
        self.add(Kind::Leaf, data)
    }

    pub fn paragraph(&mut self) -> Id {
        let own = document! { "textFormat": 0, "textStyle": "" };
        self.element(Kind::Paragraph, "paragraph", own)
    }

    pub fn list(&mut self, kind: &str, start: Value) -> Id {
        let tag = if kind == "number" { "ol" } else { "ul" };
        let own = document! { "listType": kind, "start": start, "tag": tag };
        self.element(Kind::List, "list", own)
    }

    pub fn item(&mut self, is_checked: bool) -> Id {
        let own = document! { "checked": is_checked, "value": 1 };
        self.element(Kind::Item, "listitem", own)
    }

    pub fn text(&mut self, text: &str, format: i64) -> Id {
        let data = document! {
            "type": "text",
            "detail": 0,
            "format": format,
            "mode": "normal",
            "style": "",
            "text": text,
            "version": 1,
        };
        self.add(Kind::Text, data)
    }

    fn tab(&mut self) -> Id {
        let data = document! {
            "type": "tab",
            "detail": 2,
            "format": 0,
            "mode": "normal",
            "style": "",
            "text": "\t",
            "version": 1,
        };
        self.add(Kind::Tab, data)
    }

    pub fn line_break(&mut self, marker: Option<String>) -> Id {
        let mut data = document! { "type": "linebreak", "version": 1 };
        if let Some(marker) = marker {
            data.insert("$".into(), json!({ "mdHardLineBreak": marker }));
        }
        self.add(Kind::LineBreak, data)
    }

    pub fn parse(&mut self, value: Value) -> Option<Id> {
        let Value::Object(mut data) = value else {
            return None;
        };
        let children = data.get_mut("children").map(Value::take);
        let kind = match data.get("type")?.as_str()? {
            "linebreak" => Kind::LineBreak,
            "list" => Kind::List,
            "listitem" => Kind::Item,
            "paragraph" => Kind::Paragraph,
            "quote" => Kind::Quote,
            "tab" => Kind::Tab,
            "table" => Kind::Table,
            "text" => Kind::Text,
            _ if children.is_some() => Kind::Element,
            _ => Kind::Leaf,
        };
        let id = self.add(kind, data);
        if let Some(Value::Array(children)) = children {
            for child in children {
                if let Some(child) = self.parse(child) {
                    self.append(id, child);
                }
            }
        }
        Some(id)
    }

    pub fn kind(&self, id: Id) -> Kind {
        self.nodes[id].kind
    }

    pub fn data(&mut self, id: Id) -> &mut Document {
        &mut self.nodes[id].data
    }

    pub fn word(&self, id: Id, name: &str) -> &str {
        let word = self.nodes[id].data.get(name);
        word.and_then(Value::as_str).unwrap_or_default()
    }

    pub fn set(&mut self, id: Id, name: &str, value: impl Into<Value>) {
        self.nodes[id].data.insert(name.into(), value.into());
    }

    pub fn format(&self, id: Id) -> i64 {
        let format = self.nodes[id].data.get("format");
        format.and_then(Value::as_i64).unwrap_or_default()
    }

    pub fn parent(&self, id: Id) -> Option<Id> {
        self.nodes[id].parent
    }

    pub fn children(&self, id: Id) -> &[Id] {
        &self.nodes[id].children
    }

    fn index(&self, id: Id) -> Option<(Id, usize)> {
        let parent = self.nodes[id].parent?;
        let at = self.nodes[parent]
            .children
            .iter()
            .rposition(|one| *one == id)?;
        Some((parent, at))
    }

    pub fn previous(&self, id: Id) -> Option<Id> {
        let (parent, at) = self.index(id)?;
        Some(self.nodes[parent].children[at.checked_sub(1)?])
    }

    pub fn detach(&mut self, id: Id) {
        if let Some((parent, at)) = self.index(id) {
            self.nodes[parent].children.remove(at);
            self.nodes[id].parent = None;
        }
    }

    pub fn append(&mut self, parent: Id, id: Id) {
        self.detach(id);
        self.nodes[id].parent = Some(parent);
        self.nodes[parent].children.push(id);
    }

    pub fn insert_before(&mut self, next: Id, id: Id) {
        self.detach(id);
        if let Some((parent, at)) = self.index(next) {
            self.nodes[id].parent = Some(parent);
            self.nodes[parent].children.insert(at, id);
        }
    }

    pub fn insert_after(&mut self, previous: Id, id: Id) {
        self.detach(id);
        if let Some((parent, at)) = self.index(previous) {
            self.nodes[id].parent = Some(parent);
            self.nodes[parent].children.insert(at + 1, id);
        }
    }

    pub fn replace(&mut self, old: Id, id: Id) {
        self.insert_before(old, id);
        self.detach(old);
    }

    pub fn split(&mut self, id: Id, offsets: &[usize]) -> Vec<Id> {
        let text = self.word(id, "text").to_string();
        let format = self.format(id);
        let mut parts = Vec::new();
        let mut start = 0;
        for end in offsets.iter().copied().chain([text.len()]) {
            if end > start {
                parts.push(&text[start..end]);
                start = end;
            }
        }
        let Some((first, others)) = parts.split_first() else {
            return Vec::new();
        };
        self.set(id, "text", *first);
        let mut ids = vec![id];
        for part in others {
            let next = self.text(part, format);
            self.insert_after(ids[ids.len() - 1], next);
            ids.push(next);
        }
        ids
    }

    pub fn is_empty_paragraph(&self, id: Id) -> bool {
        self.kind(id) == Kind::Paragraph
            && match self.children(id) {
                [] => true,
                [only] => {
                    matches!(self.kind(*only), Kind::Text | Kind::Tab)
                        && is_blank_line(self.word(*only, "text"))
                }
                _ => false,
            }
    }

    pub fn has_text(&self, id: Id) -> bool {
        match self.kind(id) {
            Kind::Tab | Kind::LineBreak => true,
            Kind::Text => !self.word(id, "text").is_empty(),
            Kind::Leaf => self.word(id, "type") != "upload",
            _ => self.children(id).iter().any(|child| self.has_text(*child)),
        }
    }

    pub fn has_words(&self, id: Id) -> bool {
        match self.kind(id) {
            Kind::Tab | Kind::LineBreak => false,
            Kind::Text => !self.word(id, "text").chars().all(is_space),
            Kind::Leaf => self.has_text(id),
            _ => self.children(id).iter().any(|child| self.has_words(*child)),
        }
    }

    pub fn last_item(&self, list: Id) -> Option<Id> {
        let mut id = *self.children(list).last()?;
        while let Some(last) = self.children(id).last() {
            id = *last;
        }
        while self.kind(id) != Kind::Item {
            id = self.parent(id)?;
        }
        Some(id)
    }

    pub fn is_nested_list(&self, item: Id) -> bool {
        self.kind(item) == Kind::Item && self.nested_list(item).is_some()
    }

    pub fn nested_list(&self, item: Id) -> Option<Id> {
        let first = *self.children(item).first()?;
        (self.kind(first) == Kind::List).then_some(first)
    }

    fn texts_in(&self, id: Id) -> Vec<Id> {
        let mut found = Vec::new();
        let mut open = vec![id];
        while let Some(id) = open.pop() {
            if self.kind(id) == Kind::Text {
                found.push(id);
            }
            open.extend(self.children(id).iter().rev());
        }
        found
    }

    pub fn split_tabs(&mut self, id: Id) {
        for id in self.texts_in(id) {
            let text = self.word(id, "text").to_string();
            if !text.contains('\t') {
                continue;
            }
            let format = self.format(id);
            for (at, part) in text.split('\t').enumerate() {
                if at > 0 {
                    let tab = self.tab();
                    self.insert_before(id, tab);
                }
                if !part.is_empty() {
                    let part = self.text(part, format);
                    self.insert_before(id, part);
                }
            }
            self.detach(id);
        }
    }

    fn can_merge(&self, one: Id, other: Id) -> bool {
        self.kind(one) == Kind::Text
            && self.kind(other) == Kind::Text
            && self.format(one) == self.format(other)
            && self.word(one, "style") == self.word(other, "style")
    }

    fn merge_texts(&mut self, id: Id) {
        let mut children: Vec<Id> = Vec::new();
        for child in std::mem::take(&mut self.nodes[id].children) {
            if self.kind(child) == Kind::Text {
                if self.word(child, "text").is_empty() {
                    continue;
                }
                if let Some(last) = children.last()
                    && self.can_merge(*last, child)
                {
                    let text = format!("{}{}", self.word(*last, "text"), self.word(child, "text"));
                    self.set(*last, "text", text);
                    continue;
                }
            }
            children.push(child);
        }
        self.nodes[id].children = children;
    }

    fn join_lists(&mut self, one: Id, other: Id) {
        let last = self.children(one).last().copied();
        let first = self.children(other).first().copied();
        if let (Some(last), Some(first)) = (last, first)
            && let (Some(last), Some(nested)) = (self.nested_list(last), self.nested_list(first))
            && self.word(last, "listType") == self.word(nested, "listType")
        {
            self.join_lists(last, nested);
            self.detach(first);
        }
        for child in self.children(other).to_vec() {
            self.append(one, child);
        }
        self.detach(other);
    }

    fn merge_lists(&mut self, id: Id) {
        let mut at = 1;
        while let Some(next) = self.children(id).get(at).copied() {
            let previous = self.children(id)[at - 1];
            if self.kind(previous) == Kind::List
                && self.kind(next) == Kind::List
                && self.word(previous, "listType") == self.word(next, "listType")
            {
                self.join_lists(previous, next);
            } else {
                at += 1;
            }
        }
    }

    pub fn tidy(&mut self) {
        let mut open = vec![(ROOT, 0)];
        while let Some((id, depth)) = open.pop() {
            self.merge_texts(id);
            self.merge_lists(id);
            let mut inside = 0;
            if self.kind(id) == Kind::List {
                let is_check = self.word(id, "listType") == "check";
                let start = self.nodes[id].data.get("start").and_then(Value::as_f64);
                let mut value = start.unwrap_or(1.0);
                for item in self.children(id).to_vec() {
                    self.set(item, "value", whole(value));
                    self.set(item, "indent", depth);
                    if !is_check {
                        self.data(item).shift_remove("checked");
                    }
                    if !self.is_nested_list(item) {
                        value += 1.0;
                    }
                }
                inside = depth + 1;
            } else if self.kind(id) == Kind::Item {
                inside = depth;
            }
            open.extend(self.children(id).iter().map(|child| (*child, inside)));
        }
    }

    pub fn into_value(mut self) -> Value {
        json!({ "root": self.take(ROOT) })
    }

    fn take(&mut self, id: Id) -> Value {
        let children = std::mem::take(&mut self.nodes[id].children);
        if self.kind(id) == Kind::Paragraph {
            let is_text = |child: &&Id| matches!(self.kind(**child), Kind::Text | Kind::Tab);
            if let Some(first) = children.iter().find(is_text) {
                let data = &self.nodes[*first].data;
                let (format, style) = (data["format"].clone(), data["style"].clone());
                self.set(id, "textFormat", format);
                self.set(id, "textStyle", style);
            }
        }
        let mut data = std::mem::take(&mut self.nodes[id].data);
        if let Some(own) = data.get_mut("children") {
            *own = children.into_iter().map(|child| self.take(child)).collect();
        }
        data.into()
    }
}

pub(super) fn whole(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        Value::from(number as i64)
    } else {
        Value::from(number)
    }
}
