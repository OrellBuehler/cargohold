use std::{collections::HashSet, iter::successors};

use cargohold_contracts::{BlockRef, Field, FieldKind, FlattenedField, flatten_fields};
use indexmap::{IndexMap, IndexSet};

use super::fields::is_disabled;

pub(super) struct SchemaColumns<'a> {
    pub disabled: &'a [String],
    pub fields: &'a [FlattenedField],
    pub locales: &'a [String],
    pub selected: &'a [String],
}

impl SchemaColumns<'_> {
    pub(super) fn names(&self) -> Vec<String> {
        let mut names = IndexSet::new();
        let fields: Vec<_> = self.fields.iter().map(|field| &field.field).collect();
        collect_names(&fields, "", self.locales, &mut names);
        let mut names = Vec::from_iter(names);
        if !names.iter().any(|name| name == "id") {
            names.insert(0, "id".into());
        }
        if !self.selected.is_empty() {
            names = selected_names(names, self.selected);
        }
        let disabled: Vec<_> = self.disabled.iter().map(|path| column(path)).collect();
        names.retain(|name| !disabled.iter().any(|path| is_or_starts(name, path)));
        names
    }
}

fn column(path: &str) -> String {
    path.replace('.', "_")
}

pub(super) fn is_or_starts(name: &str, start: &str) -> bool {
    let rest = name.strip_prefix(start);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
}

pub(super) fn join(parent: &str, name: &str) -> String {
    match parent {
        "" => name.into(),
        _ => format!("{parent}_{name}"),
    }
}

fn collect_names(
    fields: &[&Field],
    parent: &str,
    locales: &[String],
    names: &mut IndexSet<String>,
) {
    for field in fields.iter().filter(|field| !is_disabled(field)) {
        let path = match field.name() {
            Some(name) => join(parent, name),
            None => parent.into(),
        };
        let is_polymorphic = field.relation_to().is_some_and(|to| to.is_polymorphic());
        match &field.kind {
            FieldKind::Array(array) => {
                collect_names(
                    &Vec::from_iter(&array.fields),
                    &format!("{path}_0"),
                    locales,
                    names,
                );
            }
            FieldKind::Blocks(blocks) => {
                for block in &blocks.blocks {
                    if let BlockRef::Block(block) = block {
                        let path = format!("{path}_0_{}", block.slug);
                        names.extend([format!("{path}_blockType"), format!("{path}_id")]);
                        let fields = flatten_fields(&block.fields);
                        let fields: Vec<_> = fields.iter().map(|field| &field.field).collect();
                        collect_names(&fields, &path, locales, names);
                    }
                }
            }
            FieldKind::Collapsible(_) | FieldKind::Group(_) | FieldKind::Row(_) => {
                collect_names(&Vec::from_iter(field.fields()), &path, locales, names);
            }
            FieldKind::Tabs(tabs) => {
                for tab in &tabs.tabs {
                    let path = tab.name().map_or(path.clone(), |name| join(&path, name));
                    collect_names(&Vec::from_iter(tab.fields()), &path, locales, names);
                }
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) if is_polymorphic => {
                let path = match field.has_many() {
                    true => format!("{path}_0"),
                    false => path,
                };
                names.extend([format!("{path}_relationTo"), format!("{path}_id")]);
            }
            _ if field.name().is_none() => {}
            _ if field.has_many() => {
                names.insert(format!("{path}_0"));
            }
            _ if field.base.localized && !locales.is_empty() => {
                names.extend(locales.iter().map(|locale| format!("{path}_{locale}")));
            }
            _ => {
                names.insert(path);
            }
        }
    }
}

fn selected_names(names: Vec<String>, selected: &[String]) -> Vec<String> {
    let mut found = IndexSet::new();
    for path in selected {
        let own = column(path);
        if names.contains(&own) {
            found.insert(own);
            continue;
        }
        let start = format!("{own}_");
        found.extend(
            names
                .iter()
                .filter(|name| name.starts_with(&start))
                .cloned(),
        );
    }
    found.into_iter().collect()
}

pub(super) fn merge(schema: Vec<String>, data: &IndexSet<String>) -> Vec<String> {
    let mut merged = schema.clone();
    let mut known: HashSet<_> = schema.iter().cloned().collect();
    let mut derived: IndexMap<&str, usize> = IndexMap::new();
    let place = |names: &[String], name: &str| names.iter().position(|other| other == name);
    for name in data {
        if !known.insert(name.clone()) {
            continue;
        }
        let origin = schema.iter().find(|column| {
            let rest = name
                .strip_prefix(*column)
                .and_then(|rest| rest.strip_prefix('_'));
            rest.is_some_and(|rest| !rest.starts_with(|letter: char| letter.is_ascii_digit()))
        });
        let place = if let Some(origin) = origin
            && let Some(place) = place(&merged, origin)
        {
            let count = derived.entry(origin).or_default();
            *count += 1;
            place + *count
        } else {
            previous(name)
                .and_then(|previous| Some(place(&merged, &previous)? + 1))
                .or_else(|| place(&merged, "createdAt"))
                .unwrap_or(merged.len())
        };
        merged.insert(place, name.clone());
    }
    merged.retain(|name| !derived.contains_key(name.as_str()) || data.contains(name));
    merged
}

fn previous(name: &str) -> Option<String> {
    let mut places = numbered(name).filter(|(start, ..)| !start.is_empty());
    let (start, number, rest) = places.next()?;
    let number = number.parse::<u64>().ok()?.checked_sub(1)?;
    Some(format!("{start}_{number}{rest}"))
}

pub(super) fn numbered(name: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    name.match_indices('_').filter_map(|(end, _)| {
        let (number, rest) = strip_number(&name[end..])?;
        let is_whole = rest.is_empty() || rest.starts_with('_');
        is_whole.then_some((&name[..end], number, rest))
    })
}

fn strip_number(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_prefix('_')?;
    let end = text.find(|digit: char| !digit.is_ascii_digit());
    let (number, rest) = text.split_at(end.unwrap_or(text.len()));
    (!number.is_empty()).then_some((number, rest))
}

#[derive(Clone, Copy)]
enum Gap {
    Numbers,
    NumberAndBlock,
}

pub(super) struct PathPattern<'a> {
    gap: Gap,
    names: Vec<&'a str>,
}

impl<'a> PathPattern<'a> {
    pub(super) fn of_field(path: &'a str) -> Self {
        Self {
            gap: Gap::Numbers,
            names: path.split('.').collect(),
        }
    }

    pub(super) fn of_disabled_field(path: &'a str) -> Self {
        Self {
            gap: Gap::NumberAndBlock,
            names: path.split('.').collect(),
        }
    }

    pub(super) fn matches(&self, column: &str) -> bool {
        let rest = column.strip_prefix(self.names[0]);
        rest.is_some_and(|rest| self.follows(rest, &self.names[1..]))
    }

    fn follows(&self, rest: &str, names: &[&str]) -> bool {
        let Some((name, names)) = names.split_first() else {
            return rest.is_empty() || rest.starts_with('_');
        };
        let is_next = |rest: &str| {
            let rest = rest
                .strip_prefix('_')
                .and_then(|rest| rest.strip_prefix(name));
            rest.is_some_and(|rest| self.follows(rest, names))
        };
        match self.gap {
            Gap::Numbers => successors(Some(rest), |rest| after_number(rest)).any(is_next),
            Gap::NumberAndBlock => {
                let starts = [Some(rest), after_number(rest)];
                starts
                    .into_iter()
                    .flatten()
                    .any(|rest| is_next(rest) || after_block(rest, name).is_some_and(is_next))
            }
        }
    }
}

fn after_number(text: &str) -> Option<&str> {
    strip_number(text).map(|(_, rest)| rest)
}

fn after_block<'a>(rest: &'a str, next: &str) -> Option<&'a str> {
    let block = rest.strip_prefix('_')?;
    let end = block.find('_').filter(|end| *end > 0)?;
    (!is_or_starts(block, next)).then(|| &block[end..])
}
