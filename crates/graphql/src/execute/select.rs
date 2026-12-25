use std::collections::HashSet;

use cargohold_contracts::{Document, Relation, Select, Value};

use super::{Execution, plan::Group};
use crate::{
    language::ast::{Selection, SelectionSet},
    resolve::Resolver,
    schema::{FieldDef, TypeId, TypeKind},
};

fn original_name<'a>(name: &'a str, field: &'a FieldDef) -> &'a str {
    match &field.resolver {
        Resolver::Property(name) | Resolver::Permission(name) | Resolver::Group(name) => name,
        Resolver::Relationship(field) => &field.name,
        Resolver::Join(field) => &field.name,
        Resolver::RichText(field) => field.field.name().unwrap_or(name),
        _ => name,
    }
}

fn merge(tree: &mut Document, other: Document) {
    for (name, value) in other {
        match (tree.get_mut(&name), value) {
            (Some(Value::Object(tree)), Value::Object(other)) => merge(tree, other),
            (_, value) => {
                tree.insert(name, value);
            }
        }
    }
}

impl<'d> Execution<'d> {
    pub fn select(&self, group: &Group<'d>) -> Select {
        let id = group.field.type_ref.named();
        let mut tree = Document::new();
        for set in group
            .nodes
            .iter()
            .filter_map(|node| node.selections.as_ref())
        {
            merge(&mut tree, self.tree(set, id, &mut HashSet::new()));
        }
        Select(tree)
    }

    pub fn select_related(&self, group: &Group<'d>) -> Option<Select> {
        let select = self.select(group);
        match &group.field.resolver {
            Resolver::Join(_) => select.child("docs"),
            Resolver::Relationship(field) if matches!(field.relation_to, Relation::Many(_)) => {
                select.child("value")
            }
            _ => Some(select),
        }
    }

    fn tree(
        &self,
        set: &'d SelectionSet<'d>,
        parent: TypeId,
        visited: &mut HashSet<&'d str>,
    ) -> Document {
        let mut tree = Document::new();
        for selection in &set.items {
            let (condition, selections) = match selection {
                Selection::Field(node) => {
                    let name = node.name.value;
                    let Some(field) = self.schema.fields(parent).and_then(|it| it.get(name)) else {
                        continue;
                    };
                    let id = field.type_ref.named();
                    let value = match &node.selections {
                        Some(set) if self.schema.is_composite(id) => {
                            self.tree(set, id, &mut HashSet::new()).into()
                        }
                        _ => true.into(),
                    };
                    let name = original_name(name, field).into();
                    merge(&mut tree, Document::from_iter([(name, value)]));
                    continue;
                }
                Selection::Spread(spread) => {
                    if !visited.insert(spread.name.value) {
                        continue;
                    }
                    let Some(fragment) = self.fragments.get(spread.name.value) else {
                        continue;
                    };
                    (Some(fragment.type_condition), &fragment.selections)
                }
                Selection::Inline(fragment) => (fragment.type_condition, &fragment.selections),
            };
            let id = match condition {
                Some(name) => match self.schema.find(name.value) {
                    Some(id) => id,
                    None => continue,
                },
                None => parent,
            };
            let nested = self.tree(selections, id, visited);
            let nested = match &self.schema.get(id).kind {
                TypeKind::Object {
                    block_slug: Some(slug),
                    ..
                } if self.schema.fields(parent).is_none() => {
                    Document::from_iter([(slug.clone(), nested.into())])
                }
                _ => nested,
            };
            merge(&mut tree, nested);
        }
        tree
    }
}
