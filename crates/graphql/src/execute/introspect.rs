use cargohold_contracts::{Document as Values, Value};

use super::{Execution, Path, plan::Group};
use crate::{
    error::Result,
    language::ast::OperationKind,
    schema::{DirectiveDef, EnumValue, FieldDef, InputValue, TypeKind, TypeRef},
};

enum Node<'d> {
    Leaf(Value),
    List(Vec<Node<'d>>),
    Schema,
    Type(TypeRef),
    Field(&'d str, &'d FieldDef),
    Input(&'d str, &'d InputValue),
    EnumValue(&'d str, &'d EnumValue),
    Directive(&'d str, &'d DirectiveDef),
}

fn leaf(value: impl Into<Value>) -> Node<'static> {
    Node::Leaf(value.into())
}

fn list<'d>(nodes: impl IntoIterator<Item = Node<'d>>) -> Node<'d> {
    Node::List(nodes.into_iter().collect())
}

fn list_types<'d>(types: impl IntoIterator<Item = impl Into<TypeRef>>) -> Node<'d> {
    list(types.into_iter().map(|id| Node::Type(id.into())))
}

fn deprecation(name: &str, reason: Option<&str>) -> Node<'static> {
    if name == "isDeprecated" {
        leaf(reason.is_some())
    } else {
        leaf(reason)
    }
}

impl<'d> Execution<'d> {
    pub fn introspect(&self, group: &Group<'d>, path: &Path<'d>) -> Result<Value> {
        let args = group.args(self).as_ref().map_err(Clone::clone)?;
        let node = match group.name() {
            "__typename" => leaf(self.schema.get(group.parent).name.as_str()),
            "__schema" => Node::Schema,
            _ => args
                .get("name")
                .and_then(Value::as_str)
                .and_then(|name| self.schema.find(name))
                .map_or(Node::Leaf(Value::Null), |id| Node::Type(id.into())),
        };
        self.complete_node(group, node, path)
    }

    fn complete_node(&self, group: &Group<'d>, node: Node<'d>, path: &Path<'d>) -> Result<Value> {
        match node {
            Node::Leaf(value) => Ok(value),
            Node::List(nodes) => nodes
                .into_iter()
                .enumerate()
                .map(|(index, node)| self.complete_node(group, node, &path.item(index)))
                .collect(),
            node => {
                let selection = group.selection(self, group.field.type_ref.named())?;
                let mut object = Values::with_capacity(selection.len());
                for group in selection {
                    let path = path.field(group.key);
                    let result = match self.meta_field(&node, group) {
                        Ok(node) => self.complete_node(group, node, &path),
                        Err(error) => Err(error),
                    };
                    let value = self.finish(result, &group.field.type_ref, group, &path)?;
                    object.insert(group.key.into(), value);
                }
                Ok(object.into())
            }
        }
    }

    fn meta_field(&self, node: &Node<'d>, group: &Group<'d>) -> Result<Node<'d>> {
        let schema = self.schema;
        let args = group.args(self).as_ref().map_err(Clone::clone)?;
        let with_deprecated = args.get("includeDeprecated") == Some(&Value::Bool(true));
        let inputs = |inputs: &'d indexmap::IndexMap<String, InputValue>| {
            list(
                inputs
                    .iter()
                    .filter(|(_, input)| with_deprecated || input.deprecation.is_none())
                    .map(|(name, input)| Node::Input(name, input)),
            )
        };
        let name = group.name();
        if name == "__typename" {
            return Ok(leaf(schema.get(group.parent).name.as_str()));
        }
        Ok(match node {
            Node::Leaf(_) | Node::List(_) => leaf(Value::Null),
            Node::Schema => {
                let root = |kind| {
                    schema
                        .root(kind)
                        .map_or(Node::Leaf(Value::Null), |id| Node::Type(id.into()))
                };
                match name {
                    "types" => list_types(schema.names().values().copied()),
                    "queryType" => root(OperationKind::Query),
                    "mutationType" => root(OperationKind::Mutation),
                    "subscriptionType" => root(OperationKind::Subscription),
                    "directives" => list(
                        schema
                            .directives()
                            .iter()
                            .map(|(name, directive)| Node::Directive(name, directive)),
                    ),
                    _ => leaf(Value::Null),
                }
            }
            Node::Type(TypeRef::List(inner)) => match name {
                "kind" => leaf("LIST"),
                "ofType" => Node::Type(TypeRef::clone(inner)),
                _ => leaf(Value::Null),
            },
            Node::Type(TypeRef::NonNull(inner)) => match name {
                "kind" => leaf("NON_NULL"),
                "ofType" => Node::Type(TypeRef::clone(inner)),
                _ => leaf(Value::Null),
            },
            Node::Type(TypeRef::Named(id)) => {
                let definition = schema.get(*id);
                match (name, &definition.kind) {
                    ("kind", kind) => leaf(match kind {
                        TypeKind::Scalar(_) => "SCALAR",
                        TypeKind::Enum(_) => "ENUM",
                        TypeKind::Object { .. } => "OBJECT",
                        TypeKind::Union { .. } => "UNION",
                        TypeKind::Input(_) => "INPUT_OBJECT",
                    }),
                    ("name", _) => leaf(definition.name.as_str()),
                    ("description", _) => leaf(definition.description.as_deref()),
                    ("specifiedByURL", TypeKind::Scalar(scalar)) => leaf(scalar.specified_by()),
                    ("fields", TypeKind::Object { fields, .. }) => list(
                        fields
                            .iter()
                            .filter(|(_, field)| with_deprecated || field.deprecation.is_none())
                            .map(|(name, field)| Node::Field(name, field)),
                    ),
                    ("interfaces", TypeKind::Object { .. }) => list([]),
                    ("possibleTypes", TypeKind::Union { types, .. }) => {
                        list_types(types.iter().copied())
                    }
                    ("enumValues", TypeKind::Enum(values)) => list(
                        values
                            .iter()
                            .filter(|(_, value)| with_deprecated || value.deprecation.is_none())
                            .map(|(name, value)| Node::EnumValue(name, value)),
                    ),
                    ("inputFields", TypeKind::Input(fields)) => inputs(fields),
                    _ => leaf(Value::Null),
                }
            }
            Node::Field(own_name, field) => match name {
                "name" => leaf(*own_name),
                "description" => leaf(field.description.as_deref()),
                "args" => inputs(&field.args),
                "type" => Node::Type(field.type_ref.clone()),
                _ => deprecation(name, field.deprecation.as_deref()),
            },
            Node::Input(own_name, input) => match name {
                "name" => leaf(*own_name),
                "description" => leaf(input.description.as_deref()),
                "type" => Node::Type(input.type_ref.clone()),
                "defaultValue" => leaf(
                    input
                        .default_value
                        .as_ref()
                        .and_then(|value| schema.print_default(value, &input.type_ref)),
                ),
                _ => deprecation(name, input.deprecation.as_deref()),
            },
            Node::EnumValue(own_name, value) => match name {
                "name" => leaf(*own_name),
                "description" => leaf(value.description.as_deref()),
                _ => deprecation(name, value.deprecation.as_deref()),
            },
            Node::Directive(own_name, directive) => match name {
                "name" => leaf(*own_name),
                "description" => leaf(directive.description),
                "isRepeatable" => leaf(false),
                "locations" => list(directive.locations.iter().map(|name| leaf(*name))),
                "args" => inputs(&directive.args),
                _ => leaf(Value::Null),
            },
        })
    }
}
