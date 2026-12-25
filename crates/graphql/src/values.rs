use cargohold_contracts::{Document, PathSegment, Value};
use indexmap::IndexMap;

use crate::{
    error::{GraphqlError, Result},
    language::{
        ast::{Argument, TypeNode, TypeNodeKind, ValueKind, ValueNode, VariableDefinition},
        print_type, print_value,
    },
    schema::{
        InputValue, LiteralError, Schema, TypeKind, TypeRef, parse_enum_literal, parse_enum_value,
    },
    text::{did_you_mean, inspect, suggestions},
};

pub fn type_from_node(schema: &Schema, node: &TypeNode<'_>) -> Option<TypeRef> {
    Some(match &node.kind {
        TypeNodeKind::Named(name) => schema.find(name)?.into(),
        TypeNodeKind::List(inner) => type_from_node(schema, inner)?.list(),
        TypeNodeKind::NonNull(inner) => type_from_node(schema, inner)?.non_null(),
    })
}

pub fn parse_literal(
    schema: &Schema,
    node: &ValueNode<'_>,
    type_ref: &TypeRef,
    variables: Option<&Document>,
) -> Result<Value, LiteralError> {
    let definition = schema.get(type_ref.named());
    match &definition.kind {
        TypeKind::Scalar(scalar) => scalar.parse_literal(node, variables),
        TypeKind::Enum(values) => Ok(parse_enum_literal(&definition.name, values, node)?),
        _ => Err(LiteralError::Unknown),
    }
}

fn is_missing(node: &ValueNode<'_>, variables: Option<&Document>) -> bool {
    matches!(&node.kind, ValueKind::Variable(name)
        if !variables.is_some_and(|variables| variables.contains_key(name.value)))
}

pub fn value_from_literal(
    schema: &Schema,
    node: &ValueNode<'_>,
    type_ref: &TypeRef,
    variables: Option<&Document>,
) -> Option<Value> {
    if let ValueKind::Variable(name) = &node.kind {
        let value = variables?.get(name.value)?;
        if value.is_null() && type_ref.is_non_null() {
            return None;
        }
        return Some(value.clone());
    }
    match type_ref {
        TypeRef::NonNull(inner) => {
            if matches!(node.kind, ValueKind::Null) {
                return None;
            }
            value_from_literal(schema, node, inner, variables)
        }
        _ if matches!(node.kind, ValueKind::Null) => Some(Value::Null),
        TypeRef::List(inner) => {
            let ValueKind::List(items) = &node.kind else {
                return Some(vec![value_from_literal(schema, node, inner, variables)?].into());
            };
            let mut values = Vec::with_capacity(items.len());
            for item in items {
                if !is_missing(item, variables) {
                    values.push(value_from_literal(schema, item, inner, variables)?);
                } else if inner.is_non_null() {
                    return None;
                } else {
                    values.push(Value::Null);
                }
            }
            Some(values.into())
        }
        TypeRef::Named(id) => {
            let TypeKind::Input(fields) = &schema.get(*id).kind else {
                return parse_literal(schema, node, type_ref, variables).ok();
            };
            let ValueKind::Object(nodes) = &node.kind else {
                return None;
            };
            let mut object = Document::new();
            for (name, field) in fields {
                let given = nodes
                    .iter()
                    .rev()
                    .find(|node| node.name.value == name)
                    .filter(|node| !is_missing(&node.value, variables));
                if let Some(node) = given {
                    let value =
                        value_from_literal(schema, &node.value, &field.type_ref, variables)?;
                    object.insert(name.clone(), value);
                } else if let Some(value) = &field.default_value {
                    object.insert(name.clone(), value.clone());
                } else if field.type_ref.is_non_null() {
                    return None;
                }
            }
            Some(object.into())
        }
    }
}

pub fn argument_values(
    schema: &Schema,
    definitions: &IndexMap<String, InputValue>,
    position: usize,
    arguments: &[Argument<'_>],
    variables: &Document,
) -> Result<Document> {
    let mut values = Document::new();
    for (name, definition) in definitions {
        let type_ref = &definition.type_ref;
        let argument = arguments
            .iter()
            .rev()
            .find(|argument| argument.name.value == name);
        let Some(argument) = argument else {
            if let Some(value) = &definition.default_value {
                values.insert(name.clone(), value.clone());
            } else if type_ref.is_non_null() {
                return Err(GraphqlError::new(format!(
                    "Argument \"{name}\" of required type \"{}\" was not provided.",
                    schema.describe(type_ref)
                ))
                .at([position]));
            }
            continue;
        };
        let node = &argument.value;
        let mut is_null = matches!(node.kind, ValueKind::Null);
        if let ValueKind::Variable(variable) = &node.kind {
            let Some(value) = variables.get(variable.value) else {
                if let Some(value) = &definition.default_value {
                    values.insert(name.clone(), value.clone());
                } else if type_ref.is_non_null() {
                    return Err(GraphqlError::new(format!(
                        "Argument \"{name}\" of required type \"{}\" was provided the variable \"${}\" which was not provided a runtime value.",
                        schema.describe(type_ref),
                        variable.value
                    ))
                    .at([node.position]));
                }
                continue;
            };
            is_null = value.is_null();
        }
        if is_null && type_ref.is_non_null() {
            return Err(GraphqlError::new(format!(
                "Argument \"{name}\" of non-null type \"{}\" must not be null.",
                schema.describe(type_ref)
            ))
            .at([node.position]));
        }
        let value =
            value_from_literal(schema, node, type_ref, Some(variables)).ok_or_else(|| {
                GraphqlError::new(format!(
                    "Argument \"{name}\" has invalid value {}.",
                    print_value(node)
                ))
                .at([node.position])
            })?;
        values.insert(name.clone(), value);
    }
    Ok(values)
}

pub fn variable_values(
    schema: &Schema,
    definitions: &[VariableDefinition<'_>],
    inputs: &Document,
    max_errors: usize,
) -> Result<Document, Vec<GraphqlError>> {
    let mut coercion = Coercion {
        schema,
        name: "",
        position: 0,
        path: Vec::new(),
        errors: Vec::new(),
        max_errors,
    };
    let mut values = Document::new();
    for definition in definitions {
        if coercion.is_full() {
            break;
        }
        let name = definition.name.value;
        coercion.name = name;
        coercion.position = definition.position;
        let type_ref = type_from_node(schema, &definition.type_node)
            .filter(|type_ref| schema.is_input(type_ref.named()));
        let Some(type_ref) = type_ref else {
            coercion.report(
                format!(
                    "Variable \"${name}\" expected value of type \"{}\" which cannot be used as an input type.",
                    print_type(&definition.type_node)
                ),
                definition.type_node.position,
            );
            continue;
        };
        match inputs.get(name) {
            None => {
                if let Some(node) = &definition.default_value {
                    let value = value_from_literal(schema, node, &type_ref, None);
                    values.insert(name.into(), value.into());
                } else if type_ref.is_non_null() {
                    coercion.report(
                        format!(
                            "Variable \"${name}\" of required type \"{}\" was not provided.",
                            schema.describe(&type_ref)
                        ),
                        definition.position,
                    );
                }
            }
            Some(Value::Null) if type_ref.is_non_null() => coercion.report(
                format!(
                    "Variable \"${name}\" of non-null type \"{}\" must not be null.",
                    schema.describe(&type_ref)
                ),
                definition.position,
            ),
            Some(value) => {
                if let Some(value) = coercion.coerce(value, &type_ref) {
                    values.insert(name.into(), value);
                }
            }
        }
    }
    if coercion.errors.is_empty() {
        Ok(values)
    } else {
        Err(coercion.errors)
    }
}

struct Coercion<'a> {
    schema: &'a Schema,
    name: &'a str,
    position: usize,
    path: Vec<PathSegment>,
    errors: Vec<GraphqlError>,
    max_errors: usize,
}

impl Coercion<'_> {
    fn is_full(&self) -> bool {
        self.errors.len() > self.max_errors
    }

    fn report(&mut self, message: String, position: usize) {
        if self.errors.len() < self.max_errors {
            self.errors.push(GraphqlError::new(message).at([position]));
        } else if !self.is_full() {
            self.errors.push(GraphqlError::new(
                "Too many errors processing variables, error limit reached. Execution aborted.",
            ));
        }
    }

    fn invalid(&mut self, value: &Value, message: &str) {
        let mut text = format!(
            "Variable \"${}\" got invalid value {}",
            self.name,
            inspect(value)
        );
        if !self.path.is_empty() {
            text += &format!(" at \"{}", self.name);
            for segment in &self.path {
                match segment {
                    PathSegment::Index(index) => text += &format!("[{index}]"),
                    PathSegment::Key(key) => text += &format!(".{key}"),
                }
            }
            text.push('"');
        }
        self.report(format!("{text}; {message}"), self.position);
    }

    fn coerce(&mut self, value: &Value, type_ref: &TypeRef) -> Option<Value> {
        if self.is_full() {
            return None;
        }
        let schema = self.schema;
        match type_ref {
            TypeRef::NonNull(inner) => {
                if value.is_null() {
                    let message = format!(
                        "Expected non-nullable type \"{}\" not to be null.",
                        schema.describe(type_ref)
                    );
                    self.invalid(value, &message);
                    return None;
                }
                self.coerce(value, inner)
            }
            _ if value.is_null() => Some(Value::Null),
            TypeRef::List(inner) => {
                let Value::Array(items) = value else {
                    return self.coerce(value, inner).map(|value| vec![value].into());
                };
                let mut values = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    self.path.push(PathSegment::Index(index));
                    values.extend(self.coerce(item, inner));
                    self.path.pop();
                }
                Some(values.into())
            }
            TypeRef::Named(id) => {
                let definition = schema.get(*id);
                let name = &definition.name;
                let parsed = match &definition.kind {
                    TypeKind::Input(fields) => return self.coerce_object(value, name, fields),
                    TypeKind::Scalar(scalar) => scalar.parse_value(value),
                    TypeKind::Enum(values) => {
                        parse_enum_value(name, values, value).map_err(Into::into)
                    }
                    _ => Err(LiteralError::Unknown),
                };
                let message = match parsed {
                    Ok(value) => return Some(value),
                    Err(LiteralError::Reported(error)) => error.message,
                    Err(LiteralError::Described(text)) => {
                        format!("Expected type \"{name}\". {text}")
                    }
                    Err(LiteralError::Unknown) => format!("Expected type \"{name}\"."),
                };
                self.invalid(value, &message);
                None
            }
        }
    }

    fn coerce_object(
        &mut self,
        value: &Value,
        type_name: &str,
        fields: &IndexMap<String, InputValue>,
    ) -> Option<Value> {
        let input = match value {
            Value::Object(input) => input,
            Value::Array(items) => &items
                .iter()
                .enumerate()
                .map(|(index, item)| (index.to_string(), item.clone()))
                .collect(),
            _ => {
                let message = format!("Expected type \"{type_name}\" to be an object.");
                self.invalid(value, &message);
                return None;
            }
        };
        let mut object = Document::new();
        for (name, field) in fields {
            let Some(given) = input.get(name) else {
                if let Some(value) = &field.default_value {
                    object.insert(name.clone(), value.clone());
                } else if field.type_ref.is_non_null() {
                    let message = format!(
                        "Field \"{name}\" of required type \"{}\" was not provided.",
                        self.schema.describe(&field.type_ref)
                    );
                    self.invalid(value, &message);
                }
                continue;
            };
            self.path.push(PathSegment::Key(name.as_str().into()));
            let coerced = self.coerce(given, &field.type_ref);
            self.path.pop();
            if let Some(coerced) = coerced {
                object.insert(name.clone(), coerced);
            }
        }
        for name in input.keys().filter(|name| !fields.contains_key(*name)) {
            if self.is_full() {
                break;
            }
            let suggestion =
                did_you_mean(None, &suggestions(name, fields.keys().map(String::as_str)));
            let message =
                format!("Field \"{name}\" is not defined by type \"{type_name}\".{suggestion}");
            self.invalid(value, &message);
        }
        Some(object.into())
    }
}
