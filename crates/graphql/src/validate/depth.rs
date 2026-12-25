use std::collections::HashMap;

use super::Fragments;
use crate::{
    error::{GraphqlError, Result},
    language::ast::{Definition, Document, Selection, SelectionSet},
};

pub const MAX_DEPTH: usize = 200;
const MAX_INTROSPECTED_LISTS: usize = 2;

#[derive(Clone, Copy)]
enum State {
    Open,
    Done(usize),
}

fn levels<'d>(selections: &'d SelectionSet<'d>) -> (usize, Vec<(usize, &'d str)>) {
    let mut deepest = 0;
    let mut spreads = Vec::new();
    let mut open = vec![(1, selections)];
    while let Some((depth, selections)) = open.pop() {
        deepest = deepest.max(depth);
        for selection in &selections.items {
            match selection {
                Selection::Spread(spread) => spreads.push((depth, spread.name.value)),
                Selection::Field(field) => {
                    open.extend(field.selections.iter().map(|inner| (depth + 1, inner)));
                }
                Selection::Inline(fragment) => open.push((depth + 1, &fragment.selections)),
            }
        }
    }
    (deepest, spreads)
}

pub fn check<'d>(document: &'d Document<'d>, fragments: &Fragments<'d>) -> Result<bool> {
    struct Frame<'d> {
        name: Option<&'d str>,
        deepest: usize,
        spreads: Vec<(usize, &'d str)>,
        next: usize,
    }
    let mut states: HashMap<&str, State> = HashMap::new();
    let mut has_cycles = false;
    let start = |name, selections| {
        let (deepest, spreads) = levels(selections);
        Frame {
            name,
            deepest,
            spreads,
            next: 0,
        }
    };
    for definition in &document.definitions {
        let mut stack = match definition {
            Definition::Operation(operation) => vec![start(None, &operation.selections)],
            Definition::Fragment(fragment) if !states.contains_key(fragment.name.value) => {
                let name = fragment.name.value;
                states.insert(name, State::Open);
                let Some(fragment) = fragments.get(name) else {
                    continue;
                };
                vec![start(Some(name), &fragment.selections)]
            }
            _ => continue,
        };
        while let Some(frame) = stack.last_mut() {
            if frame.deepest > MAX_DEPTH {
                return Err(GraphqlError::new(format!(
                    "The query is nested too deeply. At most {MAX_DEPTH} levels are allowed."
                )));
            }
            let Some(&(depth, target)) = frame.spreads.get(frame.next) else {
                if let Some(name) = frame.name {
                    states.insert(name, State::Done(frame.deepest));
                }
                stack.pop();
                continue;
            };
            match states.get(target) {
                Some(State::Done(inner)) => {
                    frame.deepest = frame.deepest.max(depth + inner);
                    frame.next += 1;
                }
                Some(State::Open) => {
                    has_cycles = true;
                    frame.next += 1;
                }
                None => match fragments.get(target) {
                    Some(fragment) => {
                        states.insert(target, State::Open);
                        stack.push(start(Some(target), &fragment.selections));
                    }
                    None => frame.next += 1,
                },
            }
        }
    }
    Ok(has_cycles)
}

fn introspected_lists<'d>(
    selections: &'d SelectionSet<'d>,
    fragments: &Fragments<'d>,
    known: &mut HashMap<&'d str, usize>,
) -> usize {
    let mut deepest = 0;
    for selection in &selections.items {
        let depth = match selection {
            Selection::Field(field) => {
                let is_list = matches!(
                    field.name.value,
                    "fields" | "inputFields" | "interfaces" | "possibleTypes"
                );
                let inner = field.selections.as_ref();
                let inner = inner.map_or(0, |inner| introspected_lists(inner, fragments, known));
                inner + usize::from(is_list)
            }
            Selection::Inline(fragment) => {
                introspected_lists(&fragment.selections, fragments, known)
            }
            Selection::Spread(spread) => {
                let name = spread.name.value;
                match (known.get(name), fragments.get(name)) {
                    (Some(depth), _) => *depth,
                    (None, None) => 0,
                    (None, Some(fragment)) => {
                        known.insert(name, 0);
                        let depth = introspected_lists(&fragment.selections, fragments, known);
                        known.insert(name, depth);
                        depth
                    }
                }
            }
        };
        deepest = deepest.max(depth);
    }
    deepest
}

pub fn is_introspection_too_deep<'d>(
    selections: &'d SelectionSet<'d>,
    fragments: &Fragments<'d>,
) -> bool {
    introspected_lists(selections, fragments, &mut HashMap::new()) > MAX_INTROSPECTED_LISTS
}
