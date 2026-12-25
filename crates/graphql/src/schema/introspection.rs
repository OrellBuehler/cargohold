use indexmap::IndexMap;

use super::{EnumValue, FieldDef, InputValue, Scalar, Type, TypeId, TypeKind, TypeRef};
use crate::resolve::Resolver;

const SCALARS: [Scalar; 9] = [
    Scalar::String,
    Scalar::Int,
    Scalar::Float,
    Scalar::Boolean,
    Scalar::Id,
    Scalar::DateTime,
    Scalar::EmailAddress,
    Scalar::Json,
    Scalar::JsonObject,
];

const SCHEMA: TypeId = TypeId(9);
const TYPE: TypeId = TypeId(10);
const TYPE_KIND: TypeId = TypeId(11);
const FIELD: TypeId = TypeId(12);
const INPUT_VALUE: TypeId = TypeId(13);
const ENUM_VALUE: TypeId = TypeId(14);
const DIRECTIVE: TypeId = TypeId(15);
const DIRECTIVE_LOCATION: TypeId = TypeId(16);

const LOCATIONS: [(&str, &str); 19] = [
    ("QUERY", "Location adjacent to a query operation."),
    ("MUTATION", "Location adjacent to a mutation operation."),
    (
        "SUBSCRIPTION",
        "Location adjacent to a subscription operation.",
    ),
    ("FIELD", "Location adjacent to a field."),
    (
        "FRAGMENT_DEFINITION",
        "Location adjacent to a fragment definition.",
    ),
    ("FRAGMENT_SPREAD", "Location adjacent to a fragment spread."),
    (
        "INLINE_FRAGMENT",
        "Location adjacent to an inline fragment.",
    ),
    (
        "VARIABLE_DEFINITION",
        "Location adjacent to a variable definition.",
    ),
    ("SCHEMA", "Location adjacent to a schema definition."),
    ("SCALAR", "Location adjacent to a scalar definition."),
    ("OBJECT", "Location adjacent to an object type definition."),
    (
        "FIELD_DEFINITION",
        "Location adjacent to a field definition.",
    ),
    (
        "ARGUMENT_DEFINITION",
        "Location adjacent to an argument definition.",
    ),
    ("INTERFACE", "Location adjacent to an interface definition."),
    ("UNION", "Location adjacent to a union definition."),
    ("ENUM", "Location adjacent to an enum definition."),
    (
        "ENUM_VALUE",
        "Location adjacent to an enum value definition.",
    ),
    (
        "INPUT_OBJECT",
        "Location adjacent to an input object type definition.",
    ),
    (
        "INPUT_FIELD_DEFINITION",
        "Location adjacent to an input object field definition.",
    ),
];

const KINDS: [(&str, &str); 8] = [
    ("SCALAR", "Indicates this type is a scalar."),
    (
        "OBJECT",
        "Indicates this type is an object. `fields` and `interfaces` are valid fields.",
    ),
    (
        "INTERFACE",
        "Indicates this type is an interface. `fields`, `interfaces`, and `possibleTypes` are valid fields.",
    ),
    (
        "UNION",
        "Indicates this type is a union. `possibleTypes` is a valid field.",
    ),
    (
        "ENUM",
        "Indicates this type is an enum. `enumValues` is a valid field.",
    ),
    (
        "INPUT_OBJECT",
        "Indicates this type is an input object. `inputFields` is a valid field.",
    ),
    (
        "LIST",
        "Indicates this type is a list. `ofType` is a valid field.",
    ),
    (
        "NON_NULL",
        "Indicates this type is a non-null. `ofType` is a valid field.",
    ),
];

impl Scalar {
    pub fn id(self) -> TypeId {
        TypeId(
            SCALARS
                .iter()
                .position(|scalar| *scalar == self)
                .unwrap_or_default(),
        )
    }
}

impl From<Scalar> for TypeRef {
    fn from(scalar: Scalar) -> Self {
        scalar.id().into()
    }
}

#[derive(Debug)]
pub struct Meta {
    pub schema: FieldDef,
    pub type_field: FieldDef,
    pub type_name: FieldDef,
}

impl Meta {
    pub const SCHEMA: TypeId = SCHEMA;
}

#[derive(Clone, Debug)]
pub struct DirectiveDef {
    pub description: &'static str,
    pub locations: Vec<&'static str>,
    pub args: IndexMap<String, InputValue>,
}

fn described(type_ref: impl Into<TypeRef>, description: &str) -> InputValue {
    InputValue {
        description: Some(description.into()),
        ..InputValue::new(type_ref)
    }
}

pub fn specified_directives() -> IndexMap<&'static str, DirectiveDef> {
    let conditional = |description, condition| DirectiveDef {
        description,
        locations: vec!["FIELD", "FRAGMENT_SPREAD", "INLINE_FRAGMENT"],
        args: IndexMap::from([(
            "if".into(),
            described(TypeRef::from(Scalar::Boolean).non_null(), condition),
        )]),
    };
    let mut reason = described(
        Scalar::String,
        "Explains why this element was deprecated, usually also including a suggestion for how to access supported similar data. Formatted using the Markdown syntax, as specified by [CommonMark](https://commonmark.org/).",
    );
    reason.default_value = Some("No longer supported".into());
    IndexMap::from([
        (
            "include",
            conditional(
                "Directs the executor to include this field or fragment only when the `if` argument is true.",
                "Included when true.",
            ),
        ),
        (
            "skip",
            conditional(
                "Directs the executor to skip this field or fragment when the `if` argument is true.",
                "Skipped when true.",
            ),
        ),
        (
            "deprecated",
            DirectiveDef {
                description: "Marks an element of a GraphQL schema as no longer supported.",
                locations: vec![
                    "FIELD_DEFINITION",
                    "ARGUMENT_DEFINITION",
                    "INPUT_FIELD_DEFINITION",
                    "ENUM_VALUE",
                ],
                args: IndexMap::from([("reason".into(), reason)]),
            },
        ),
        (
            "specifiedBy",
            DirectiveDef {
                description: "Exposes a URL that specifies the behavior of this scalar.",
                locations: vec!["SCALAR"],
                args: IndexMap::from([(
                    "url".into(),
                    described(
                        TypeRef::from(Scalar::String).non_null(),
                        "The URL that specifies the behavior of this scalar.",
                    ),
                )]),
            },
        ),
    ])
}

fn enum_type(name: &str, description: &str, values: &[(&str, &str)]) -> Type {
    Type {
        name: name.into(),
        description: Some(description.into()),
        kind: TypeKind::Enum(
            values
                .iter()
                .map(|(name, description)| {
                    let value = EnumValue {
                        description: Some((*description).into()),
                        ..EnumValue::new(*name)
                    };
                    ((*name).into(), value)
                })
                .collect(),
        ),
    }
}

fn object_type<const N: usize>(
    name: &str,
    description: &str,
    fields: [(&str, FieldDef); N],
) -> Type {
    Type {
        name: name.into(),
        description: Some(description.into()),
        kind: TypeKind::Object {
            fields: fields
                .into_iter()
                .map(|(name, field)| (name.into(), field))
                .collect(),
            block_slug: None,
        },
    }
}

fn field(type_ref: impl Into<TypeRef>) -> FieldDef {
    FieldDef::new(type_ref, Resolver::Introspection)
}

fn described_field(type_ref: impl Into<TypeRef>, description: &str) -> FieldDef {
    FieldDef {
        description: Some(description.into()),
        ..field(type_ref)
    }
}

fn filtered(type_ref: impl Into<TypeRef>) -> FieldDef {
    let mut field = field(type_ref);
    let mut arg = InputValue::new(Scalar::Boolean);
    arg.default_value = Some(false.into());
    field.args.insert("includeDeprecated".into(), arg);
    field
}

fn required(type_ref: impl Into<TypeRef>) -> TypeRef {
    type_ref.into().non_null()
}

fn many(id: TypeId) -> TypeRef {
    required(id).list()
}

pub fn base_types() -> Vec<Type> {
    let mut types: Vec<Type> = SCALARS
        .iter()
        .map(|scalar| Type {
            name: scalar.name().into(),
            description: scalar.description().map(Into::into),
            kind: TypeKind::Scalar(*scalar),
        })
        .collect();
    types.extend([
        object_type(
            "__Schema",
            "A GraphQL Schema defines the capabilities of a GraphQL server. It exposes all available types and directives on the server, as well as the entry points for query, mutation, and subscription operations.",
            [
                ("description", field(Scalar::String)),
                (
                    "types",
                    described_field(
                        many(TYPE).non_null(),
                        "A list of all types supported by this server.",
                    ),
                ),
                (
                    "queryType",
                    described_field(
                        required(TYPE),
                        "The type that query operations will be rooted at.",
                    ),
                ),
                (
                    "mutationType",
                    described_field(
                        TYPE,
                        "If this server supports mutation, the type that mutation operations will be rooted at.",
                    ),
                ),
                (
                    "subscriptionType",
                    described_field(
                        TYPE,
                        "If this server support subscription, the type that subscription operations will be rooted at.",
                    ),
                ),
                (
                    "directives",
                    described_field(
                        many(DIRECTIVE).non_null(),
                        "A list of all directives supported by this server.",
                    ),
                ),
            ],
        ),
        object_type(
            "__Type",
            "The fundamental unit of any GraphQL Schema is the type. There are many kinds of types in GraphQL as represented by the `__TypeKind` enum.\n\nDepending on the kind of a type, certain fields describe information about that type. Scalar types provide no information beyond a name, description and optional `specifiedByURL`, while Enum types provide their values. Object and Interface types provide the fields they describe. Abstract types, Union and Interface, provide the Object types possible at runtime. List and NonNull types compose other types.",
            [
                ("kind", field(required(TYPE_KIND))),
                ("name", field(Scalar::String)),
                ("description", field(Scalar::String)),
                ("specifiedByURL", field(Scalar::String)),
                ("fields", filtered(many(FIELD))),
                ("interfaces", field(many(TYPE))),
                ("possibleTypes", field(many(TYPE))),
                ("enumValues", filtered(many(ENUM_VALUE))),
                ("inputFields", filtered(many(INPUT_VALUE))),
                ("ofType", field(TYPE)),
            ],
        ),
        enum_type(
            "__TypeKind",
            "An enum describing what kind of type a given `__Type` is.",
            &KINDS,
        ),
        object_type(
            "__Field",
            "Object and Interface types are described by a list of Fields, each of which has a name, potentially a list of arguments, and a return type.",
            [
                ("name", field(required(Scalar::String))),
                ("description", field(Scalar::String)),
                ("args", filtered(many(INPUT_VALUE).non_null())),
                ("type", field(required(TYPE))),
                ("isDeprecated", field(required(Scalar::Boolean))),
                ("deprecationReason", field(Scalar::String)),
            ],
        ),
        object_type(
            "__InputValue",
            "Arguments provided to Fields or Directives and the input fields of an InputObject are represented as Input Values which describe their type and optionally a default value.",
            [
                ("name", field(required(Scalar::String))),
                ("description", field(Scalar::String)),
                ("type", field(required(TYPE))),
                (
                    "defaultValue",
                    described_field(
                        Scalar::String,
                        "A GraphQL-formatted string representing the default value for this input value.",
                    ),
                ),
                ("isDeprecated", field(required(Scalar::Boolean))),
                ("deprecationReason", field(Scalar::String)),
            ],
        ),
        object_type(
            "__EnumValue",
            "One possible value for a given Enum. Enum values are unique values, not a placeholder for a string or numeric value. However an Enum value is returned in a JSON response as a string.",
            [
                ("name", field(required(Scalar::String))),
                ("description", field(Scalar::String)),
                ("isDeprecated", field(required(Scalar::Boolean))),
                ("deprecationReason", field(Scalar::String)),
            ],
        ),
        object_type(
            "__Directive",
            "A Directive provides a way to describe alternate runtime execution and type validation behavior in a GraphQL document.\n\nIn some cases, you need to provide options to alter GraphQL's execution behavior in ways field arguments will not suffice, such as conditionally including or skipping a field. Directives provide this by describing additional information to the executor.",
            [
                ("name", field(required(Scalar::String))),
                ("description", field(Scalar::String)),
                ("isRepeatable", field(required(Scalar::Boolean))),
                (
                    "locations",
                    field(many(DIRECTIVE_LOCATION).non_null()),
                ),
                ("args", filtered(many(INPUT_VALUE).non_null())),
            ],
        ),
        enum_type(
            "__DirectiveLocation",
            "A Directive can be adjacent to many parts of the GraphQL language, a __DirectiveLocation describes one such possible adjacencies.",
            &LOCATIONS,
        ),
    ]);
    types
}

pub fn meta() -> Meta {
    Meta {
        schema: described_field(
            required(SCHEMA),
            "Access the current type schema of this server.",
        ),
        type_field: described_field(TYPE, "Request the type information of a single type.")
            .args([("name", required(Scalar::String))]),
        type_name: described_field(
            required(Scalar::String),
            "The name of the current Object type at runtime.",
        ),
    }
}
