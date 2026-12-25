mod introspect;
mod plan;
mod select;
mod step;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use cargohold_contracts::{Document as Values, Error, PathSegment, Req, Value};
use http::HeaderValue;

pub use plan::Group;
use plan::{Selection, collect};
use step::{
    Step::{self, Later, Now},
    gather,
};

use crate::{
    error::{GraphqlError, Result},
    language::ast::{Definition, Document, Fragment, Operation, OperationKind},
    resolve::Resolver,
    schema::{ResolveType, Schema, TypeId, TypeKind, TypeRef, serialize_enum},
    text::inspect,
    validate::fragments_of,
    values::variable_values,
};

const MAX_VARIABLE_ERRORS: usize = 50;

pub struct Execution<'d> {
    pub schema: &'d Schema,
    pub fragments: HashMap<&'d str, &'d Fragment<'d>>,
    pub variables: Values,
    pub cookie: Mutex<Option<HeaderValue>>,
    errors: Mutex<Vec<GraphqlError>>,
}

pub struct Outcome {
    pub data: Option<Value>,
    pub errors: Vec<GraphqlError>,
    pub cookie: Option<HeaderValue>,
}

pub struct Scope {
    pub req: Req,
    pub draft: bool,
    pub selects: bool,
}

#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub value: &'a Value,
    id: Option<&'a Value>,
}

#[derive(Clone)]
pub struct Path<'d> {
    parent: Option<Arc<Self>>,
    key: Key<'d>,
}

#[derive(Clone, Copy)]
enum Key<'d> {
    Field(&'d str),
    Item(usize),
}

impl<'d> Path<'d> {
    pub fn field(&self, key: &'d str) -> Self {
        Self {
            parent: Some(Arc::new(self.clone())),
            key: Key::Field(key),
        }
    }

    pub fn item(&self, index: usize) -> Self {
        Self {
            parent: Some(Arc::new(self.clone())),
            key: Key::Item(index),
        }
    }

    fn segments(&self) -> Vec<PathSegment> {
        let mut segments = Vec::new();
        let mut path = Some(self);
        while let Some(current) = path {
            segments.push(match current.key {
                Key::Field(name) => PathSegment::Key(name.into()),
                Key::Item(index) => PathSegment::Index(index),
            });
            path = current.parent.as_deref();
        }
        segments.reverse();
        segments
    }
}

impl<'a> Source<'a> {
    pub fn new(value: &'a Value) -> Self {
        Self { value, id: None }
    }

    pub fn get(self, name: &str) -> &'a Value {
        self.value.get(name).unwrap_or(&Value::Null)
    }

    pub fn id(self) -> Option<&'a Value> {
        let own = |name| self.value.get(name).filter(|id| !id.is_null());
        self.id.or_else(|| own("_id")).or_else(|| own("id"))
    }
}

pub fn find_operation<'d>(
    document: &'d Document<'d>,
    name: Option<&str>,
) -> Result<&'d Operation<'d>> {
    let mut operations = document
        .definitions
        .iter()
        .filter_map(|definition| match definition {
            Definition::Operation(operation) => Some(operation),
            _ => None,
        });
    if let Some(name) = name {
        return operations
            .rfind(|operation| operation.name.is_some_and(|own| own.value == name))
            .ok_or_else(|| GraphqlError::new(format!("Unknown operation named \"{name}\".")));
    }
    let operation = operations
        .next()
        .ok_or_else(|| GraphqlError::new("Must provide an operation."))?;
    if operations.next().is_some() {
        return Err(GraphqlError::new(
            "Must provide operation name if query contains multiple operations.",
        ));
    }
    Ok(operation)
}

pub async fn execute<'d>(
    schema: &'d Schema,
    document: &'d Document<'d>,
    operation: &'d Operation<'d>,
    variables: &Values,
    req: Req,
) -> Outcome {
    let failed = |errors| Outcome {
        data: None,
        errors,
        cookie: None,
    };
    let variables = variable_values(schema, &operation.variables, variables, MAX_VARIABLE_ERRORS);
    let variables = match variables {
        Ok(variables) => variables,
        Err(errors) => return failed(errors),
    };
    let execution = Execution {
        schema,
        fragments: fragments_of(document),
        variables,
        cookie: Mutex::default(),
        errors: Mutex::default(),
    };
    let result = execution.execute(operation, req).await;
    let data = result.unwrap_or_else(|error| {
        execution.report(error);
        Value::Null
    });
    Outcome {
        data: Some(data),
        errors: execution
            .errors
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
        cookie: execution
            .cookie
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
    }
}

impl<'d> Execution<'d> {
    async fn execute(&self, operation: &'d Operation<'d>, req: Req) -> Result<Value> {
        let Some(root) = self.schema.root(operation.kind) else {
            return Err(GraphqlError::new(format!(
                "Schema is not configured to execute {} operation.",
                operation.kind.as_str()
            ))
            .at([operation.position]));
        };
        let selection = collect(self, root, [&operation.selections])?;
        let scope = Scope {
            draft: false,
            selects: false,
            req,
        };
        let source = Source::new(&Value::Null);
        if operation.kind != OperationKind::Mutation {
            return self
                .execute_fields(&scope, &selection, source, None)
                .settle()
                .await;
        }
        let mut object = Values::with_capacity(selection.len());
        for group in &selection {
            let path = Path {
                parent: None,
                key: Key::Field(group.key),
            };
            let value = self
                .execute_field(&scope, group, source, path)
                .settle()
                .await?;
            object.insert(group.key.into(), value);
        }
        Ok(object.into())
    }

    fn report(&self, error: GraphqlError) {
        self.errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(error);
    }

    fn finish(
        &self,
        result: Result<Value>,
        type_ref: &TypeRef,
        group: &Group<'d>,
        path: &Path<'d>,
    ) -> Result<Value> {
        let result = match result {
            Ok(Value::Null) if type_ref.is_non_null() => {
                let message = format!(
                    "Cannot return null for non-nullable field {}.",
                    self.place(group)
                );
                Err(Error::internal(message).with_name("Error").into())
            }
            result => result,
        };
        result.or_else(|error| {
            let error = error.located(group.positions(), || path.segments());
            if type_ref.is_non_null() {
                return Err(error);
            }
            self.report(error);
            Ok(Value::Null)
        })
    }

    fn place(&self, group: &Group<'d>) -> String {
        format!("{}.{}", self.schema.get(group.parent).name, group.name())
    }

    fn guard<'a>(
        &'a self,
        step: Step<'a>,
        type_ref: &'a TypeRef,
        group: &'a Group<'d>,
        path: Path<'d>,
    ) -> Step<'a> {
        match step {
            Now(result) => Now(self.finish(result, type_ref, group, &path)),
            Later(future) => Later(Box::pin(async move {
                self.finish(future.await, type_ref, group, &path)
            })),
        }
    }

    fn execute_fields<'a>(
        &'a self,
        scope: &'a Scope,
        selection: &'a Selection<'d>,
        source: Source<'a>,
        path: Option<&Path<'d>>,
    ) -> Step<'a> {
        let parent = path.map(|path| Arc::new(path.clone()));
        let steps = selection.iter().map(|group| {
            let path = Path {
                parent: parent.clone(),
                key: Key::Field(group.key),
            };
            self.execute_field(scope, group, source, path)
        });
        gather(steps, |values| {
            selection
                .iter()
                .zip(values)
                .map(|(group, value)| (group.key.to_owned(), value))
                .collect::<Values>()
                .into()
        })
    }

    fn execute_field<'a>(
        &'a self,
        scope: &'a Scope,
        group: &'a Group<'d>,
        source: Source<'a>,
        path: Path<'d>,
    ) -> Step<'a> {
        let type_ref = &group.field.type_ref;
        let step = match group.args(self) {
            Err(error) => Now(Err(error.clone())),
            Ok(args) => match &group.field.resolver {
                Resolver::Introspection => Now(self.introspect(group, &path)),
                Resolver::Property(name) => {
                    let source = Source::new(source.get(name));
                    self.complete(scope, group, type_ref, source, &path)
                }
                Resolver::Permission(name) => {
                    let is_granted = source.value == &Value::Bool(true) && name != "where";
                    let value = if is_granted {
                        source.value
                    } else {
                        source.get(name)
                    };
                    self.complete(scope, group, type_ref, Source::new(value), &path)
                }
                Resolver::Group(name) => {
                    let source = Source {
                        value: source.get(name),
                        id: source.id(),
                    };
                    self.complete_object(scope, group, type_ref.named(), source, &path)
                }
                _ => {
                    let path = path.clone();
                    Later(Box::pin(async move {
                        let (own_scope, value) = self.resolve(scope, group, args, source).await?;
                        let scope = own_scope.as_ref().unwrap_or(scope);
                        self.complete(scope, group, type_ref, Source::new(&value), &path)
                            .settle()
                            .await
                    }))
                }
            },
        };
        self.guard(step, type_ref, group, path)
    }

    fn complete<'a>(
        &'a self,
        scope: &'a Scope,
        group: &'a Group<'d>,
        type_ref: &'a TypeRef,
        source: Source<'a>,
        path: &Path<'d>,
    ) -> Step<'a> {
        if source.value.is_null() {
            return Now(Ok(Value::Null));
        }
        let id = match type_ref.nullable() {
            TypeRef::Named(id) => *id,
            TypeRef::NonNull(inner) => inner.named(),
            TypeRef::List(inner) => {
                let Value::Array(items) = source.value else {
                    return Now(Err(GraphqlError::new(format!(
                        "Expected Iterable, but did not find one for field \"{}\".",
                        self.place(group)
                    ))));
                };
                let parent = Arc::new(path.clone());
                let steps = items.iter().enumerate().map(|(index, item)| {
                    let path = Path {
                        parent: Some(parent.clone()),
                        key: Key::Item(index),
                    };
                    let step = self.complete(scope, group, inner, Source::new(item), &path);
                    self.guard(step, inner, group, path)
                });
                return gather(steps, Value::from);
            }
        };
        let definition = self.schema.get(id);
        match &definition.kind {
            TypeKind::Scalar(scalar) => Now(scalar.serialize(source.value)),
            TypeKind::Enum(values) => Now(serialize_enum(&definition.name, values, source.value)),
            TypeKind::Object { .. } => self.complete_object(scope, group, id, source, path),
            TypeKind::Union {
                types,
                resolve_type,
            } => match self.runtime_type(group, &definition.name, types, resolve_type, source) {
                Ok(id) => self.complete_object(scope, group, id, source, path),
                Err(error) => Now(Err(error)),
            },
            TypeKind::Input(_) => Now(Err(GraphqlError::new(format!(
                "Cannot complete value of unexpected output type: {}",
                definition.name
            )))),
        }
    }

    fn runtime_type(
        &self,
        group: &Group<'d>,
        name: &str,
        types: &[TypeId],
        resolve_type: &ResolveType,
        source: Source<'_>,
    ) -> Result<TypeId> {
        let id = match resolve_type {
            ResolveType::TypeName => {
                let runtime = source.get("__typename").as_str().ok_or_else(|| {
                    GraphqlError::new(format!(
                        "Abstract type \"{name}\" must resolve to an Object type at runtime for field \"{}\". Either the \"{name}\" type should provide a \"resolveType\" function or each possible type should provide an \"isTypeOf\" function.",
                        self.place(group)
                    ))
                })?;
                let id = self.schema.find(runtime).ok_or_else(|| {
                    GraphqlError::new(format!(
                        "Abstract type \"{name}\" was resolved to a type \"{runtime}\" that does not exist inside the schema."
                    ))
                })?;
                if !matches!(self.schema.get(id).kind, TypeKind::Object { .. }) {
                    return Err(GraphqlError::new(format!(
                        "Abstract type \"{name}\" was resolved to a non-object type \"{runtime}\"."
                    )));
                }
                id
            }
            ResolveType::Key { key, types } => {
                let value = source.get(key);
                *value
                    .as_str()
                    .and_then(|value| types.get(value))
                    .ok_or_else(|| {
                        GraphqlError::new(format!(
                            "\"{name}\" has no type for the {key} {}.",
                            inspect(value)
                        ))
                    })?
            }
        };
        if types.contains(&id) {
            return Ok(id);
        }
        Err(GraphqlError::new(format!(
            "Runtime Object type \"{}\" is not a possible type for \"{name}\".",
            self.schema.get(id).name
        )))
    }

    fn complete_object<'a>(
        &'a self,
        scope: &'a Scope,
        group: &'a Group<'d>,
        id: TypeId,
        source: Source<'a>,
        path: &Path<'d>,
    ) -> Step<'a> {
        match group.selection(self, id) {
            Ok(selection) => self.execute_fields(scope, selection, source, Some(path)),
            Err(error) => Now(Err(error)),
        }
    }
}
