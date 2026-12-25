use super::*;
use crate::language::{
    ast::{
        Definition, Directive, InputValueDefinition, TypeNode, TypeNodeKind, TypeSystemKind,
        ValueKind, ValueNode,
    },
    parse, parse_type,
};
use cargohold_contracts::{GraphqlOperation, Value};

impl Builder<'_> {
    pub fn custom(&mut self) -> Result<()> {
        let graphql = &self.config.graphql;
        let definitions = graphql.type_definitions.as_deref().unwrap_or_default();
        let mut own = HashMap::new();
        if !definitions.trim().is_empty() {
            self.define(definitions, &mut own)?;
        }
        for operation in &graphql.queries {
            let field = self.operation(operation, &own)?;
            self.query.insert(operation.name.clone(), field);
        }
        for operation in &graphql.mutations {
            let field = self.operation(operation, &own)?;
            self.mutation.insert(operation.name.clone(), field);
        }
        Ok(())
    }

    fn operation(
        &mut self,
        operation: &GraphqlOperation,
        own: &HashMap<String, TypeId>,
    ) -> Result<FieldDef> {
        let output = self.type_ref(&parse_type(&operation.output)?, own)?;
        let mut args = Vec::with_capacity(operation.args.len());
        for (name, arg) in &operation.args {
            args.push((name.as_str(), self.type_ref(&parse_type(arg)?, own)?));
        }
        let resolver = Resolver::Custom(Arc::new(operation.clone()));
        Ok(FieldDef {
            description: operation.description.clone(),
            ..FieldDef::new(output, resolver).args(args)
        })
    }

    fn define(&mut self, source: &str, own: &mut HashMap<String, TypeId>) -> Result<()> {
        let document = parse(source)?;
        let mut added = Vec::new();
        for definition in &document.definitions {
            let Definition::TypeSystem(definition) = definition else {
                return Err(GraphqlError::new(
                    "The type definitions of the config must not contain operations.",
                ));
            };
            let kind = match &definition.kind {
                TypeSystemKind::Scalar => TypeKind::Scalar(Scalar::Any),
                TypeSystemKind::Object(_) => TypeKind::Object {
                    fields: Fields::new(),
                    block_slug: None,
                },
                TypeSystemKind::Union(_) => TypeKind::Union {
                    types: Vec::new(),
                    resolve_type: ResolveType::TypeName,
                },
                TypeSystemKind::Enum(values) => TypeKind::Enum(
                    values
                        .iter()
                        .map(|value| {
                            let name = value.name.value;
                            let definition = EnumValue {
                                description: value.description.clone(),
                                deprecation: deprecation(&value.directives),
                                ..EnumValue::new(name)
                            };
                            (name.into(), definition)
                        })
                        .collect(),
                ),
                TypeSystemKind::Input(_) => TypeKind::Input(Inputs::new()),
                TypeSystemKind::Schema | TypeSystemKind::Interface | TypeSystemKind::Directive => {
                    return Err(GraphqlError::new(
                        "The type definitions of the config can hold scalar, type, union, enum and input definitions.",
                    ));
                }
            };
            let name = definition.name.map_or("", |name| name.value);
            if definition.is_extension {
                return Err(GraphqlError::new(format!(
                    "The type definitions of the config must not extend \"{name}\"."
                )));
            }
            let id = self.add(name, kind);
            self.types[id.0]
                .description
                .clone_from(&definition.description);
            own.insert(name.into(), id);
            added.push((id, definition));
        }
        for (id, definition) in added {
            let kind = match &definition.kind {
                TypeSystemKind::Object(fields) => {
                    let mut evaluated = Fields::new();
                    for field in fields {
                        let name = field.name.value;
                        let type_ref = self.type_ref(&field.type_node, own)?;
                        let definition = FieldDef {
                            description: field.description.clone(),
                            deprecation: deprecation(&field.directives),
                            args: self.inputs(&field.arguments, own)?,
                            ..FieldDef::new(type_ref, Resolver::Property(name.into()))
                        };
                        evaluated.insert(name.into(), definition);
                    }
                    TypeKind::Object {
                        fields: evaluated,
                        block_slug: None,
                    }
                }
                TypeSystemKind::Union(members) => TypeKind::Union {
                    types: members
                        .iter()
                        .map(|member| self.find(member.value, own))
                        .collect::<Result<_>>()?,
                    resolve_type: ResolveType::TypeName,
                },
                TypeSystemKind::Input(fields) => TypeKind::Input(self.inputs(fields, own)?),
                _ => continue,
            };
            self.types[id.0].kind = kind;
        }
        Ok(())
    }

    fn inputs(
        &mut self,
        definitions: &[InputValueDefinition<'_>],
        own: &HashMap<String, TypeId>,
    ) -> Result<Inputs> {
        let mut inputs = Inputs::new();
        for definition in definitions {
            let type_ref = self.type_ref(&definition.type_node, own)?;
            let default_value = definition
                .default_value
                .as_ref()
                .map(|value| self.default_value(value, &type_ref));
            let input = InputValue {
                description: definition.description.clone(),
                default_value,
                deprecation: deprecation(&definition.directives),
                type_ref,
            };
            inputs.insert(definition.name.value.into(), input);
        }
        Ok(inputs)
    }

    fn default_value(&self, node: &ValueNode<'_>, type_ref: &TypeRef) -> Value {
        match (&node.kind, type_ref.nullable()) {
            (ValueKind::List(items), TypeRef::List(inner)) => items
                .iter()
                .map(|item| self.default_value(item, inner))
                .collect(),
            (ValueKind::Null, _) => Value::Null,
            (_, TypeRef::List(inner)) => vec![self.default_value(node, inner)].into(),
            (ValueKind::Enum(name), TypeRef::Named(id)) => match &self.types[id.0].kind {
                TypeKind::Enum(values) => values
                    .get(*name)
                    .map_or_else(|| (*name).into(), |value| value.value.clone()),
                _ => (*name).into(),
            },
            (ValueKind::Object(fields), TypeRef::Named(id)) => fields
                .iter()
                .map(|field| {
                    let value = match &self.types[id.0].kind {
                        TypeKind::Input(inputs) => inputs.get(field.name.value).map_or_else(
                            || plain_value(&field.value),
                            |input| self.default_value(&field.value, &input.type_ref),
                        ),
                        _ => plain_value(&field.value),
                    };
                    (field.name.value.to_string(), value)
                })
                .collect(),
            _ => plain_value(node),
        }
    }

    fn type_ref(&mut self, node: &TypeNode<'_>, own: &HashMap<String, TypeId>) -> Result<TypeRef> {
        Ok(match &node.kind {
            TypeNodeKind::Named(name) => named(self.find(name, own)?),
            TypeNodeKind::List(inner) => self.type_ref(inner, own)?.list(),
            TypeNodeKind::NonNull(inner) => self.type_ref(inner, own)?.non_null(),
        })
    }

    fn find(&mut self, name: &str, own: &HashMap<String, TypeId>) -> Result<TypeId> {
        if let Some(id) = own.get(name).copied().or_else(|| self.position(name)) {
            return Ok(id);
        }
        let mut pending: Vec<_> = self.pending.keys().copied().collect();
        pending.sort_by_key(|id| id.0);
        for id in pending {
            self.evaluate(id)?;
        }
        self.position(name)
            .ok_or_else(|| GraphqlError::new(format!("Unknown type \"{name}\".")))
    }

    fn position(&self, name: &str) -> Option<TypeId> {
        self.types
            .iter()
            .position(|kind| kind.name == name)
            .map(TypeId)
    }
}

fn deprecation(directives: &[Directive<'_>]) -> Option<String> {
    let directive = directives
        .iter()
        .find(|directive| directive.name.value == "deprecated")?;
    let reason = directive
        .arguments
        .iter()
        .find(|argument| argument.name.value == "reason")
        .and_then(|argument| match &argument.value.kind {
            ValueKind::String { value, .. } => Some(value.clone()),
            _ => None,
        });
    Some(reason.unwrap_or_else(|| "No longer supported".into()))
}

fn plain_value(node: &ValueNode<'_>) -> Value {
    match &node.kind {
        ValueKind::Variable(_) | ValueKind::Null => Value::Null,
        ValueKind::Int(text) | ValueKind::Float(text) => {
            cargohold_contracts::js_number(text.parse().unwrap_or(f64::NAN))
        }
        ValueKind::String { value, .. } => value.as_str().into(),
        ValueKind::Boolean(value) => (*value).into(),
        ValueKind::Enum(name) => (*name).into(),
        ValueKind::List(items) => items.iter().map(plain_value).collect(),
        ValueKind::Object(fields) => fields
            .iter()
            .map(|field| (field.name.value.to_string(), plain_value(&field.value)))
            .collect(),
    }
}
