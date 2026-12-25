use std::collections::HashMap;

use cargohold_contracts::{
    BlockRef, Collection, CompoundIndex, Error, Field, FieldKind, FlattenedField, IndexedField,
    JoinField, Relation, RequiredPath, Result, SanitizedCollection, SanitizedIndex, SanitizedJoin,
    Sort, flatten_fields,
};

use crate::{fields::join_path, invalid};

pub(crate) struct Found<'a> {
    pub field: &'a FlattenedField,
    pub is_localized: bool,
    pub localized_path: String,
    pub path: String,
}

pub(crate) fn find<'a>(mut fields: &'a [FlattenedField], path: &str) -> Option<Found<'a>> {
    let mut segments = path.split('.').peekable();
    let mut localized_path = String::new();
    let mut is_localized = false;
    let mut found = None;
    let mut found_path = String::new();
    while let Some(segment) = segments.next() {
        let field = fields.iter().find(|field| field.name() == Some(segment))?;
        localized_path = join_path(&localized_path, segment);
        if field.localized {
            is_localized = true;
            localized_path.push_str(".<locale>");
        }
        let parent = found_path.clone();
        found_path = join_path(&found_path, segment);
        let block = segments.peek().and_then(|slug| {
            field.blocks.iter().find_map(|block| match block {
                cargohold_contracts::FlattenedBlockRef::Block(block) if block.slug == *slug => {
                    Some(block)
                }
                _ => None,
            })
        });
        if let Some(block) = block {
            localized_path = join_path(&localized_path, segments.next()?);
            segments.peek()?;
            found_path = join_path(&found_path, &block.slug);
            fields = &block.flattened_fields;
        } else if matches!(
            field.kind,
            FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_)
        ) {
            fields = &field.fields;
        } else if segments.peek().is_some() {
            found_path = parent;
        }
        found = Some(field);
    }
    Some(Found {
        field: found?,
        is_localized,
        localized_path,
        path: found_path,
    })
}

fn change(fields: &mut [Field], path: &[&str], update: &mut dyn FnMut(&mut Field)) -> bool {
    let Some((first, rest)) = path.split_first() else {
        return false;
    };
    for field in fields {
        if matches!(field.kind, FieldKind::Ui(_)) {
            continue;
        }
        let Some(name) = field.name() else {
            if locate(field.fields(), first)
                && field
                    .fields_mut()
                    .is_some_and(|fields| change(fields, path, update))
            {
                return true;
            }
            continue;
        };
        if name != *first {
            continue;
        }
        if rest.is_empty() {
            update(field);
            return true;
        }
        if let FieldKind::Blocks(kind) = &mut field.kind {
            let block = kind.blocks.iter_mut().find_map(|block| match block {
                BlockRef::Block(block) if block.slug == rest[0] => Some(block),
                _ => None,
            });
            return block.is_some_and(|block| change(&mut block.fields, &rest[1..], update));
        }
        return field
            .fields_mut()
            .is_some_and(|fields| change(fields, rest, update));
    }
    false
}

fn locate(fields: &[Field], name: &str) -> bool {
    fields.iter().any(|field| match field.name() {
        Some(own) => own == name && !matches!(field.kind, FieldKind::Ui(_)),
        None => locate(field.fields(), name),
    })
}

struct Join {
    field: Field,
    is_localized: bool,
    path: String,
}

impl Join {
    fn kind(&self) -> Option<&JoinField> {
        match &self.field.kind {
            FieldKind::Join(kind) => Some(kind),
            _ => None,
        }
    }
}

fn joins_in(fields: &[FlattenedField], path: &str, is_localized: bool) -> Vec<Join> {
    let mut joins = Vec::new();
    for field in fields {
        let path = join_path(path, field.name().unwrap_or_default());
        if matches!(field.kind, FieldKind::Join(_)) {
            joins.push(Join {
                field: field.field.clone(),
                is_localized,
                path,
            });
        } else {
            joins.extend(joins_in(
                &field.fields,
                &path,
                is_localized || field.localized,
            ));
        }
    }
    joins
}

fn missing(field: &Field, on: &str, collection: &str) -> Error {
    Error::configuration(
        "InvalidFieldJoin",
        format!(
            "Invalid join field {}. The config does not have a field '{on}' in collection '{collection}'.",
            field.name().unwrap_or_default()
        ),
    )
}

fn target<'a>(
    flattened: &'a HashMap<String, Vec<FlattenedField>>,
    join: &Join,
    collection: &str,
    on: &str,
) -> Result<Found<'a>> {
    flattened
        .get(collection)
        .and_then(|fields| find(fields, on))
        .filter(|found| found.field.relation_to().is_some())
        .ok_or_else(|| missing(&join.field, on, collection))
}

pub(crate) struct OrderableJoin {
    pub collection: String,
    pub field_name: String,
    pub on: String,
}

pub(crate) fn resolve(collections: &mut [Collection]) -> Result<Vec<OrderableJoin>> {
    let flattened: HashMap<String, Vec<FlattenedField>> = collections
        .iter()
        .map(|collection| (collection.slug.clone(), flatten_fields(&collection.fields)))
        .collect();
    let mut orderable = Vec::new();
    let mut indexed = Vec::new();
    for collection in collections.iter_mut() {
        for join in joins_in(&flattened[&collection.slug], "", false) {
            let Some(kind) = join.kind() else {
                continue;
            };
            for slug in kind.collection.collections() {
                let found = target(&flattened, &join, slug, &kind.on)?;
                if !found.field.index && !found.field.unique {
                    indexed.push((slug.clone(), found.path));
                }
            }
            let Relation::One(slug) = &kind.collection else {
                continue;
            };
            let found = target(&flattened, &join, slug, &kind.on)?;
            let has_many = found.field.has_many();
            let is_localized = found.field.localized;
            let order = kind.orderable.then(|| {
                let path = join.path.replace('.', "_");
                format!("_{slug}_{path}_order")
            });
            let path: Vec<&str> = join.path.split('.').collect();
            change(&mut collection.fields, &path, &mut |field| {
                field.localized = is_localized;
                if let FieldKind::Join(kind) = &mut field.kind {
                    kind.has_many = Some(has_many);
                    if let Some(order) = &order {
                        kind.default_sort.get_or_insert(Sort::from(order.as_str()));
                    }
                }
            });
            if let Some(field_name) = order {
                orderable.push(OrderableJoin {
                    collection: slug.clone(),
                    field_name,
                    on: kind.on.clone(),
                });
            }
        }
    }
    for (slug, on) in indexed {
        let path: Vec<&str> = on.split('.').collect();
        for collection in collections.iter_mut().filter(|one| one.slug == slug) {
            change(&mut collection.fields, &path, &mut |field| {
                field.index = true
            });
        }
    }
    Ok(orderable)
}

pub(crate) fn resolve_virtual(collections: &mut [Collection]) -> Result<()> {
    let flattened: HashMap<String, Vec<FlattenedField>> = collections
        .iter()
        .map(|collection| (collection.slug.clone(), flatten_fields(&collection.fields)))
        .collect();
    for collection in collections.iter_mut() {
        let own = &flattened[&collection.slug];
        let owner = format!("collection {}", collection.slug);
        for path in virtual_lists(own, own, &flattened, &owner, "")? {
            let path: Vec<&str> = path.split('.').collect();
            change(&mut collection.fields, &path, &mut set_has_many);
        }
    }
    Ok(())
}

fn set_has_many(field: &mut Field) {
    match &mut field.kind {
        FieldKind::Number(kind) => kind.has_many = true,
        FieldKind::Select(kind) => kind.has_many = true,
        FieldKind::Text(kind) => kind.has_many = true,
        _ => {}
    }
}

pub(crate) fn virtual_lists(
    fields: &[FlattenedField],
    root: &[FlattenedField],
    collections: &HashMap<String, Vec<FlattenedField>>,
    owner: &str,
    parent: &str,
) -> Result<Vec<String>> {
    let mut lists = Vec::new();
    for field in fields {
        let name = field.name().unwrap_or_default();
        let own_path = join_path(parent, name);
        if let Some(cargohold_contracts::Virtual::Path(path)) = &field.virtual_field
            && matches!(
                field.kind,
                FieldKind::Number(_) | FieldKind::Select(_) | FieldKind::Text(_)
            )
        {
            match lists_on(path, root, collections) {
                0 => {}
                1 => lists.push(own_path.clone()),
                _ => {
                    return Err(invalid(format!(
                        "Virtual field {name} in {owner} references 2 or more hasMany relationships on the path {path} which is not allowed."
                    )));
                }
            }
        }
        lists.extend(virtual_lists(
            &field.fields,
            root,
            collections,
            owner,
            &own_path,
        )?);
    }
    Ok(lists)
}

fn lists_on<'a>(
    path: &str,
    mut fields: &'a [FlattenedField],
    collections: &'a HashMap<String, Vec<FlattenedField>>,
) -> usize {
    let mut lists = 0;
    let mut segments = path.split('.').peekable();
    while let Some(segment) = segments.next() {
        let Some(field) = fields.iter().find(|field| field.name() == Some(segment)) else {
            break;
        };
        match &field.kind {
            FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_) => fields = &field.fields,
            FieldKind::Relationship(_) | FieldKind::Upload(_) if segments.peek().is_some() => {
                if let Some(Relation::One(slug)) = field.relation_to() {
                    lists += usize::from(field.has_many());
                    if let Some(related) = collections.get(slug) {
                        fields = related;
                    }
                }
            }
            _ => {}
        }
    }
    lists
}

pub(crate) fn finish(collections: Vec<Collection>) -> Result<Vec<SanitizedCollection>> {
    let mut sanitized: Vec<SanitizedCollection> = collections
        .into_iter()
        .map(SanitizedCollection::from)
        .collect();
    let flattened: HashMap<String, Vec<FlattenedField>> = sanitized
        .iter()
        .map(|collection| (collection.slug.clone(), collection.flattened_fields.clone()))
        .collect();
    for collection in &mut sanitized {
        for join in joins_in(&collection.flattened_fields, "", false) {
            let Some(kind) = join.kind() else {
                continue;
            };
            let mut own = SanitizedJoin {
                field: join.field.clone(),
                join_path: join.path.clone(),
                localized_path: None,
                parent_is_localized: join.is_localized,
                target_field: None,
            };
            let Relation::One(slug) = &kind.collection else {
                collection.polymorphic_joins.push(own);
                continue;
            };
            let found = target(&flattened, &join, slug, &kind.on)?;
            let field = found.field.field.clone();
            own.localized_path = found.is_localized.then_some(found.localized_path);
            own.target_field = Some(field.clone());
            set_target(&mut collection.flattened_fields, &join.path, &field);
            collection.joins.entry(slug.clone()).or_default().push(own);
        }
        collection.sanitized_indexes = collection
            .indexes
            .iter()
            .map(|index| compound_index(&collection.flattened_fields, index))
            .collect::<Result<_>>()?;
    }
    Ok(sanitized)
}

fn set_target(fields: &mut [FlattenedField], path: &str, target: &Field) {
    let (name, rest) = path.split_once('.').unwrap_or((path, ""));
    let Some(field) = fields.iter_mut().find(|field| field.name() == Some(name)) else {
        return;
    };
    if rest.is_empty() {
        field.target = Some(target.clone());
    } else {
        set_target(&mut field.fields, rest, target);
    }
}

fn compound_index(fields: &[FlattenedField], index: &CompoundIndex) -> Result<SanitizedIndex> {
    let is_conditional = index.unique && !index.require_exists.is_empty();
    let mut indexed = Vec::new();
    for path in &index.fields {
        let found =
            find(fields, path).ok_or_else(|| invalid(format!("Field {path} was not found")))?;
        if matches!(
            found.field.kind,
            FieldKind::Array(_) | FieldKind::Blocks(_) | FieldKind::Group(_) | FieldKind::Tab(_)
        ) {
            return Err(invalid(format!(
                "Compound index on {} cannot be set. Path: {}",
                found.field.kind.type_name(),
                found.localized_path
            )));
        }
        let is_in_rows = path.match_indices('.').any(|(end, _)| {
            find(fields, &path[..end]).is_some_and(|parent| {
                matches!(
                    parent.field.kind,
                    FieldKind::Array(_) | FieldKind::Blocks(_)
                )
            })
        });
        if is_conditional && is_in_rows {
            return Err(invalid(format!(
                "Unique compound indexes with requireExists cannot index paths within arrays or blocks. Path: {path}"
            )));
        }
        indexed.push(IndexedField {
            field: found.field.clone(),
            localized_path: found.localized_path,
            path: path.clone(),
            path_has_localized: found.is_localized,
        });
    }
    let require_exists = index
        .require_exists
        .iter()
        .map(|path| {
            let found = find(fields, path)
                .ok_or_else(|| invalid(format!("Field {path} in requireExists was not found")))?;
            Ok(RequiredPath {
                localized_path: found.localized_path,
                path: path.clone(),
                path_has_localized: found.is_localized,
            })
        })
        .collect::<Result<_>>()?;
    Ok(SanitizedIndex {
        fields: indexed,
        unique: index.unique,
        require_exists,
    })
}
