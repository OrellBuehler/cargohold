mod collections;
mod custom;
mod globals;
mod inputs;
mod names;
mod objects;
mod policies;
mod wheres;

pub use names::format_name;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use cargohold_contracts::{Field, IdType, SanitizedCollection, SanitizedConfig, Toggle};
use indexmap::IndexMap;

use super::{
    EnumValue, FieldDef, InputValue, ResolveType, Scalar, Schema, Type, TypeId, TypeKind, TypeRef,
    base_types, meta,
};
use crate::{
    error::{GraphqlError, Result},
    resolve::Resolver,
};

type Fields = IndexMap<String, FieldDef>;
type Inputs = IndexMap<String, InputValue>;

struct Builder<'a> {
    config: &'a SanitizedConfig,
    id_type: IdType,
    allow_id_on_create: bool,
    types: Vec<Type>,
    pending: HashMap<TypeId, Object>,
    collections: HashMap<String, CollectionTypes>,
    arrays: HashMap<String, TypeId>,
    blocks: HashMap<String, TypeId>,
    groups: HashMap<String, TypeId>,
    where_enums: HashMap<String, TypeId>,
    geo_json: Option<TypeId>,
    locale: Option<TypeId>,
    fallback_locale: Option<TypeId>,
    validation_result: TypeId,
    query: Fields,
    mutation: Fields,
    first_error: Option<GraphqlError>,
}

#[derive(Clone, Copy)]
struct CollectionTypes {
    object: TypeId,
    where_input: TypeId,
}

#[derive(Default)]
struct Object {
    fields: Vec<Field>,
    base: Fields,
    collection: Option<String>,
    force_nullable: bool,
    parent_is_localized: bool,
    parent_name: String,
}

impl Schema {
    pub fn from_config(
        config: &SanitizedConfig,
        id_type: IdType,
        allow_id_on_create: bool,
    ) -> Result<Self> {
        let mut builder = Builder::new(config, id_type, allow_id_on_create);
        builder.collections()?;
        builder.globals()?;
        builder.access();
        builder.custom()?;
        builder.finish()
    }
}

fn named(id: TypeId) -> TypeRef {
    id.into()
}

fn scalar(scalar: Scalar) -> TypeRef {
    scalar.into()
}

fn required(type_ref: impl Into<TypeRef>) -> TypeRef {
    type_ref.into().non_null()
}

fn many(type_ref: impl Into<TypeRef>) -> TypeRef {
    type_ref.into().non_null().list()
}

fn plain<const N: usize>(fields: [(&str, TypeRef); N]) -> Fields {
    fields
        .into_iter()
        .map(|(name, type_ref)| {
            (
                name.into(),
                FieldDef::new(type_ref, Resolver::Property(name.into())),
            )
        })
        .collect()
}

fn id_scalar(id_type: IdType) -> Scalar {
    match id_type {
        IdType::Number => Scalar::Int,
        IdType::Text => Scalar::String,
    }
}

fn is_required(field: &Field, parent_is_localized: bool) -> bool {
    field.required
        && (!field.localized || parent_is_localized)
        && field.admin.condition.is_none()
        && field.access.read.is_none()
}

fn with_nullable(
    type_ref: impl Into<TypeRef>,
    field: &Field,
    force_nullable: bool,
    parent_is_localized: bool,
) -> TypeRef {
    let type_ref = type_ref.into();
    let is_timestamp = matches!(field.name(), Some("createdAt" | "updatedAt"));
    if !force_nullable
        && is_required(field, parent_is_localized)
        && !is_timestamp
        && !is_virtual(field)
    {
        type_ref.non_null()
    } else {
        type_ref
    }
}

fn is_virtual(field: &Field) -> bool {
    match &field.virtual_field {
        Some(cargohold_contracts::Virtual::Unstored(is_virtual)) => *is_virtual,
        Some(cargohold_contracts::Virtual::Path(path)) => !path.is_empty(),
        None => false,
    }
}

fn top_level_id(fields: &[Field]) -> Option<&Field> {
    use cargohold_contracts::FieldKind;
    fields.iter().find_map(|field| match &field.kind {
        FieldKind::Row(_) | FieldKind::Collapsible(_) => top_level_id(field.fields()),
        FieldKind::Group(_) | FieldKind::Tab(_) if field.name().is_none() => {
            top_level_id(field.fields())
        }
        FieldKind::Tabs(kind) => top_level_id(&kind.tabs),
        _ => (field.affects_data() && field.name() == Some("id")).then_some(field),
    })
}

impl<'a> Builder<'a> {
    fn new(config: &'a SanitizedConfig, id_type: IdType, allow_id_on_create: bool) -> Self {
        let mut builder = Self {
            config,
            id_type,
            allow_id_on_create,
            types: base_types(),
            pending: HashMap::new(),
            collections: HashMap::new(),
            arrays: HashMap::new(),
            blocks: HashMap::new(),
            groups: HashMap::new(),
            where_enums: HashMap::new(),
            geo_json: None,
            locale: None,
            fallback_locale: None,
            validation_result: TypeId(0),
            query: Fields::new(),
            mutation: Fields::new(),
            first_error: None,
        };
        let error = builder.object(
            "PayloadValidationFieldError",
            plain([
                ("locale", scalar(Scalar::String)),
                ("message", required(Scalar::String)),
                ("path", required(Scalar::String)),
            ]),
        );
        builder.validation_result = builder.object(
            "PayloadValidationResult",
            plain([
                ("errors", many(error).non_null()),
                ("valid", required(Scalar::Boolean)),
            ]),
        );
        if let Some(localization) = &config.localization {
            let codes = || {
                localization
                    .locales
                    .iter()
                    .map(|locale| locale.code.as_str())
            };
            builder.locale = Some(builder.enumeration("LocaleInputType", codes()));
            builder.fallback_locale =
                Some(builder.enumeration("FallbackLocaleInputType", codes().chain(["none"])));
        }
        builder
    }

    fn add(&mut self, name: impl Into<String>, kind: TypeKind) -> TypeId {
        let name = name.into();
        if self.first_error.is_none() {
            self.first_error = check_name(&name).err();
        }
        self.types.push(Type {
            name,
            description: None,
            kind,
        });
        TypeId(self.types.len() - 1)
    }

    fn object(&mut self, name: impl Into<String>, fields: Fields) -> TypeId {
        self.add(
            name,
            TypeKind::Object {
                fields,
                block_slug: None,
            },
        )
    }

    fn lazy_object(&mut self, name: impl Into<String>, object: Object) -> TypeId {
        let id = self.object(name, Fields::new());
        self.pending.insert(id, object);
        id
    }

    fn input(&mut self, name: impl Into<String>, fields: Inputs) -> TypeId {
        self.add(name, TypeKind::Input(fields))
    }

    fn enumeration<'v>(
        &mut self,
        name: impl Into<String>,
        values: impl IntoIterator<Item = &'v str>,
    ) -> TypeId {
        let values = values
            .into_iter()
            .map(|value| (names::format_name(value), EnumValue::new(value)))
            .collect();
        self.add(name, TypeKind::Enum(values))
    }

    fn paginated_list(&mut self, name: impl Into<String>, object: TypeId) -> TypeId {
        self.object(
            name,
            plain([
                ("docs", many(object).non_null()),
                ("hasNextPage", required(Scalar::Boolean)),
                ("hasPrevPage", required(Scalar::Boolean)),
                ("limit", required(Scalar::Int)),
                ("nextPage", scalar(Scalar::Int)),
                ("offset", scalar(Scalar::Int)),
                ("page", required(Scalar::Int)),
                ("pagingCounter", required(Scalar::Int)),
                ("prevPage", scalar(Scalar::Int)),
                ("totalDocs", required(Scalar::Int)),
                ("totalPages", required(Scalar::Int)),
            ]),
        )
    }

    fn collection_types(&self, slug: &str) -> Result<CollectionTypes> {
        self.collections.get(slug).copied().ok_or_else(|| {
            GraphqlError::new(format!(
                "A field points to the collection \"{slug}\", which is not part of the GraphQL schema."
            ))
        })
    }

    fn collection_id(&self, collection: &SanitizedCollection) -> Scalar {
        use cargohold_contracts::FieldKind;
        match top_level_id(&collection.fields).map(|field| &field.kind) {
            Some(FieldKind::Number(_)) => Scalar::Int,
            Some(_) => Scalar::String,
            None => id_scalar(self.id_type),
        }
    }

    fn locale_args(&self) -> Vec<(&'static str, TypeRef)> {
        let fallback = self.fallback_locale.map(|id| ("fallbackLocale", named(id)));
        fallback.into_iter().chain(self.locale_arg()).collect()
    }

    fn locale_arg(&self) -> Option<(&'static str, TypeRef)> {
        self.locale.map(|id| ("locale", named(id)))
    }

    fn evaluate(&mut self, id: TypeId) -> Result<()> {
        let Some(object) = self.pending.remove(&id) else {
            return Ok(());
        };
        let evaluated = self.object_fields(object)?;
        if let TypeKind::Object { fields, .. } = &mut self.types[id.0].kind {
            *fields = evaluated;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Schema> {
        let query = std::mem::take(&mut self.query);
        let query = self.object("Query", query);
        let mutation = std::mem::take(&mut self.mutation);
        let mutation = self.object("Mutation", mutation);
        let mut stack = vec![
            super::Meta::SCHEMA,
            Scalar::String.id(),
            Scalar::Boolean.id(),
            mutation,
            query,
        ];
        let mut seen = HashSet::new();
        let mut order = Vec::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            self.evaluate(id)?;
            if let Some(error) = self.first_error {
                return Err(error);
            }
            order.push(id);
            let start = stack.len();
            match &self.types[id.0].kind {
                TypeKind::Object { fields, .. } => {
                    for field in fields.values() {
                        stack.push(field.type_ref.named());
                        stack.extend(field.args.values().map(|arg| arg.type_ref.named()));
                    }
                }
                TypeKind::Input(fields) => {
                    stack.extend(fields.values().map(|field| field.type_ref.named()));
                }
                TypeKind::Union { types, .. } => stack.extend(types),
                TypeKind::Scalar(_) | TypeKind::Enum(_) => {}
            }
            stack[start..].reverse();
        }
        let mut names = IndexMap::with_capacity(order.len());
        for id in order {
            let kind = &self.types[id.0];
            validate(kind)?;
            if names.insert(kind.name.clone(), id).is_some() {
                return Err(GraphqlError::new(format!(
                    "Schema must contain uniquely named types but contains multiple types named \"{}\".",
                    kind.name
                )));
            }
        }
        Ok(Schema::new(self.types, names, query, mutation, meta()))
    }
}

fn validate(kind: &Type) -> Result<()> {
    let name = &kind.name;
    let (is_empty, message) = match &kind.kind {
        TypeKind::Scalar(_) => (false, String::new()),
        TypeKind::Object { fields, .. } => {
            for (field, definition) in fields {
                check_name(field)?;
                definition.args.keys().try_for_each(|arg| check_name(arg))?;
            }
            (
                fields.is_empty(),
                format!("Type {name} must define one or more fields."),
            )
        }
        TypeKind::Input(fields) => {
            fields.keys().try_for_each(|field| check_name(field))?;
            (
                fields.is_empty(),
                format!("Input Object type {name} must define one or more fields."),
            )
        }
        TypeKind::Enum(values) => {
            for value in values.keys() {
                if matches!(value.as_str(), "true" | "false" | "null") {
                    return Err(GraphqlError::new(format!(
                        "Enum values cannot be named: {value}"
                    )));
                }
                check_name(value)?;
            }
            (
                values.is_empty(),
                format!("Enum type {name} must define one or more values."),
            )
        }
        TypeKind::Union { types, .. } => (
            types.is_empty(),
            format!("Union type {name} must define one or more member types."),
        ),
    };
    if is_empty {
        return Err(GraphqlError::new(message));
    }
    Ok(())
}

fn check_name(name: &str) -> Result<()> {
    let is_part = |character: char| character == '_' || character.is_ascii_alphanumeric();
    let message = match name.chars().next() {
        None => "Expected name to be a non-empty string.".into(),
        Some(_) if !name.chars().all(is_part) => {
            format!("Names must only contain [_a-zA-Z0-9] but \"{name}\" does not.")
        }
        Some(first) if first.is_ascii_digit() => {
            format!("Names must start with [_a-zA-Z] but \"{name}\" does not.")
        }
        Some(_) => return Ok(()),
    };
    Err(GraphqlError::new(message))
}
