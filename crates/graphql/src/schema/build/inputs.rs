use super::{names::*, *};
use cargohold_contracts::{FieldKind, Relation};

#[derive(Clone, Copy)]
struct Place<'p> {
    force_nullable: bool,
    parent_is_localized: bool,
    parent_name: &'p str,
}

impl Builder<'_> {
    pub fn mutation_input(
        &mut self,
        name: &str,
        fields: &[Field],
        force_nullable: bool,
        parent_is_localized: bool,
    ) -> Option<TypeId> {
        let mut inputs = Inputs::new();
        let place = Place {
            force_nullable,
            parent_is_localized,
            parent_name: name,
        };
        self.add_inputs(&mut inputs, fields, place);
        (!inputs.is_empty())
            .then(|| self.input(format!("mutation{}Input", format_name(name)), inputs))
    }

    fn add_inputs(&mut self, into: &mut Inputs, fields: &[Field], place: Place<'_>) {
        for field in fields {
            if !field.hidden {
                self.add_input(into, field, place);
            }
        }
    }

    fn add_input(&mut self, into: &mut Inputs, field: &Field, place: Place<'_>) {
        let name = field.name().unwrap_or_default();
        let nullable = |type_ref: TypeRef| {
            with_nullable(
                type_ref,
                field,
                place.force_nullable,
                place.parent_is_localized,
            )
        };
        let list_if = |has_many: bool, type_ref: TypeRef| {
            if has_many { type_ref.list() } else { type_ref }
        };
        let type_ref = match &field.kind {
            FieldKind::Ui(_) | FieldKind::Join(_) => return,
            FieldKind::Row(_) | FieldKind::Collapsible(_) => {
                return self.add_inputs(into, field.fields(), place);
            }
            FieldKind::Group(_) | FieldKind::Tab(_) if field.name().is_none() => {
                return self.add_inputs(into, field.fields(), place);
            }
            FieldKind::Tabs(kind) => {
                for tab in &kind.tabs {
                    self.add_input(into, tab, place);
                }
                return;
            }
            FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_) => {
                let input = self.mutation_input(
                    &combine(place.parent_name, &joined_words(name)),
                    field.fields(),
                    place.force_nullable,
                    place.parent_is_localized || field.localized,
                );
                let Some(input) = input else { return };
                match &field.kind {
                    FieldKind::Array(_) => nullable(named(input)).list(),
                    FieldKind::Group(_)
                        if !place.force_nullable && has_required_subfield(field) =>
                    {
                        required(input)
                    }
                    FieldKind::Group(_) => named(input),
                    _ => {
                        into.insert(name.into(), InputValue::new(input));
                        return;
                    }
                }
            }
            FieldKind::Blocks(_) => scalar(Scalar::Json),
            FieldKind::Checkbox(_) => scalar(Scalar::Boolean),
            FieldKind::Json(_) | FieldKind::RichText(_) => nullable(scalar(Scalar::Json)),
            FieldKind::Number(kind) => {
                let number = if name == "id" {
                    Scalar::Int
                } else {
                    Scalar::Float
                };
                nullable(list_if(kind.has_many, scalar(number)))
            }
            FieldKind::Point(_) => nullable(scalar(Scalar::Float).list()),
            FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                let relation = match field.relation_to() {
                    Some(Relation::Many(slugs)) => {
                        let name = format!(
                            "{}RelationshipInput",
                            combine(place.parent_name, &joined_words(name))
                        );
                        named(self.relation_input(name, "RelationTo", slugs))
                    }
                    Some(Relation::One(slug)) => {
                        let collection = self.config.collection(slug);
                        scalar(collection.map_or_else(
                            || id_scalar(self.id_type),
                            |collection| self.collection_id(collection),
                        ))
                    }
                    None => return,
                };
                list_if(field.has_many(), relation)
            }
            FieldKind::Select(kind) => {
                let options = self.enumeration(
                    format!("{}_MutationInput", combine(place.parent_name, name)),
                    kind.options.iter().map(|option| option.value()),
                );
                nullable(list_if(kind.has_many, named(options)))
            }
            FieldKind::Text(kind) => nullable(list_if(kind.has_many, scalar(Scalar::String))),
            FieldKind::Code(_)
            | FieldKind::Date(_)
            | FieldKind::Email(_)
            | FieldKind::Radio(_)
            | FieldKind::Slug(_)
            | FieldKind::Textarea(_) => nullable(scalar(Scalar::String)),
        };
        into.insert(format_name(name), InputValue::new(type_ref));
    }

    pub fn relation_input(&mut self, name: String, suffix: &str, slugs: &[String]) -> TypeId {
        let relation =
            self.enumeration(format!("{name}{suffix}"), slugs.iter().map(String::as_str));
        let fields = Inputs::from([
            ("relationTo".into(), InputValue::new(relation)),
            ("value".into(), InputValue::new(Scalar::Json)),
        ]);
        self.input(name, fields)
    }
}

fn has_required_subfield(field: &Field) -> bool {
    if field.hidden {
        return false;
    }
    match &field.kind {
        FieldKind::Group(kind) => kind.fields.iter().any(|field| {
            (field.affects_data() && !field.hidden && field.required)
                || has_required_subfield(field)
        }),
        FieldKind::Array(kind) => kind.fields.iter().any(has_required_subfield),
        _ => false,
    }
}
