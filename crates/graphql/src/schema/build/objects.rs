use super::{names::*, *};
use crate::resolve::{Join, Relationship, RichText};
use cargohold_contracts::{
    BlockRef, FieldKind, FlattenedField, JoinField, Relation, SelectOption, text,
};

#[derive(Clone, Copy)]
struct Place<'p> {
    collection: Option<&'p str>,
    force_nullable: bool,
    parent_is_localized: bool,
    parent_name: &'p str,
}

impl Builder<'_> {
    pub fn object_fields(&mut self, object: Object) -> Result<Fields> {
        let place = Place {
            collection: object.collection.as_deref(),
            force_nullable: object.force_nullable,
            parent_is_localized: object.parent_is_localized,
            parent_name: &object.parent_name,
        };
        let mut fields = object.base;
        self.add_fields(&mut fields, &object.fields, place)?;
        Ok(fields)
    }

    fn add_fields(&mut self, into: &mut Fields, fields: &[Field], place: Place<'_>) -> Result<()> {
        fields
            .iter()
            .try_for_each(|field| self.add_field(into, field, place))
    }

    fn add_field(&mut self, into: &mut Fields, field: &Field, place: Place<'_>) -> Result<()> {
        let name = field.name().unwrap_or_default();
        let (kind, force_nullable) = match &field.kind {
            FieldKind::Ui(_) => return Ok(()),
            FieldKind::Row(_) | FieldKind::Collapsible(_) => {
                return self.add_fields(into, field.fields(), place);
            }
            FieldKind::Group(_) | FieldKind::Tab(_) if field.name().is_none() => {
                return self.add_fields(into, field.fields(), place);
            }
            FieldKind::Tabs(kind) => return self.add_fields(into, &kind.tabs, place),
            FieldKind::Group(kind) => {
                if let Some(id) = self.group(field, kind.interface_name.as_deref(), place)? {
                    into.insert(
                        format_name(name),
                        FieldDef::new(id, Resolver::Group(name.into())),
                    );
                }
                return Ok(());
            }
            FieldKind::Tab(kind) => {
                if let Some(id) = self.group(field, kind.interface_name.as_deref(), place)? {
                    into.insert(name.into(), FieldDef::new(id, Resolver::Group(name.into())));
                }
                return Ok(());
            }
            FieldKind::Join(kind) => {
                let join = self.join(field, kind, place)?;
                into.insert(format_name(name), join);
                return Ok(());
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                let relationship = self.relationship(field, place)?;
                into.insert(format_name(name), relationship);
                return Ok(());
            }
            FieldKind::Array(kind) => {
                let Some(id) = self.array(field, kind.interface_name.as_deref(), place)? else {
                    return Ok(());
                };
                (many(id), false)
            }
            FieldKind::Blocks(kind) => {
                let types = self.blocks(&kind.blocks, place)?;
                if types.is_empty() {
                    return Ok(());
                }
                let union = self.add(
                    combine(place.parent_name, &joined_words(name)),
                    TypeKind::Union {
                        types: types.values().copied().collect(),
                        resolve_type: ResolveType::Key {
                            key: "blockType",
                            types,
                        },
                    },
                );
                (many(union), false)
            }
            FieldKind::Radio(kind) => (
                named(self.options(combine(place.parent_name, name), &kind.options)),
                place.force_nullable,
            ),
            FieldKind::Select(kind) => {
                let options = self.options(combine(place.parent_name, name), &kind.options);
                (
                    if kind.has_many {
                        many(options)
                    } else {
                        named(options)
                    },
                    place.force_nullable,
                )
            }
            FieldKind::Number(kind) => {
                let number = if name == "id" {
                    Scalar::Int
                } else {
                    Scalar::Float
                };
                (
                    if kind.has_many {
                        many(number)
                    } else {
                        scalar(number)
                    },
                    place.force_nullable,
                )
            }
            FieldKind::Text(kind) if kind.has_many => (many(Scalar::String), place.force_nullable),
            FieldKind::Point(_) => (many(Scalar::Float), place.force_nullable),
            FieldKind::Checkbox(_) => (scalar(Scalar::Boolean), place.force_nullable),
            FieldKind::Date(_) => (scalar(Scalar::DateTime), place.force_nullable),
            FieldKind::Email(_) => (scalar(Scalar::EmailAddress), place.force_nullable),
            FieldKind::Json(_) | FieldKind::RichText(_) => {
                (scalar(Scalar::Json), place.force_nullable)
            }
            FieldKind::Code(_)
            | FieldKind::Slug(_)
            | FieldKind::Text(_)
            | FieldKind::Textarea(_) => (scalar(Scalar::String), place.force_nullable),
        };
        let type_ref = with_nullable(kind, field, force_nullable, place.parent_is_localized);
        let definition = if matches!(field.kind, FieldKind::RichText(_)) {
            let rich_text = RichText {
                field: field.clone(),
                parent_is_localized: place.parent_is_localized,
            };
            FieldDef::new(type_ref, Resolver::RichText(Arc::new(rich_text)))
                .args([("depth", Scalar::Int)])
        } else {
            FieldDef::new(type_ref, Resolver::Property(name.into()))
        };
        into.insert(format_name(name), definition);
        Ok(())
    }

    fn options(&mut self, name: String, options: &[SelectOption]) -> TypeId {
        self.enumeration(name, options.iter().map(SelectOption::value))
    }

    fn nested_name(field: &Field, interface_name: Option<&str>, place: Place<'_>) -> String {
        interface_name.map_or_else(
            || {
                combine(
                    place.parent_name,
                    &joined_words(field.name().unwrap_or_default()),
                )
            },
            Into::into,
        )
    }

    fn nested(&mut self, name: &str, field: &Field, place: Place<'_>) -> Result<Option<TypeId>> {
        let (collection, force_nullable) = if matches!(field.kind, FieldKind::Tab(_)) {
            (place.collection.map(Into::into), place.force_nullable)
        } else {
            let is_required = is_required(field, place.parent_is_localized);
            (None, !(place.force_nullable && is_required))
        };
        let fields = self.object_fields(Object {
            fields: field.fields().to_vec(),
            base: Fields::new(),
            collection,
            force_nullable,
            parent_is_localized: field.localized || place.parent_is_localized,
            parent_name: name.into(),
        })?;
        Ok((!fields.is_empty()).then(|| self.object(name, fields)))
    }

    fn array(
        &mut self,
        field: &Field,
        interface_name: Option<&str>,
        place: Place<'_>,
    ) -> Result<Option<TypeId>> {
        let name = Self::nested_name(field, interface_name, place);
        if let Some(id) = self.arrays.get(&name) {
            return Ok(Some(*id));
        }
        let id = self.nested(&name, field, place)?;
        if let Some(id) = id {
            self.arrays.insert(name, id);
        }
        Ok(id)
    }

    fn group(
        &mut self,
        field: &Field,
        interface_name: Option<&str>,
        place: Place<'_>,
    ) -> Result<Option<TypeId>> {
        let name = Self::nested_name(field, interface_name, place);
        if let Some(id) = self.groups.get(&name) {
            return Ok(Some(*id));
        }
        let id = self.nested(&name, field, place)?;
        if let Some(id) = id {
            self.groups.insert(name, id);
        }
        Ok(id)
    }

    fn blocks(
        &mut self,
        blocks: &[BlockRef],
        place: Place<'_>,
    ) -> Result<IndexMap<String, TypeId>> {
        let mut types = IndexMap::new();
        for block in blocks {
            let block = match block {
                BlockRef::Block(block) => &**block,
                BlockRef::Slug(slug) => match self.config.block(slug) {
                    Some(block) => &block.block,
                    None => {
                        return Err(GraphqlError::new(format!(
                            "The block \"{slug}\" does not exist."
                        )));
                    }
                },
            };
            let id = match self.blocks.get(&block.slug) {
                Some(id) => *id,
                None => {
                    let singular_name = block
                        .graphql
                        .as_ref()
                        .and_then(|graphql| graphql.singular_name.clone());
                    let name = block
                        .interface_name
                        .clone()
                        .or(singular_name)
                        .unwrap_or_else(|| joined_words(&block.slug));
                    let id = self.add(
                        &name,
                        TypeKind::Object {
                            fields: Fields::new(),
                            block_slug: Some(block.slug.clone()),
                        },
                    );
                    self.blocks.insert(block.slug.clone(), id);
                    let mut fields = block.fields.clone();
                    fields.push(text("blockType").into());
                    let evaluated = self.object_fields(Object {
                        fields,
                        base: Fields::new(),
                        collection: None,
                        force_nullable: place.force_nullable,
                        parent_is_localized: place.parent_is_localized,
                        parent_name: name,
                    })?;
                    if let TypeKind::Object { fields, .. } = &mut self.types[id.0].kind {
                        *fields = evaluated;
                    }
                    id
                }
            };
            types.insert(block.slug.clone(), id);
        }
        Ok(types)
    }

    fn join(&mut self, field: &Field, kind: &JoinField, place: Place<'_>) -> Result<FieldDef> {
        let name = field.name().unwrap_or_default();
        let (docs, filter) = match &kind.collection {
            Relation::One(slug) => {
                let types = self.collection_types(slug)?;
                (many(types.object), named(types.where_input))
            }
            Relation::Many(_) => (scalar(Scalar::Json), scalar(Scalar::Json)),
        };
        let object = self.object(
            combine(place.parent_name, &joined_words(name)),
            plain([
                ("docs", docs.non_null()),
                ("hasNextPage", required(Scalar::Boolean)),
                ("totalDocs", scalar(Scalar::Int)),
            ]),
        );
        let is_polymorphic = kind
            .collection
            .collections()
            .first()
            .and_then(|slug| self.config.collection(slug))
            .and_then(|collection| field_at(&collection.flattened_fields, &kind.on))
            .and_then(|target| target.relation_to())
            .is_some_and(Relation::is_polymorphic);
        let mut definition = FieldDef::new(
            object,
            Resolver::Join(Arc::new(Join {
                name: name.into(),
                collection: kind.collection.clone(),
                on: kind.on.clone(),
                is_polymorphic,
                parent_collection: place.collection.map(Into::into),
            })),
        )
        .args([
            ("count", scalar(Scalar::Boolean)),
            ("limit", scalar(Scalar::Int)),
            ("page", scalar(Scalar::Int)),
            ("sort", scalar(Scalar::String)),
            ("where", filter),
        ]);
        definition.complexity = complexity(field);
        Ok(definition)
    }

    fn relationship(&mut self, field: &Field, place: Place<'_>) -> Result<FieldDef> {
        let name = field.name().unwrap_or_default();
        let config = self.config;
        let is_available =
            |slug: &String| matches!(config.collection(slug), Some(c) if !c.graphql.is_disabled());
        let relation_to = field.relation_to().cloned().unwrap_or_default();
        let object = match &relation_to {
            Relation::One(slug) => self.collection_types(slug)?.object,
            Relation::Many(slugs) => {
                let slugs: Vec<_> = if matches!(field.kind, FieldKind::Upload(_)) {
                    slugs.iter().collect()
                } else {
                    slugs.iter().filter(|slug| is_available(slug)).collect()
                };
                let full_name = combine(place.parent_name, &joined_words(name));
                let relation = self.enumeration(
                    format!("{full_name}_RelationTo"),
                    slugs.iter().map(|slug| slug.as_str()),
                );
                let mut types = IndexMap::new();
                for slug in slugs {
                    types.insert(slug.clone(), self.collection_types(slug)?.object);
                }
                let union = self.add(
                    &full_name,
                    TypeKind::Union {
                        types: types.values().copied().collect(),
                        resolve_type: ResolveType::Key {
                            key: "collection",
                            types,
                        },
                    },
                );
                self.object(
                    format!("{full_name}_Relationship"),
                    plain([("relationTo", named(relation)), ("value", named(union))]),
                )
            }
        };
        let uses_drafts = relation_to
            .collections()
            .iter()
            .filter(|slug| is_available(slug))
            .filter_map(|slug| config.collection(slug))
            .any(|collection| has_drafts(collection));
        let type_ref = if field.has_many() {
            with_nullable(many(object), field, false, place.parent_is_localized)
        } else {
            named(object)
        };
        let args = uses_drafts
            .then(|| ("draft", scalar(Scalar::Boolean)))
            .into_iter()
            .chain(self.locale.map(|id| ("locale", named(id))))
            .chain(self.fallback_locale.map(|id| ("fallbackLocale", named(id))));
        let mut definition = FieldDef::new(
            type_ref,
            Resolver::Relationship(Arc::new(Relationship {
                name: name.into(),
                has_many: field.has_many(),
                relation_to: relation_to.clone(),
            })),
        )
        .args(args);
        definition.complexity = complexity(field);
        Ok(definition)
    }
}

pub fn has_drafts(collection: &SanitizedCollection) -> bool {
    collection
        .versions
        .get()
        .is_some_and(|versions| versions.drafts.is_enabled())
}

fn complexity(field: &Field) -> i64 {
    field
        .graphql
        .as_ref()
        .and_then(|graphql| graphql.complexity)
        .unwrap_or(10)
}

fn field_at<'f>(fields: &'f [FlattenedField], path: &str) -> Option<&'f Field> {
    let (name, rest) = path.split_once('.').unwrap_or((path, ""));
    let field = fields.iter().find(|field| field.name() == Some(name))?;
    if rest.is_empty() {
        Some(&field.field)
    } else {
        field_at(&field.fields, rest)
    }
}
