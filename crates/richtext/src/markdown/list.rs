use cargohold_contracts::json;

use super::{
    ListKind,
    import::Import,
    pattern::Found,
    tree::{Id, Kind, is_space, whole},
};

const INDENT: usize = 4;
const MAX_INDENT: usize = 20;

fn fixed_indent(spaces: &str) -> usize {
    let count = |char| spaces.matches(char).count();
    count('\t') + count(' ') / INDENT
}

fn column(spaces: &str) -> usize {
    spaces.chars().fold(0, |column, char| match char {
        '\t' => column + INDENT - column % INDENT,
        _ => column + 1,
    })
}

fn content_column(found: &Found, kind: ListKind) -> usize {
    let mut prefix = found.group(0);
    let spaces = found.group(1);
    if kind == ListKind::Check {
        let mut marker = prefix[spaces.len()..].chars();
        let has_bullet = matches!(marker.next(), Some('-' | '*' | '+'));
        if let Some(space) = marker.next().filter(|char| has_bullet && is_space(*char)) {
            prefix = &prefix[..spaces.len() + 1 + space.len_utf8()];
        }
    }
    column(prefix).min(column(spaces) + INDENT)
}

impl Import<'_> {
    fn is_list(&self, id: Id, kind: ListKind) -> bool {
        self.tree.kind(id) == Kind::List && self.tree.word(id, "listType") == kind.name()
    }

    fn indent(&mut self, item: Id) {
        let Some(list) = self.tree.parent(item) else {
            return;
        };
        let nested = self.tree.previous(item);
        if let Some(nested) = nested.and_then(|previous| self.tree.nested_list(previous)) {
            self.tree.append(nested, item);
            return;
        }
        let kind = self.tree.word(list, "listType").to_string();
        let start = self.tree.data(list)["start"].clone();
        let wrapper = self.tree.item(false);
        let nested = self.tree.list(&kind, start);
        self.tree.append(wrapper, nested);
        self.tree.append(nested, item);
        self.tree.append(list, wrapper);
    }

    fn change_kind(&mut self, item: Id, kind: ListKind, found: &Found) {
        let Some(nested) = self.tree.parent(item) else {
            return;
        };
        let Some(wrapper) = self.tree.parent(nested) else {
            return;
        };
        if self.is_list(nested, kind) || self.tree.kind(wrapper) != Kind::Item {
            return;
        }
        let is_first = self.tree.previous(item).is_none();
        let list = self.new_list(kind, found);
        self.tree.append(list, item);
        let own = self.tree.item(false);
        self.tree.append(own, list);
        if is_first {
            self.tree.insert_before(wrapper, own);
        } else {
            self.tree.insert_after(wrapper, own);
        }
        if self.tree.children(nested).is_empty() {
            self.tree.detach(wrapper);
        }
    }

    fn new_list(&mut self, kind: ListKind, found: &Found) -> Id {
        let start = match kind {
            ListKind::Number => found.group(2).parse().unwrap_or(1.0),
            _ => 1.0,
        };
        self.tree.list(kind.name(), whole(start))
    }

    pub(super) fn list(&mut self, kind: ListKind, paragraph: Id, text: Id, found: &Found) {
        let is_checked = kind == ListKind::Check && found.group(3).eq_ignore_ascii_case("x");
        let item = self.tree.item(is_checked);
        let marker = found.group(0).trim_start_matches(is_space).chars().next();
        let marker = marker.filter(|marker| matches!(marker, '-' | '*' | '+'));

        let mut above = self.tree.previous(paragraph);
        while let Some(id) = above.filter(|id| self.tree.is_empty_paragraph(*id)) {
            above = self.tree.previous(id);
        }
        let above = above.filter(|id| self.tree.kind(*id) == Kind::List);
        if above.is_none() {
            self.columns.clear();
        }
        let spaces = found.group(1);
        let indent = if self.columns.is_empty() {
            fixed_indent(spaces).min(MAX_INDENT)
        } else {
            let own = column(spaces);
            let open = self.columns.iter().rposition(|column| own >= *column);
            open.map_or(0, |level| (level + 1).min(MAX_INDENT))
        };

        match above.filter(|list| indent > 0 || self.is_list(*list, kind)) {
            Some(list) => {
                self.tree.append(list, item);
                self.tree.detach(paragraph);
            }
            None => {
                let list = self.new_list(kind, found);
                self.tree.append(list, item);
                self.tree.replace(paragraph, list);
            }
        }
        self.tree.append(item, text);
        for _ in 0..indent {
            self.indent(item);
        }
        if indent > 0 {
            self.change_kind(item, kind, found);
        }
        if let (Some(marker), Some(list)) = (marker, self.tree.parent(item)) {
            if marker == '-' {
                self.tree.data(list).shift_remove("$");
            } else {
                let state = json!({ "mdListMarker": marker.to_string() });
                self.tree.set(list, "$", state);
            }
        }

        for level in self.columns.len()..indent {
            self.columns.push((level + 1) * INDENT);
        }
        self.columns.truncate(indent);
        self.columns.push(content_column(found, kind));
    }
}
