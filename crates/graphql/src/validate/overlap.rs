use std::{collections::HashMap, rc::Rc};

use indexmap::{IndexMap, IndexSet};

use super::Validator;
use crate::{
    error::GraphqlError,
    language::{
        ast::{Field, Fragment, Selection, SelectionSet},
        print_sorted_value,
    },
    schema::{FieldDef, Schema, TypeId, TypeKind, TypeRef},
};

const MAX_COMPARISONS: usize = 1_000_000;

struct Entry<'d> {
    parent: Option<TypeId>,
    node: &'d Field<'d>,
    arguments: HashMap<&'d str, String>,
    definition: Option<&'d FieldDef>,
}

struct Set<'d> {
    position: usize,
    fields: IndexMap<&'d str, Vec<Entry<'d>>>,
    fragments: IndexSet<&'d str>,
}

#[derive(Default)]
pub struct State<'d> {
    sets: HashMap<usize, Rc<Set<'d>>>,
    pairs: HashMap<(&'d str, &'d str), bool>,
    comparisons: usize,
}

struct Conflict<'d> {
    response_name: &'d str,
    reason: Reason<'d>,
    first: Vec<usize>,
    second: Vec<usize>,
}

enum Reason<'d> {
    Text(String),
    Fields(Vec<(&'d str, Reason<'d>)>),
}

impl std::fmt::Display for Reason<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reason::Text(text) => formatter.write_str(text),
            Reason::Fields(fields) => {
                for (index, (name, reason)) in fields.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(" and ")?;
                    }
                    write!(formatter, "subfields \"{name}\" conflict because {reason}")?;
                }
                Ok(())
            }
        }
    }
}

impl<'d> Validator<'d> {
    pub fn overlapping_fields(&mut self, parent: Option<TypeId>, selections: &'d SelectionSet<'d>) {
        if self.has_cycles || self.overlap.comparisons > MAX_COMPARISONS {
            return;
        }
        let mut conflicts = Vec::new();
        let set = self.set(parent, selections);
        for (name, fields) in &set.fields {
            for (index, one) in fields.iter().enumerate() {
                for two in &fields[index + 1..] {
                    conflicts.extend(self.conflict(false, name, one, two));
                }
            }
        }
        for (index, one) in set.fragments.iter().enumerate() {
            self.fields_and_fragment(&mut conflicts, false, &set, one);
            for two in set.fragments.iter().skip(index + 1) {
                self.fragments(&mut conflicts, false, one, two);
            }
        }
        if self.overlap.comparisons > MAX_COMPARISONS {
            self.report(|_| {
                GraphqlError::new("The query has too many fields and fragments that overlap.")
            });
            return;
        }
        for conflict in conflicts {
            self.report(|_| {
                GraphqlError::new(format!(
                    "Fields \"{}\" conflict because {}. Use different aliases on the fields to fetch both if this was intentional.",
                    conflict.response_name, conflict.reason
                ))
                .at(conflict.first.into_iter().chain(conflict.second))
            });
        }
    }

    fn set(&mut self, parent: Option<TypeId>, selections: &'d SelectionSet<'d>) -> Rc<Set<'d>> {
        if let Some(set) = self.overlap.sets.get(&selections.position) {
            return set.clone();
        }
        let mut set = Set {
            position: selections.position,
            fields: IndexMap::new(),
            fragments: IndexSet::new(),
        };
        collect(self.schema, parent, selections, &mut set);
        let set = Rc::new(set);
        self.overlap.sets.insert(selections.position, set.clone());
        set
    }

    fn fragment_set(&mut self, fragment: &'d Fragment<'d>) -> Rc<Set<'d>> {
        let parent = self.schema.find(fragment.type_condition.value);
        self.set(parent, &fragment.selections)
    }

    fn is_compared(&self, one: &'d str, two: &'d str, is_exclusive: bool) -> bool {
        let pair = if one < two { (one, two) } else { (two, one) };
        self.overlap
            .pairs
            .get(&pair)
            .is_some_and(|compared| is_exclusive || !compared)
    }

    fn mark_compared(&mut self, one: &'d str, two: &'d str, is_exclusive: bool) {
        let pair = if one < two { (one, two) } else { (two, one) };
        self.overlap.pairs.insert(pair, is_exclusive);
    }

    fn fields_and_fragment(
        &mut self,
        conflicts: &mut Vec<Conflict<'d>>,
        is_exclusive: bool,
        set: &Rc<Set<'d>>,
        name: &'d str,
    ) {
        self.overlap.comparisons += 1;
        if self.overlap.comparisons > MAX_COMPARISONS {
            return;
        }
        let Some(fragment) = self.fragments.get(name).copied() else {
            return;
        };
        let other = self.fragment_set(fragment);
        if set.position == other.position {
            return;
        }
        self.between(conflicts, is_exclusive, set, &other);
        for referenced in &other.fragments {
            if self.is_compared(referenced, name, is_exclusive) {
                continue;
            }
            self.mark_compared(referenced, name, is_exclusive);
            self.fields_and_fragment(conflicts, is_exclusive, set, referenced);
        }
    }

    fn fragments(
        &mut self,
        conflicts: &mut Vec<Conflict<'d>>,
        is_exclusive: bool,
        one: &'d str,
        two: &'d str,
    ) {
        self.overlap.comparisons += 1;
        if one == two
            || self.overlap.comparisons > MAX_COMPARISONS
            || self.is_compared(one, two, is_exclusive)
        {
            return;
        }
        self.mark_compared(one, two, is_exclusive);
        let fragments = (
            self.fragments.get(one).copied(),
            self.fragments.get(two).copied(),
        );
        let (Some(first), Some(second)) = fragments else {
            return;
        };
        let (first, second) = (self.fragment_set(first), self.fragment_set(second));
        self.between(conflicts, is_exclusive, &first, &second);
        for referenced in &second.fragments {
            self.fragments(conflicts, is_exclusive, one, referenced);
        }
        for referenced in &first.fragments {
            self.fragments(conflicts, is_exclusive, referenced, two);
        }
    }

    fn between(
        &mut self,
        conflicts: &mut Vec<Conflict<'d>>,
        is_exclusive: bool,
        first: &Set<'d>,
        second: &Set<'d>,
    ) {
        for (name, fields) in &first.fields {
            let Some(others) = second.fields.get(name) else {
                continue;
            };
            for one in fields {
                for two in others {
                    conflicts.extend(self.conflict(is_exclusive, name, one, two));
                }
            }
        }
    }

    fn conflict(
        &mut self,
        is_exclusive: bool,
        response_name: &'d str,
        one: &Entry<'d>,
        two: &Entry<'d>,
    ) -> Option<Conflict<'d>> {
        self.overlap.comparisons += 1;
        if self.overlap.comparisons > MAX_COMPARISONS {
            return None;
        }
        let schema = self.schema;
        let is_object = |id: Option<TypeId>| {
            id.is_some_and(|id| matches!(schema.get(id).kind, TypeKind::Object { .. }))
        };
        let is_exclusive = is_exclusive
            || (one.parent != two.parent && is_object(one.parent) && is_object(two.parent));
        let conflict = |reason| {
            Some(Conflict {
                response_name,
                reason: Reason::Text(reason),
                first: vec![one.node.position],
                second: vec![two.node.position],
            })
        };
        if !is_exclusive {
            let names = (one.node.name.value, two.node.name.value);
            if names.0 != names.1 {
                return conflict(format!(
                    "\"{}\" and \"{}\" are different fields",
                    names.0, names.1
                ));
            }
            if one.arguments != two.arguments {
                return conflict("they have differing arguments".into());
            }
        }
        let types = (
            one.definition.map(|definition| &definition.type_ref),
            two.definition.map(|definition| &definition.type_ref),
        );
        if let (Some(first), Some(second)) = types
            && do_types_conflict(schema, first, second)
        {
            return conflict(format!(
                "they return conflicting types \"{}\" and \"{}\"",
                schema.describe(first),
                schema.describe(second)
            ));
        }
        let (Some(first), Some(second)) = (&one.node.selections, &two.node.selections) else {
            return None;
        };
        let first = self.set(types.0.map(TypeRef::named), first);
        let second = self.set(types.1.map(TypeRef::named), second);
        let mut conflicts = Vec::new();
        self.between(&mut conflicts, is_exclusive, &first, &second);
        for name in &second.fragments {
            self.fields_and_fragment(&mut conflicts, is_exclusive, &first, name);
        }
        for name in &first.fragments {
            self.fields_and_fragment(&mut conflicts, is_exclusive, &second, name);
        }
        for one in &first.fragments {
            for two in &second.fragments {
                self.fragments(&mut conflicts, is_exclusive, one, two);
            }
        }
        if conflicts.is_empty() {
            return None;
        }
        let mut merged = Conflict {
            response_name,
            reason: Reason::Fields(Vec::new()),
            first: vec![one.node.position],
            second: vec![two.node.position],
        };
        let mut reasons = Vec::with_capacity(conflicts.len());
        for conflict in conflicts {
            reasons.push((conflict.response_name, conflict.reason));
            merged.first.extend(conflict.first);
            merged.second.extend(conflict.second);
        }
        merged.reason = Reason::Fields(reasons);
        Some(merged)
    }
}

fn collect<'d>(
    schema: &'d Schema,
    parent: Option<TypeId>,
    selections: &'d SelectionSet<'d>,
    set: &mut Set<'d>,
) {
    for selection in &selections.items {
        match selection {
            Selection::Field(field) => {
                let definition = parent
                    .and_then(|parent| schema.fields(parent))
                    .and_then(|fields| fields.get(field.name.value));
                set.fields
                    .entry(field.response_name())
                    .or_default()
                    .push(Entry {
                        parent,
                        node: field,
                        arguments: field
                            .arguments
                            .iter()
                            .map(|one| (one.name.value, print_sorted_value(&one.value)))
                            .collect(),
                        definition,
                    });
            }
            Selection::Spread(spread) => {
                set.fragments.insert(spread.name.value);
            }
            Selection::Inline(fragment) => {
                let parent = match fragment.type_condition {
                    Some(name) => schema.find(name.value),
                    None => parent,
                };
                collect(schema, parent, &fragment.selections, set);
            }
        }
    }
}

fn do_types_conflict(schema: &Schema, one: &TypeRef, two: &TypeRef) -> bool {
    match (one, two) {
        (TypeRef::List(one), TypeRef::List(two))
        | (TypeRef::NonNull(one), TypeRef::NonNull(two)) => do_types_conflict(schema, one, two),
        (TypeRef::Named(one), TypeRef::Named(two)) => {
            (schema.is_leaf(*one) || schema.is_leaf(*two)) && one != two
        }
        _ => true,
    }
}
