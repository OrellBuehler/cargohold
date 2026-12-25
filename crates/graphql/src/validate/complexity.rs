use std::collections::HashMap;

use super::{MAX_ERRORS, Validator, Values};
use crate::{
    error::GraphqlError,
    language::ast::{Directive, Operation, Selection, SelectionSet},
    schema::TypeId,
    values::{argument_values, variable_values},
};

struct Costs<'v> {
    variables: &'v Values,
    fragments: HashMap<&'v str, (i64, Vec<GraphqlError>)>,
    errors: Vec<GraphqlError>,
}

impl Costs<'_> {
    fn report(&mut self, error: GraphqlError) {
        if self.errors.len() <= MAX_ERRORS {
            self.errors.push(error);
        }
    }
}

impl<'d> Validator<'d> {
    pub fn add_complexity(&mut self, operation: &'d Operation<'d>) {
        let Some(root) = self.schema.root(operation.kind) else {
            return;
        };
        let variables = variable_values(
            self.schema,
            &operation.variables,
            self.options.variables,
            MAX_ERRORS,
        );
        let errors = match variables {
            Ok(variables) => {
                let mut costs = Costs {
                    variables: &variables,
                    fragments: HashMap::new(),
                    errors: Vec::new(),
                };
                let complexity = self.selection_cost(&operation.selections, root, &mut costs);
                self.complexity = self.complexity.saturating_add(complexity);
                costs.errors
            }
            Err(errors) => errors,
        };
        for error in errors {
            self.report(|_| error);
        }
    }

    fn selection_cost<'v>(
        &self,
        selections: &'v SelectionSet<'v>,
        parent: TypeId,
        costs: &mut Costs<'v>,
    ) -> i64
    where
        'd: 'v,
    {
        let schema = self.schema;
        let mut totals: HashMap<TypeId, i64> = HashMap::new();
        let mut add = |id: TypeId, cost: i64| {
            for id in schema.possible_types(&id) {
                let total = totals.entry(*id).or_default();
                *total = total.saturating_add(cost);
            }
        };
        for selection in &selections.items {
            let directives = match selection {
                Selection::Field(field) => &field.directives,
                Selection::Spread(spread) => &spread.directives,
                Selection::Inline(fragment) => &fragment.directives,
            };
            if !self.is_included(directives, costs.variables) {
                continue;
            }
            match selection {
                Selection::Field(field) => {
                    let definition = schema
                        .fields(parent)
                        .and_then(|fields| fields.get(field.name.value));
                    let Some(definition) = definition else {
                        continue;
                    };
                    let args = argument_values(
                        schema,
                        &definition.args,
                        field.position,
                        &field.arguments,
                        costs.variables,
                    );
                    if let Err(error) = args {
                        costs.report(error);
                        continue;
                    }
                    let inner = definition.type_ref.named();
                    let cost = match &field.selections {
                        Some(selections) if schema.is_composite(inner) => {
                            self.selection_cost(selections, inner, costs)
                        }
                        _ => 0,
                    };
                    add(parent, cost.saturating_add(definition.complexity));
                }
                Selection::Spread(spread) => {
                    let Some(fragment) = self.fragments.get(spread.name.value).copied() else {
                        continue;
                    };
                    let condition = schema
                        .find(fragment.type_condition.value)
                        .filter(|id| schema.is_composite(*id));
                    let Some(condition) = condition else {
                        continue;
                    };
                    let name = spread.name.value;
                    if let Some((cost, errors)) = costs.fragments.get(name).cloned() {
                        errors.into_iter().for_each(|error| costs.report(error));
                        add(condition, cost);
                        continue;
                    }
                    costs.fragments.insert(name, (0, Vec::new()));
                    let first = costs.errors.len();
                    let cost = self.selection_cost(&fragment.selections, condition, costs);
                    let errors = costs.errors[first..].to_vec();
                    costs.fragments.insert(name, (cost, errors));
                    add(condition, cost);
                }
                Selection::Inline(fragment) => {
                    let condition = match fragment.type_condition {
                        None => Some(parent),
                        Some(name) => schema
                            .find(name.value)
                            .filter(|id| schema.is_composite(*id)),
                    };
                    if let Some(condition) = condition {
                        let cost = self.selection_cost(&fragment.selections, condition, costs);
                        add(condition, cost);
                    }
                }
            }
        }
        totals.into_values().fold(0, i64::max)
    }

    fn is_included(&self, directives: &[Directive<'_>], variables: &Values) -> bool {
        directives.iter().all(|directive| {
            let excluded = match directive.name.value {
                "include" => false,
                "skip" => true,
                _ => return true,
            };
            let condition = self
                .schema
                .directives()
                .get(directive.name.value)
                .and_then(|definition| {
                    argument_values(
                        self.schema,
                        &definition.args,
                        directive.position,
                        &directive.arguments,
                        variables,
                    )
                    .ok()
                })
                .and_then(|values| values.get("if")?.as_bool());
            condition != Some(excluded)
        })
    }
}
