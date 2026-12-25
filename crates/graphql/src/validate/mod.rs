mod complexity;
mod depth;
mod overlap;

use std::collections::{HashMap, HashSet};

use cargohold_contracts::{Document as Values, GraphqlQueryField};
use indexmap::IndexMap;

use crate::{
    error::GraphqlError,
    language::{
        ast::{
            Argument, Definition, Directive, Document, Field, Fragment, InlineFragment, Name,
            Operation, OperationKind, Selection, SelectionSet, Spread, TypeSystemKind, ValueKind,
            ValueNode, VariableDefinition,
        },
        print_type, print_value,
    },
    schema::{FieldDef, InputValue, LiteralError, Schema, TypeId, TypeKind, TypeRef},
    text::{did_you_mean, natural_compare, suggestions},
    values::{parse_literal, type_from_node},
};

const MAX_ERRORS: usize = 100;

pub struct Options<'a> {
    pub max_complexity: i64,
    pub variables: &'a Values,
    pub is_introspection_blocked: bool,
}

type Fragments<'d> = HashMap<&'d str, &'d Fragment<'d>>;

enum Entry {
    Error(GraphqlError),
    VariablesOf(usize),
}

struct Usage<'d> {
    name: &'d str,
    position: usize,
    type_ref: Option<TypeRef>,
    has_default: bool,
}

#[derive(Clone, Copy, Default)]
struct Place<'d> {
    parent: Option<TypeId>,
    current: Option<TypeId>,
    field: Option<&'d FieldDef>,
}

#[derive(Clone, Copy, Default)]
struct Input<'t> {
    current: Option<&'t TypeRef>,
    has_default: bool,
}

struct Validator<'d> {
    schema: &'d Schema,
    options: &'d Options<'d>,
    fragments: Fragments<'d>,
    has_cycles: bool,
    entries: Vec<Entry>,
    usages: HashMap<usize, Vec<Usage<'d>>>,
    definition: usize,
    overlap: overlap::State<'d>,
    complexity: i64,
}

pub fn fragments_of<'d>(document: &'d Document<'d>) -> Fragments<'d> {
    document
        .definitions
        .iter()
        .filter_map(|definition| match definition {
            Definition::Fragment(fragment) => Some((fragment.name.value, fragment)),
            _ => None,
        })
        .collect()
}

pub fn query_fields(document: &Document<'_>) -> Vec<GraphqlQueryField> {
    fn add(selections: &SelectionSet<'_>, depth: usize, fields: &mut Vec<GraphqlQueryField>) {
        for selection in &selections.items {
            match selection {
                Selection::Field(field) => {
                    fields.push(GraphqlQueryField {
                        name: field.name.value.into(),
                        depth,
                        position: field.position,
                    });
                    if let Some(selections) = &field.selections {
                        add(selections, depth + 1, fields);
                    }
                }
                Selection::Inline(fragment) => add(&fragment.selections, depth, fields),
                Selection::Spread(_) => {}
            }
        }
    }
    let mut fields = Vec::new();
    for definition in &document.definitions {
        match definition {
            Definition::Operation(operation) => add(&operation.selections, 1, &mut fields),
            Definition::Fragment(fragment) => add(&fragment.selections, 1, &mut fields),
            Definition::TypeSystem(_) => {}
        }
    }
    fields
}

pub fn validate<'d>(
    schema: &'d Schema,
    document: &'d Document<'d>,
    options: &'d Options<'d>,
) -> Vec<GraphqlError> {
    let fragments = fragments_of(document);
    let has_cycles = match depth::check(document, &fragments) {
        Ok(has_cycles) => has_cycles,
        Err(error) => return vec![error],
    };
    let mut validator = Validator {
        schema,
        options,
        fragments,
        has_cycles,
        entries: Vec::new(),
        usages: HashMap::new(),
        definition: 0,
        overlap: overlap::State::default(),
        complexity: 0,
    };
    validator.document(document);
    validator.finish(document)
}

impl<'d> Validator<'d> {
    fn report(&mut self, error: impl FnOnce(&Self) -> GraphqlError) {
        if self.entries.len() <= MAX_ERRORS {
            let error = error(self);
            self.entries.push(Entry::Error(error));
        }
    }

    fn finish(self, document: &'d Document<'d>) -> Vec<GraphqlError> {
        let mut errors = Vec::new();
        for entry in &self.entries {
            if errors.len() > MAX_ERRORS {
                break;
            }
            match entry {
                Entry::Error(error) => errors.push(error.clone()),
                Entry::VariablesOf(index) => {
                    if let Definition::Operation(operation) = &document.definitions[*index] {
                        self.variable_errors(operation, &mut errors);
                    }
                }
            }
        }
        if errors.len() > MAX_ERRORS {
            errors.truncate(MAX_ERRORS);
            errors.push(GraphqlError::new(
                "Too many validation errors, error limit reached. Validation aborted.",
            ));
        }
        errors
    }

    fn document(&mut self, document: &'d Document<'d>) {
        for definition in &document.definitions {
            if let Definition::TypeSystem(definition) = definition {
                self.report(|_| {
                    let name = match (&definition.kind, definition.name) {
                        (TypeSystemKind::Schema, _) | (_, None) => "schema".into(),
                        (_, Some(name)) => format!("\"{}\"", name.value),
                    };
                    GraphqlError::new(format!("The {name} definition is not executable."))
                        .at([definition.position])
                });
            }
        }
        let operations = document
            .definitions
            .iter()
            .filter(|definition| matches!(definition, Definition::Operation(_)))
            .count();
        let mut operation_names = HashMap::new();
        let mut fragment_names = HashMap::new();
        let mut cycles = CycleSearch::default();
        for (index, definition) in document.definitions.iter().enumerate() {
            match definition {
                Definition::Operation(operation) => {
                    if let Some(name) = operation.name {
                        self.unique(
                            "There can be only one operation named",
                            name,
                            &mut operation_names,
                        );
                    } else if operations > 1 {
                        self.report(|_| {
                            GraphqlError::new(
                                "This anonymous operation must be the only defined operation.",
                            )
                            .at([operation.position])
                        });
                    }
                    self.definition = operation.position;
                    self.operation(operation);
                    self.entries.push(Entry::VariablesOf(index));
                    if self.complexity > self.options.max_complexity {
                        self.report(|this| {
                            GraphqlError::new(format!(
                                "The query exceeds the maximum complexity of {}. Actual complexity is {}",
                                this.options.max_complexity, this.complexity
                            ))
                        });
                    }
                }
                Definition::Fragment(fragment) => {
                    self.definition = fragment.position;
                    self.fragment(fragment, &mut fragment_names, &mut cycles);
                }
                Definition::TypeSystem(_) => {}
            }
        }
        self.unused_fragments(document);
    }

    fn unique(&mut self, message: &str, name: Name<'d>, known: &mut HashMap<&'d str, usize>) {
        match known.get(name.value) {
            Some(&first) => self.report(|_| {
                GraphqlError::new(format!("{message} \"{}\".", name.value))
                    .at([first, name.position])
            }),
            None => {
                known.insert(name.value, name.position);
            }
        }
    }

    fn unique_group(&mut self, message: &str, prefix: &str, names: impl Iterator<Item = Name<'d>>) {
        let mut groups: IndexMap<&str, Vec<usize>> = IndexMap::new();
        for name in names {
            groups.entry(name.value).or_default().push(name.position);
        }
        for (name, positions) in groups {
            if positions.len() > 1 {
                self.report(|_| {
                    GraphqlError::new(format!("{message} \"{prefix}{name}\".")).at(positions)
                });
            }
        }
    }

    fn operation(&mut self, operation: &'d Operation<'d>) {
        self.unique_group(
            "There can be only one variable named",
            "$",
            operation.variables.iter().map(|variable| variable.name),
        );
        self.unique_directives(&operation.directives);
        self.add_complexity(operation);
        for variable in &operation.variables {
            self.variable_definition(variable);
        }
        let location = match operation.kind {
            OperationKind::Query => "QUERY",
            OperationKind::Mutation => "MUTATION",
            OperationKind::Subscription => "SUBSCRIPTION",
        };
        self.directives(&operation.directives, location, None);
        let place = Place {
            current: self.schema.root(operation.kind),
            ..Place::default()
        };
        self.selections(&operation.selections, place);
    }

    fn variable_definition(&mut self, variable: &'d VariableDefinition<'d>) {
        let type_ref = type_from_node(self.schema, &variable.type_node);
        let is_input = type_ref
            .as_ref()
            .is_some_and(|type_ref| self.schema.is_input(type_ref.named()));
        if type_ref.is_some() && !is_input {
            self.report(|_| {
                GraphqlError::new(format!(
                    "Variable \"${}\" cannot be non-input type \"{}\".",
                    variable.name.value,
                    print_type(&variable.type_node)
                ))
                .at([variable.type_node.position])
            });
        }
        self.unique_directives(&variable.directives);
        self.known_type(variable.type_node.name());
        if let Some(value) = &variable.default_value {
            let place = Input {
                current: type_ref.as_ref().filter(|_| is_input),
                ..Input::default()
            };
            self.value(value, place, false);
        }
        self.directives(&variable.directives, "VARIABLE_DEFINITION", None);
    }

    fn known_type(&mut self, name: Name<'d>) {
        if self.schema.find(name.value).is_some() {
            return;
        }
        self.report(|this| {
            let names = this.schema.names().keys().map(String::as_str);
            let suggestion = did_you_mean(None, &suggestions(name.value, names));
            GraphqlError::new(format!("Unknown type \"{}\".{suggestion}", name.value))
                .at([name.position])
        });
    }

    fn unique_directives(&mut self, directives: &'d [Directive<'d>]) {
        let mut known = HashMap::new();
        for directive in directives {
            let name = directive.name.value;
            if !self.schema.directives().contains_key(name) {
                continue;
            }
            if let Some(&first) = known.get(name) {
                self.report(|_| {
                    GraphqlError::new(format!(
                        "The directive \"@{name}\" can only be used once at this location."
                    ))
                    .at([first, directive.position])
                });
            } else {
                known.insert(name, directive.position);
            }
        }
    }

    fn directives(
        &mut self,
        directives: &'d [Directive<'d>],
        location: &str,
        field: Option<&'d FieldDef>,
    ) {
        for directive in directives {
            let name = directive.name.value;
            let schema = self.schema;
            let definition = schema.directives().get(name);
            match definition {
                None => self.report(|_| {
                    GraphqlError::new(format!("Unknown directive \"@{name}\"."))
                        .at([directive.position])
                }),
                Some(definition) if !definition.locations.contains(&location) => {
                    self.report(|_| {
                        GraphqlError::new(format!(
                            "Directive \"@{name}\" may not be used on {location}."
                        ))
                        .at([directive.position])
                    });
                }
                Some(_) => {}
            }
            if let Some(definition) = definition {
                for argument in &directive.arguments {
                    if !definition.args.contains_key(argument.name.value) {
                        self.unknown_argument(
                            argument,
                            &definition.args,
                            &format!("directive \"@{name}\""),
                        );
                    }
                }
            }
            self.unique_arguments(&directive.arguments);
            let args = definition
                .map(|definition| &definition.args)
                .or(field.map(|field| &field.args));
            for argument in &directive.arguments {
                self.argument_value(argument, args);
            }
            if let Some(definition) = definition {
                self.missing_arguments(
                    &format!("Directive \"@{name}\""),
                    &definition.args,
                    &directive.arguments,
                    directive.position,
                );
            }
        }
    }

    fn unknown_argument(
        &mut self,
        argument: &Argument<'d>,
        args: &IndexMap<String, InputValue>,
        place: &str,
    ) {
        self.report(|_| {
            let name = argument.name.value;
            let suggestion =
                did_you_mean(None, &suggestions(name, args.keys().map(String::as_str)));
            GraphqlError::new(format!(
                "Unknown argument \"{name}\" on {place}.{suggestion}"
            ))
            .at([argument.position])
        });
    }

    fn unique_arguments(&mut self, arguments: &'d [Argument<'d>]) {
        self.unique_group(
            "There can be only one argument named",
            "",
            arguments.iter().map(|argument| argument.name),
        );
    }

    fn argument_value(
        &mut self,
        argument: &'d Argument<'d>,
        args: Option<&'d IndexMap<String, InputValue>>,
    ) {
        let definition = args.and_then(|args| args.get(argument.name.value));
        let input = Input {
            current: definition.map(|definition| &definition.type_ref),
            has_default: definition.is_some_and(|definition| definition.default_value.is_some()),
        };
        self.value(&argument.value, input, false);
    }

    fn missing_arguments(
        &mut self,
        place: &str,
        args: &IndexMap<String, InputValue>,
        arguments: &[Argument<'d>],
        position: usize,
    ) {
        for (name, definition) in args {
            let is_given = || arguments.iter().any(|argument| argument.name.value == name);
            if definition.is_required() && !is_given() {
                self.report(|this| {
                    GraphqlError::new(format!(
                        "{place} argument \"{name}\" of type \"{}\" is required, but it was not provided.",
                        this.schema.describe(&definition.type_ref)
                    ))
                    .at([position])
                });
            }
        }
    }

    fn selections(&mut self, selections: &'d SelectionSet<'d>, place: Place<'d>) {
        let parent = place.current.filter(|id| self.schema.is_composite(*id));
        self.overlapping_fields(parent, selections);
        let place = Place { parent, ..place };
        for selection in &selections.items {
            match selection {
                Selection::Field(field) => self.field(field, place),
                Selection::Spread(spread) => self.spread(spread, place),
                Selection::Inline(fragment) => self.inline_fragment(fragment, place),
            }
        }
    }

    fn field(&mut self, field: &'d Field<'d>, place: Place<'d>) {
        let schema = self.schema;
        let name = field.name.value;
        let definition = place.parent.and_then(|parent| schema.field(parent, name));
        if let Some(definition) = definition {
            let is_leaf = schema.is_leaf(definition.type_ref.named());
            match &field.selections {
                Some(selections) if is_leaf => self.report(|_| {
                    GraphqlError::new(format!(
                        "Field \"{name}\" must not have a selection since type \"{}\" has no subfields.",
                        schema.describe(&definition.type_ref)
                    ))
                    .at([selections.position])
                }),
                None if !is_leaf => self.report(|_| {
                    GraphqlError::new(format!(
                        "Field \"{name}\" of type \"{}\" must have a selection of subfields. Did you mean \"{name} {{ ... }}\"?",
                        schema.describe(&definition.type_ref)
                    ))
                    .at([field.position])
                }),
                _ => {}
            }
        } else if let Some(parent) = place.parent {
            self.report(|_| {
                GraphqlError::new(format!(
                    "Cannot query field \"{name}\" on type \"{}\".{}",
                    schema.get(parent).name,
                    suggest_field(schema, parent, name)
                ))
                .at([field.position])
            });
        }
        self.unique_directives(&field.directives);
        self.unique_arguments(&field.arguments);
        if matches!(name, "__schema" | "__type") {
            let mut selections = field.selections.iter();
            let refused = if self.options.is_introspection_blocked {
                Some(
                    "GraphQL introspection is not allowed, but the query contained __schema or __type",
                )
            } else if selections
                .any(|selections| depth::is_introspection_too_deep(selections, &self.fragments))
            {
                Some("Maximum introspection depth exceeded")
            } else {
                None
            };
            if let Some(message) = refused {
                self.report(|_| GraphqlError::new(message).at([field.position]));
            }
        }

        for argument in &field.arguments {
            if let (Some(definition), Some(parent)) = (definition, place.parent)
                && !definition.args.contains_key(argument.name.value)
            {
                let place = format!("field \"{}.{name}\"", schema.get(parent).name);
                self.unknown_argument(argument, &definition.args, &place);
            }
            self.argument_value(argument, definition.map(|definition| &definition.args));
        }
        self.directives(&field.directives, "FIELD", definition);
        if let Some(selections) = &field.selections {
            let place = Place {
                parent: None,
                current: definition.map(|definition| definition.type_ref.named()),
                field: definition,
            };
            self.selections(selections, place);
        }
        if let Some(definition) = definition {
            self.missing_arguments(
                &format!("Field \"{name}\""),
                &definition.args,
                &field.arguments,
                field.position,
            );
        }
    }

    fn spread(&mut self, spread: &'d Spread<'d>, place: Place<'d>) {
        let schema = self.schema;
        let name = spread.name.value;
        let fragment = self.fragments.get(name).copied();
        match fragment {
            None => self.report(|_| {
                GraphqlError::new(format!("Unknown fragment \"{name}\"."))
                    .at([spread.name.position])
            }),
            Some(fragment) => {
                let condition = schema
                    .find(fragment.type_condition.value)
                    .filter(|id| schema.is_composite(*id));
                if let (Some(condition), Some(parent)) = (condition, place.parent)
                    && !schema.do_overlap(condition, parent)
                {
                    self.report(|_| {
                        GraphqlError::new(format!(
                            "Fragment \"{name}\" cannot be spread here as objects of type \"{}\" can never be of type \"{}\".",
                            schema.get(parent).name,
                            schema.get(condition).name
                        ))
                        .at([spread.position])
                    });
                }
            }
        }
        self.unique_directives(&spread.directives);
        self.directives(&spread.directives, "FRAGMENT_SPREAD", place.field);
    }

    fn inline_fragment(&mut self, fragment: &'d InlineFragment<'d>, place: Place<'d>) {
        let schema = self.schema;
        let current = match fragment.type_condition {
            None => place.current,
            Some(condition) => {
                let id = schema.find(condition.value);
                if id.is_some_and(|id| !schema.is_composite(id)) {
                    self.report(|_| {
                        GraphqlError::new(format!(
                            "Fragment cannot condition on non composite type \"{}\".",
                            condition.value
                        ))
                        .at([condition.position])
                    });
                }
                id
            }
        };
        let object = current.filter(|id| schema.is_composite(*id));
        if let (Some(object), Some(parent)) = (object, place.parent)
            && !schema.do_overlap(object, parent)
        {
            self.report(|_| {
                GraphqlError::new(format!(
                    "Fragment cannot be spread here as objects of type \"{}\" can never be of type \"{}\".",
                    schema.get(parent).name,
                    schema.get(object).name
                ))
                .at([fragment.position])
            });
        }
        self.unique_directives(&fragment.directives);
        if let Some(condition) = fragment.type_condition {
            self.known_type(condition);
        }
        self.directives(&fragment.directives, "INLINE_FRAGMENT", place.field);
        self.selections(&fragment.selections, Place { current, ..place });
    }

    fn fragment(
        &mut self,
        fragment: &'d Fragment<'d>,
        names: &mut HashMap<&'d str, usize>,
        cycles: &mut CycleSearch<'d>,
    ) {
        let schema = self.schema;
        let condition = fragment.type_condition;
        let id = schema.find(condition.value);
        if id.is_some_and(|id| !schema.is_composite(id)) {
            self.report(|_| {
                GraphqlError::new(format!(
                    "Fragment \"{}\" cannot condition on non composite type \"{}\".",
                    fragment.name.value, condition.value
                ))
                .at([condition.position])
            });
        }
        self.unique("There can be only one fragment named", fragment.name, names);
        if self.has_cycles {
            self.find_cycles(fragment, cycles);
        }
        self.unique_directives(&fragment.directives);
        self.known_type(condition);
        self.directives(&fragment.directives, "FRAGMENT_DEFINITION", None);
        let place = Place {
            current: id,
            ..Place::default()
        };
        self.selections(&fragment.selections, place);
    }

    fn find_cycles(&mut self, fragment: &'d Fragment<'d>, search: &mut CycleSearch<'d>) {
        let name = fragment.name.value;
        if !search.visited.insert(name) {
            return;
        }
        let spreads = spreads_of(&fragment.selections);
        if spreads.is_empty() {
            return;
        }
        search.positions.insert(name, search.path.len());
        for spread in spreads {
            let target = spread.name.value;
            search.path.push(spread);
            match search.positions.get(target) {
                None => {
                    if let Some(fragment) = self.fragments.get(target).copied() {
                        self.find_cycles(fragment, search);
                    }
                }
                Some(&start) => {
                    let cycle = &search.path[start..];
                    self.report(|_| {
                        let via: Vec<_> = cycle[..cycle.len() - 1]
                            .iter()
                            .map(|spread| format!("\"{}\"", spread.name.value))
                            .collect();
                        let via = if via.is_empty() {
                            String::new()
                        } else {
                            format!(" via {}", via.join(", "))
                        };
                        GraphqlError::new(format!(
                            "Cannot spread fragment \"{target}\" within itself{via}."
                        ))
                        .at(cycle.iter().map(|spread| spread.position))
                    });
                }
            }
            search.path.pop();
        }
        search.positions.remove(name);
    }

    fn unused_fragments(&mut self, document: &'d Document<'d>) {
        let mut used = HashSet::new();
        for definition in &document.definitions {
            if let Definition::Operation(operation) = definition {
                let fragments = self.referenced_fragments(operation);
                used.extend(fragments.iter().map(|fragment| fragment.name.value));
            }
        }
        for definition in &document.definitions {
            if let Definition::Fragment(fragment) = definition
                && !used.contains(fragment.name.value)
            {
                self.report(|_| {
                    GraphqlError::new(format!(
                        "Fragment \"{}\" is never used.",
                        fragment.name.value
                    ))
                    .at([fragment.position])
                });
            }
        }
    }

    fn referenced_fragments(&self, operation: &'d Operation<'d>) -> Vec<&'d Fragment<'d>> {
        let mut found = Vec::new();
        let mut names = HashSet::new();
        let mut open = vec![&operation.selections];
        while let Some(selections) = open.pop() {
            for spread in spreads_of(selections) {
                if names.insert(spread.name.value)
                    && let Some(fragment) = self.fragments.get(spread.name.value)
                {
                    found.push(*fragment);
                    open.push(&fragment.selections);
                }
            }
        }
        found
    }

    fn value(&mut self, node: &'d ValueNode<'d>, input: Input<'_>, is_checked: bool) {
        let schema = self.schema;
        match &node.kind {
            ValueKind::Variable(name) => {
                let usage = Usage {
                    name: name.value,
                    position: node.position,
                    type_ref: input.current.cloned(),
                    has_default: input.has_default,
                };
                self.usages.entry(self.definition).or_default().push(usage);
            }
            ValueKind::List(items) => {
                let list = input.current.map(TypeRef::nullable);
                let item = match list {
                    Some(TypeRef::List(inner)) => Some(&**inner),
                    other => other,
                };
                let is_list = matches!(list, Some(TypeRef::List(_)));
                if !is_checked && !is_list {
                    self.check_value(node, item);
                }
                let input = Input {
                    current: item,
                    has_default: false,
                };
                for item in items {
                    self.value(item, input, is_checked || !is_list);
                }
            }
            ValueKind::Object(fields) => {
                let object = input.current.map(TypeRef::named);
                let inputs = object.and_then(|id| match &schema.get(id).kind {
                    TypeKind::Input(inputs) => Some((&schema.get(id).name, inputs)),
                    _ => None,
                });
                let is_checked = is_checked
                    || inputs.is_none() && {
                        self.check_value(node, input.current);
                        true
                    };
                if let (Some((name, inputs)), false) = (inputs, is_checked) {
                    for (field, definition) in inputs {
                        if definition.is_required()
                            && !fields.iter().any(|node| node.name.value == field)
                        {
                            self.report(|_| {
                                GraphqlError::new(format!(
                                    "Field \"{name}.{field}\" of required type \"{}\" was not provided.",
                                    schema.describe(&definition.type_ref)
                                ))
                                .at([node.position])
                            });
                        }
                    }
                }
                let mut known = HashMap::new();
                for field in fields {
                    let definition = inputs.and_then(|(_, inputs)| inputs.get(field.name.value));
                    if let (Some((name, inputs)), None, false) = (inputs, definition, is_checked) {
                        self.report(|_| {
                            let suggestion = did_you_mean(
                                None,
                                &suggestions(field.name.value, inputs.keys().map(String::as_str)),
                            );
                            GraphqlError::new(format!(
                                "Field \"{}\" is not defined by type \"{name}\".{suggestion}",
                                field.name.value
                            ))
                            .at([field.position])
                        });
                    }
                    self.unique(
                        "There can be only one input field named",
                        field.name,
                        &mut known,
                    );
                    let input = Input {
                        current: definition.map(|definition| &definition.type_ref),
                        has_default: definition
                            .is_some_and(|definition| definition.default_value.is_some()),
                    };
                    self.value(&field.value, input, is_checked);
                }
            }
            ValueKind::Null => {
                if let Some(type_ref) = input.current.filter(|type_ref| type_ref.is_non_null())
                    && !is_checked
                {
                    self.unexpected(node, type_ref, "");
                }
            }
            _ if !is_checked => self.check_value(node, input.current),
            _ => {}
        }
    }

    fn unexpected(&mut self, node: &ValueNode<'d>, type_ref: &TypeRef, details: &str) {
        self.report(|this| {
            GraphqlError::new(format!(
                "Expected value of type \"{}\", found {}{}",
                this.schema.describe(type_ref),
                print_value(node),
                if details.is_empty() { "." } else { details }
            ))
            .at([node.position])
        });
    }

    fn check_value(&mut self, node: &ValueNode<'d>, type_ref: Option<&TypeRef>) {
        let Some(type_ref) = type_ref else { return };
        match parse_literal(self.schema, node, type_ref, None) {
            Ok(_) => {}
            Err(LiteralError::Reported(error)) => self.report(|_| error),
            Err(LiteralError::Described(text)) => {
                self.unexpected(node, type_ref, &format!("; {text}"));
            }
            Err(LiteralError::Unknown) => self.unexpected(node, type_ref, ""),
        }
    }

    fn variable_errors(&self, operation: &'d Operation<'d>, errors: &mut Vec<GraphqlError>) {
        let fragments = self.referenced_fragments(operation);
        let usages: Vec<&Usage<'d>> = std::iter::once(operation.position)
            .chain(fragments.iter().map(|fragment| fragment.position))
            .filter_map(|position| self.usages.get(&position))
            .flatten()
            .collect();
        let definitions: HashMap<_, _> = operation
            .variables
            .iter()
            .map(|variable| (variable.name.value, variable))
            .collect();
        let limit = MAX_ERRORS + 1 - errors.len().min(MAX_ERRORS + 1);
        let undefined = usages
            .iter()
            .filter(|usage| !definitions.contains_key(usage.name))
            .map(|usage| {
                let by = operation
                    .name
                    .map(|name| format!(" by operation \"{}\"", name.value))
                    .unwrap_or_default();
                GraphqlError::new(format!("Variable \"${}\" is not defined{by}.", usage.name))
                    .at([usage.position, operation.position])
            });
        let used: HashSet<_> = usages.iter().map(|usage| usage.name).collect();
        let unused = operation
            .variables
            .iter()
            .filter(|variable| !used.contains(variable.name.value))
            .map(|variable| {
                let place = operation
                    .name
                    .map(|name| format!(" in operation \"{}\"", name.value))
                    .unwrap_or_default();
                GraphqlError::new(format!(
                    "Variable \"${}\" is never used{place}.",
                    variable.name.value
                ))
                .at([variable.position])
            });
        let misplaced = usages.iter().filter_map(|usage| {
            let definition = definitions.get(usage.name)?;
            let expected = usage.type_ref.as_ref()?;
            let actual = type_from_node(self.schema, &definition.type_node)?;
            let has_default = definition
                .default_value
                .as_ref()
                .is_some_and(|value| !matches!(value.kind, ValueKind::Null));
            let is_allowed = match expected {
                TypeRef::NonNull(inner) if !actual.is_non_null() => {
                    (has_default || usage.has_default) && self.schema.is_subtype(&actual, inner)
                }
                _ => self.schema.is_subtype(&actual, expected),
            };
            (!is_allowed).then(|| {
                GraphqlError::new(format!(
                    "Variable \"${}\" of type \"{}\" used in position expecting type \"{}\".",
                    usage.name,
                    self.schema.describe(&actual),
                    self.schema.describe(expected)
                ))
                .at([definition.position, usage.position])
            })
        });
        errors.extend(undefined.chain(unused).chain(misplaced).take(limit));
    }
}

#[derive(Default)]
struct CycleSearch<'d> {
    visited: HashSet<&'d str>,
    path: Vec<&'d Spread<'d>>,
    positions: HashMap<&'d str, usize>,
}

pub fn spreads_of<'d>(selections: &'d SelectionSet<'d>) -> Vec<&'d Spread<'d>> {
    let mut spreads = Vec::new();
    let mut open = vec![selections];
    while let Some(selections) = open.pop() {
        for selection in &selections.items {
            match selection {
                Selection::Spread(spread) => spreads.push(spread),
                Selection::Field(field) => open.extend(&field.selections),
                Selection::Inline(fragment) => open.push(&fragment.selections),
            }
        }
    }
    spreads
}

fn suggest_field(schema: &Schema, parent: TypeId, name: &str) -> String {
    if let Some(fields) = schema.fields(parent) {
        return did_you_mean(None, &suggestions(name, fields.keys().map(String::as_str)));
    }
    let mut types: Vec<&str> = schema
        .possible_types(&parent)
        .iter()
        .filter(|id| {
            schema
                .fields(**id)
                .is_some_and(|fields| fields.contains_key(name))
        })
        .map(|id| schema.get(*id).name.as_str())
        .collect();
    types.sort_by(|one, two| natural_compare(one, two));
    did_you_mean(Some("to use an inline fragment on"), &types)
}
