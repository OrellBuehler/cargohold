use std::{collections::HashSet, sync::OnceLock};

use cargohold_contracts::{Document as Values, Value};
use indexmap::IndexMap;

use super::Execution;
use crate::{
    error::{GraphqlError, Result},
    language::ast::{Directive, Field, Selection as Node, SelectionSet},
    schema::{FieldDef, TypeId},
    values::argument_values,
};

pub type Selection<'d> = Vec<Group<'d>>;

pub struct Group<'d> {
    pub key: &'d str,
    pub nodes: Vec<&'d Field<'d>>,
    pub parent: TypeId,
    pub field: &'d FieldDef,
    args: OnceLock<Result<Values>>,
    selections: Vec<(TypeId, OnceLock<Result<Selection<'d>>>)>,
}

type Nodes<'d> = IndexMap<&'d str, Vec<&'d Field<'d>>>;

struct Collector<'a, 'd> {
    execution: &'a Execution<'d>,
    parent: TypeId,
    nodes: Nodes<'d>,
    visited: HashSet<&'d str>,
}

impl<'d> Group<'d> {
    pub fn name(&self) -> &'d str {
        self.nodes[0].name.value
    }

    pub fn positions(&self) -> impl Iterator<Item = usize> {
        self.nodes.iter().map(|node| node.position)
    }

    pub fn args(&self, execution: &Execution<'d>) -> &Result<Values> {
        self.args.get_or_init(|| {
            let node = self.nodes[0];
            argument_values(
                execution.schema,
                &self.field.args,
                node.position,
                &node.arguments,
                &execution.variables,
            )
        })
    }

    pub fn selection(&self, execution: &Execution<'d>, object: TypeId) -> Result<&Selection<'d>> {
        let sets = || {
            self.nodes
                .iter()
                .filter_map(|node| node.selections.as_ref())
        };
        let (_, selection) = self
            .selections
            .iter()
            .find(|(id, _)| *id == object)
            .ok_or_else(|| GraphqlError::new("The type is not possible for this field."))?;
        selection
            .get_or_init(|| collect(execution, object, sets()))
            .as_ref()
            .map_err(Clone::clone)
    }
}

pub fn collect<'d>(
    execution: &Execution<'d>,
    parent: TypeId,
    sets: impl IntoIterator<Item = &'d SelectionSet<'d>>,
) -> Result<Selection<'d>> {
    let mut collector = Collector {
        execution,
        parent,
        nodes: Nodes::new(),
        visited: HashSet::new(),
    };
    for set in sets {
        collector.collect(set)?;
    }
    let schema = execution.schema;
    Ok(collector
        .nodes
        .into_iter()
        .filter_map(|(key, nodes)| {
            let field = schema.field(parent, nodes[0].name.value)?;
            let id = field.type_ref.named();
            Some(Group {
                key,
                nodes,
                parent,
                field,
                args: OnceLock::new(),
                selections: schema
                    .possible_types(&id)
                    .iter()
                    .map(|id| (*id, OnceLock::new()))
                    .collect(),
            })
        })
        .collect())
}

impl<'d> Collector<'_, 'd> {
    fn collect(&mut self, set: &'d SelectionSet<'d>) -> Result<()> {
        for node in &set.items {
            match node {
                Node::Field(field) => {
                    if self.is_included(&field.directives)? {
                        let nodes = self.nodes.entry(field.response_name()).or_default();
                        nodes.push(field);
                    }
                }
                Node::Inline(fragment) => {
                    let condition = fragment.type_condition.map(|name| name.value);
                    if self.is_included(&fragment.directives)? && self.matches(condition) {
                        self.collect(&fragment.selections)?;
                    }
                }
                Node::Spread(spread) => {
                    let name = spread.name.value;
                    if self.visited.contains(name) || !self.is_included(&spread.directives)? {
                        continue;
                    }
                    self.visited.insert(name);
                    if let Some(fragment) = self.execution.fragments.get(name).copied()
                        && self.matches(Some(fragment.type_condition.value))
                    {
                        self.collect(&fragment.selections)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn matches(&self, condition: Option<&str>) -> bool {
        let schema = self.execution.schema;
        condition.is_none_or(|name| {
            schema
                .find(name)
                .is_some_and(|condition| schema.is_possible(condition, self.parent))
        })
    }

    fn is_included(&self, directives: &[Directive<'d>]) -> Result<bool> {
        Ok(self.condition(directives, "skip")? != Some(true)
            && self.condition(directives, "include")? != Some(false))
    }

    fn condition(&self, directives: &[Directive<'d>], name: &str) -> Result<Option<bool>> {
        let Some(directive) = directives
            .iter()
            .find(|directive| directive.name.value == name)
        else {
            return Ok(None);
        };
        let schema = self.execution.schema;
        let values = argument_values(
            schema,
            &schema.directives()[name].args,
            directive.position,
            &directive.arguments,
            &self.execution.variables,
        )?;
        Ok(values.get("if").and_then(Value::as_bool))
    }
}
