use cargohold_contracts::{
    Clause, Condition, FieldKind, FlattenedField, Operator, Relation, SanitizedCollection,
    SanitizedConfig, Value, Virtual, Where, field,
};

pub fn is_nested_query(value: &Value) -> bool {
    value.is_object()
}

pub(crate) fn takes_nested_query(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::Contains | Operator::Equals | Operator::NotEquals
    )
}

pub(crate) fn many_related<'a>(
    config: &'a SanitizedConfig,
    field: &FlattenedField,
) -> Option<&'a std::sync::Arc<SanitizedCollection>> {
    match field.relation_to() {
        Some(Relation::One(slug)) if field.has_many() => config.collection(slug),
        _ => None,
    }
}

fn is_valid(filter: &Where) -> bool {
    filter.0.iter().all(|clause| match clause {
        Clause::And(filters) | Clause::Or(filters) => filters.iter().all(is_valid),
        Clause::Field(_) => true,
        Clause::Invalid(_) => false,
    })
}

fn map_conditions(filter: Where, change: &mut impl FnMut(Condition) -> Condition) -> Where {
    let clauses = filter.0.into_iter().map(|clause| match clause {
        Clause::And(filters) => Clause::And(map_all(filters, change)),
        Clause::Or(filters) => Clause::Or(map_all(filters, change)),
        Clause::Field(condition) => Clause::Field(change(condition)),
        Clause::Invalid(path) => Clause::Invalid(path),
    });
    Where(clauses.collect())
}

fn map_all(filters: Vec<Where>, change: &mut impl FnMut(Condition) -> Condition) -> Vec<Where> {
    filters
        .into_iter()
        .map(|filter| map_conditions(filter, change))
        .collect()
}

pub fn prefix_paths(filter: Where, prefix: &str) -> Where {
    map_conditions(filter, &mut |condition| Condition {
        path: format!("{prefix}.{}", condition.path),
        ..condition
    })
}

pub fn append_version(filter: Where) -> Where {
    map_conditions(filter, &mut |condition| Condition {
        path: version_path(&condition.path),
        ..condition
    })
}

pub fn append_global_version(filter: Where) -> Where {
    map_conditions(filter, &mut |condition| {
        if condition.path == "id" {
            return Condition::new("id", vec![(Operator::Exists, false.into())]);
        }
        Condition {
            path: version_path(&condition.path),
            ..condition
        }
    })
}

pub(crate) fn version_path(path: &str) -> String {
    match path {
        "id" => "parent".into(),
        path => format!("version.{path}"),
    }
}

pub fn exclude_trashed(collection: &SanitizedCollection, trash: bool, filter: Where) -> Where {
    if collection.trash && !trash {
        filter.and(field("deletedAt").exists(false))
    } else {
        filter
    }
}

pub fn resolve_virtual_fields(
    config: &SanitizedConfig,
    fields: &[FlattenedField],
    filter: Where,
) -> Where {
    let resolve_all = |filters: Vec<Where>| {
        let filters = filters.into_iter();
        filters
            .map(|filter| resolve_virtual_fields(config, fields, filter))
            .collect()
    };
    let clauses = filter.0.into_iter().map(|clause| match clause {
        Clause::And(filters) => Clause::And(resolve_all(filters)),
        Clause::Or(filters) => Clause::Or(resolve_all(filters)),
        Clause::Field(mut condition) => {
            let (path, last) = resolve_virtual_path(config, fields, &condition.path);
            if let Some(related) = last.and_then(|field| many_related(config, field)) {
                for (operator, value) in &mut condition.operators {
                    if !takes_nested_query(*operator) || !is_nested_query(value) {
                        continue;
                    }
                    let nested = Where::from(value.clone());
                    if is_valid(&nested) {
                        *value = resolve_virtual_fields(config, &related.flattened_fields, nested)
                            .into();
                    }
                }
            }
            Clause::Field(Condition { path, ..condition })
        }
        Clause::Invalid(path) => Clause::Invalid(match path.rsplit_once('.') {
            Some((path, operator)) => {
                let (path, _) = resolve_virtual_path(config, fields, path);
                format!("{path}.{operator}")
            }
            None => resolve_virtual_path(config, fields, &path).0,
        }),
    });
    Where(clauses.collect())
}

fn resolve_virtual_path<'a>(
    config: &'a SanitizedConfig,
    mut fields: &'a [FlattenedField],
    path: &str,
) -> (String, Option<&'a FlattenedField>) {
    let mut segments: Vec<&str> = path.split('.').collect();
    let mut last = None;
    for segment in &mut segments {
        let Some(field) = fields.iter().find(|field| field.name() == Some(segment)) else {
            break;
        };
        last = Some(field);
        if let Some(Virtual::Path(path)) = &field.virtual_field {
            *segment = path;
        }
        if crate::paths::has_nested_fields(field) {
            fields = &field.fields;
        }
        if let Some(Relation::One(slug)) = field.relation_to()
            && let Some(related) = config.collection(slug)
        {
            fields = &related.flattened_fields;
        }
    }
    (segments.join("."), last)
}

pub(crate) fn is_many(field: &FlattenedField) -> bool {
    matches!(field.kind, FieldKind::Join(_)) || (field.relation_to().is_some() && field.has_many())
}
