mod build;
mod introspection;
mod print;
mod scalar;

pub use build::format_name;
use cargohold_contracts::Value;
use indexmap::IndexMap;

pub use introspection::{DirectiveDef, Meta, specified_directives};
pub(crate) use introspection::{base_types, meta};
pub use scalar::{LiteralError, Scalar, parse_enum_literal, parse_enum_value, serialize_enum};

use crate::{language::ast::OperationKind, resolve::Resolver};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TypeId(pub usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeRef {
    Named(TypeId),
    List(Box<TypeRef>),
    NonNull(Box<TypeRef>),
}

impl From<TypeId> for TypeRef {
    fn from(id: TypeId) -> Self {
        Self::Named(id)
    }
}

impl TypeRef {
    pub fn list(self) -> Self {
        Self::List(Box::new(self))
    }

    pub fn non_null(self) -> Self {
        Self::NonNull(Box::new(self))
    }

    pub fn is_non_null(&self) -> bool {
        matches!(self, Self::NonNull(_))
    }

    pub fn named(&self) -> TypeId {
        match self {
            Self::Named(id) => *id,
            Self::List(inner) | Self::NonNull(inner) => inner.named(),
        }
    }

    pub fn nullable(&self) -> &Self {
        match self {
            Self::NonNull(inner) => inner,
            other => other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Type {
    pub name: String,
    pub description: Option<String>,
    pub kind: TypeKind,
}

#[derive(Clone, Debug)]
pub enum TypeKind {
    Scalar(Scalar),
    Enum(IndexMap<String, EnumValue>),
    Object {
        fields: IndexMap<String, FieldDef>,
        block_slug: Option<String>,
    },
    Union {
        types: Vec<TypeId>,
        resolve_type: ResolveType,
    },
    Input(IndexMap<String, InputValue>),
}

#[derive(Clone, Debug)]
pub enum ResolveType {
    TypeName,
    Key {
        key: &'static str,
        types: IndexMap<String, TypeId>,
    },
}

#[derive(Clone, Debug)]
pub struct EnumValue {
    pub value: Value,
    pub description: Option<String>,
    pub deprecation: Option<String>,
}

impl EnumValue {
    pub fn new(value: impl Into<Value>) -> Self {
        Self {
            value: value.into(),
            description: None,
            deprecation: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InputValue {
    pub description: Option<String>,
    pub type_ref: TypeRef,
    pub default_value: Option<Value>,
    pub deprecation: Option<String>,
}

impl InputValue {
    pub fn new(type_ref: impl Into<TypeRef>) -> Self {
        Self {
            description: None,
            type_ref: type_ref.into(),
            default_value: None,
            deprecation: None,
        }
    }

    pub fn is_required(&self) -> bool {
        self.type_ref.is_non_null() && self.default_value.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub description: Option<String>,
    pub args: IndexMap<String, InputValue>,
    pub type_ref: TypeRef,
    pub deprecation: Option<String>,
    pub complexity: i64,
    pub resolver: Resolver,
}

impl FieldDef {
    pub fn new(type_ref: impl Into<TypeRef>, resolver: impl Into<Resolver>) -> Self {
        Self {
            description: None,
            args: IndexMap::new(),
            type_ref: type_ref.into(),
            deprecation: None,
            complexity: 1,
            resolver: resolver.into(),
        }
    }

    pub fn args<N: Into<String>, T: Into<TypeRef>>(
        mut self,
        args: impl IntoIterator<Item = (N, T)>,
    ) -> Self {
        for (name, type_ref) in args {
            self.args.insert(name.into(), InputValue::new(type_ref));
        }
        self
    }
}

#[derive(Debug)]
pub struct Schema {
    types: Vec<Type>,
    names: IndexMap<String, TypeId>,
    query: TypeId,
    mutation: TypeId,
    directives: IndexMap<&'static str, DirectiveDef>,
    meta: Meta,
}

impl Schema {
    pub(crate) fn new(
        types: Vec<Type>,
        names: IndexMap<String, TypeId>,
        query: TypeId,
        mutation: TypeId,
        meta: Meta,
    ) -> Self {
        Self {
            types,
            names,
            query,
            mutation,
            directives: specified_directives(),
            meta,
        }
    }

    pub fn get(&self, id: TypeId) -> &Type {
        &self.types[id.0]
    }

    pub fn find(&self, name: &str) -> Option<TypeId> {
        self.names.get(name).copied()
    }

    pub fn names(&self) -> &IndexMap<String, TypeId> {
        &self.names
    }

    pub fn directives(&self) -> &IndexMap<&'static str, DirectiveDef> {
        &self.directives
    }

    pub fn root(&self, kind: OperationKind) -> Option<TypeId> {
        match kind {
            OperationKind::Query => Some(self.query),
            OperationKind::Mutation => Some(self.mutation),
            OperationKind::Subscription => None,
        }
    }

    pub fn describe(&self, type_ref: &TypeRef) -> String {
        match type_ref {
            TypeRef::Named(id) => self.get(*id).name.clone(),
            TypeRef::List(inner) => format!("[{}]", self.describe(inner)),
            TypeRef::NonNull(inner) => format!("{}!", self.describe(inner)),
        }
    }

    pub fn fields(&self, id: TypeId) -> Option<&IndexMap<String, FieldDef>> {
        match &self.get(id).kind {
            TypeKind::Object { fields, .. } => Some(fields),
            _ => None,
        }
    }

    pub fn field(&self, parent: TypeId, name: &str) -> Option<&FieldDef> {
        match name {
            "__typename" if self.is_composite(parent) => Some(&self.meta.type_name),
            "__schema" if parent == self.query => Some(&self.meta.schema),
            "__type" if parent == self.query => Some(&self.meta.type_field),
            name => self.fields(parent)?.get(name),
        }
    }

    pub fn is_leaf(&self, id: TypeId) -> bool {
        matches!(self.get(id).kind, TypeKind::Scalar(_) | TypeKind::Enum(_))
    }

    pub fn is_input(&self, id: TypeId) -> bool {
        self.is_leaf(id) || matches!(self.get(id).kind, TypeKind::Input(_))
    }

    pub fn is_composite(&self, id: TypeId) -> bool {
        matches!(
            self.get(id).kind,
            TypeKind::Object { .. } | TypeKind::Union { .. }
        )
    }

    pub fn possible_types<'a>(&'a self, id: &'a TypeId) -> &'a [TypeId] {
        match &self.get(*id).kind {
            TypeKind::Object { .. } => std::slice::from_ref(id),
            TypeKind::Union { types, .. } => types,
            _ => &[],
        }
    }

    pub fn is_possible(&self, condition: TypeId, object: TypeId) -> bool {
        self.possible_types(&condition).contains(&object)
    }

    pub fn do_overlap(&self, one: TypeId, two: TypeId) -> bool {
        self.possible_types(&one)
            .iter()
            .any(|id| self.possible_types(&two).contains(id))
    }

    pub fn is_subtype(&self, sub: &TypeRef, sup: &TypeRef) -> bool {
        match (sub, sup) {
            (TypeRef::NonNull(sub), TypeRef::NonNull(sup)) => self.is_subtype(sub, sup),
            (_, TypeRef::NonNull(_)) => false,
            (TypeRef::NonNull(sub), sup) => self.is_subtype(sub, sup),
            (TypeRef::List(sub), TypeRef::List(sup)) => self.is_subtype(sub, sup),
            (TypeRef::Named(sub), TypeRef::Named(sup)) => {
                sub == sup
                    || (matches!(self.get(*sup).kind, TypeKind::Union { .. })
                        && self.is_possible(*sup, *sub))
            }
            _ => false,
        }
    }
}
