use std::sync::Arc;

use cargohold_contracts::{
    Clause, Condition, Error, Field, FieldKind, FlattenedField, IdType, Operator, Relation, Result,
    SanitizedCollection, Value, Where, text,
};
use cargohold_fields::{
    js::{is_truthy, parse_float, to_number, to_text},
    parse_date,
};
use cargohold_query::{PathStart, Paths, field_by_path, is_nested_query};
use futures_core::future::BoxFuture;
use http::StatusCode;
use mongodb::bson::{Bson, Document, doc};

use crate::{
    access::Access,
    days::whole_days,
    schema::{IdKind, Kind, Model, Source},
    values::{number_to_bson, object_id, to_bson},
};

#[derive(Clone, Copy)]
pub(crate) struct Fields<'b> {
    pub list: &'b [FlattenedField],
    pub id: IdKind,
    pub collection: Option<&'b Arc<SanitizedCollection>>,
    pub is_shared: bool,
}

struct Search<'b> {
    access: &'b Access<'b>,
    fields: Fields<'b>,
    locale: Option<&'b str>,
    condition: &'b Condition,
    operator: Operator,
    value: &'b Value,
}

fn add(query: &mut Document, condition: Document) {
    for (key, value) in condition {
        let is_known = query.contains_key(&key);
        let more = match value {
            Bson::Array(more) if key == "$and" => more,
            value if is_known => vec![doc! { key: value }.into()],
            value => {
                query.insert(key, value);
                continue;
            }
        };
        match query.get_mut("$and") {
            Some(Bson::Array(all)) => all.extend(more),
            _ => {
                query.insert("$and", more);
            }
        }
    }
}

pub(crate) fn has_near(filter: &Where) -> bool {
    filter.0.iter().any(|clause| match clause {
        Clause::And(filters) | Clause::Or(filters) => filters.iter().any(has_near),
        Clause::Field(condition) => {
            let mut operators = condition.operators.iter();
            operators.any(|(operator, _)| *operator == Operator::Near)
        }
        Clause::Invalid(_) => false,
    })
}

fn symbol(operator: Operator) -> &'static str {
    match operator {
        Operator::All => "$all",
        Operator::Exists => "$exists",
        Operator::GreaterThan => "$gt",
        Operator::GreaterThanEqual => "$gte",
        Operator::In => "$in",
        Operator::Intersects => "$geoIntersects",
        Operator::LessThan => "$lt",
        Operator::LessThanEqual => "$lte",
        Operator::Near => "$near",
        Operator::NotEquals | Operator::NotLike => "$ne",
        Operator::NotIn => "$nin",
        Operator::Within => "$geoWithin",
        Operator::Contains | Operator::Equals | Operator::Like => "$eq",
    }
}

fn is_spatial(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::Intersects | Operator::Near | Operator::Within
    )
}

fn is_negative(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::NotEquals | Operator::NotIn | Operator::NotLike
    )
}

fn one_of(path: &str, operator: Operator, values: Vec<Bson>) -> Document {
    let symbol = if is_negative(operator) { "$nin" } else { "$in" };
    doc! { path: { symbol: values } }
}

fn compared(path: &str, operator: Operator, value: Bson) -> Document {
    doc! { path: { symbol(operator): value } }
}

fn list(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        Value::String(text) => text.split(',').map(Value::from).collect(),
        value => vec![value.clone()],
    }
}

fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if r"\^$*+?.()|[]{}".contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn pattern(text: &str) -> Document {
    doc! { "$regex": escaped(text), "$options": "i" }
}

fn words(path: &str, operator: Operator, text: &str) -> Document {
    let words = text.split(' ').map(|word| match operator {
        Operator::NotLike => doc! { path: { "$not": pattern(word) } },
        _ => doc! { path: pattern(word) },
    });
    let mut words: Vec<Document> = words.collect();
    match words.pop() {
        Some(only) if words.is_empty() => only,
        last => {
            words.extend(last);
            doc! { "$and": words }
        }
    }
}

fn is_wanted(is_number: bool, value: &Value) -> bool {
    if is_number {
        value != "false" && is_truthy(Some(value))
    } else {
        value == "true" || *value == true
    }
}

fn exists(field: Option<&Field>, is_number: bool, path: &str, value: &Value) -> Document {
    let counts_empty_text = field.is_some_and(|field| {
        !field.has_many()
            && !matches!(
                field.kind,
                FieldKind::Array(_)
                    | FieldKind::Blocks(_)
                    | FieldKind::Checkbox(_)
                    | FieldKind::Relationship(_)
                    | FieldKind::Upload(_)
            )
    });
    let mut empty = vec![Bson::Null];
    if counts_empty_text {
        empty.push("".into());
    }
    if is_wanted(is_number, value) {
        doc! { path: { "$exists": true, "$nin": empty } }
    } else {
        doc! { "$or": [{ path: { "$exists": false } }, { path: { "$in": empty } }] }
    }
}

fn near(path: &str, value: &Value) -> Document {
    let values = list(value);
    let number = |index: usize| {
        let number = match values.get(index)? {
            Value::Null => return None,
            Value::String(text) => parse_float(text),
            value => to_number(value),
        };
        (!number.is_nan()).then_some(number)
    };
    let longitude = number(0).filter(|longitude| longitude.abs() <= 180.0);
    let latitude = number(1).filter(|latitude| latitude.abs() <= 90.0);
    let (max, min) = (number(2), number(3));
    let (Some(longitude), Some(latitude), Some(_)) = (longitude, latitude, max.or(min)) else {
        return one_of(path, Operator::In, vec![]);
    };
    let mut search = doc! {
        "$geometry": { "type": "Point", "coordinates": [longitude, latitude] },
    };
    if let Some(max) = max.filter(|max| *max != 0.0) {
        search.insert("$maxDistance", max);
    }
    if let Some(min) = min.filter(|min| *min != 0.0) {
        search.insert("$minDistance", min);
    }
    compared(path, Operator::Near, search.into())
}

fn numbers(value: &Value) -> Bson {
    match value {
        Value::Array(items) => items.iter().map(numbers).collect::<Vec<_>>().into(),
        Value::String(_) => number_to_bson(to_number(value)),
        value => to_bson(value.clone()),
    }
}

fn geometry(value: &Value) -> Option<Bson> {
    let shape = value.as_object()?;
    if !shape.get("type")?.is_string() || !shape.get("coordinates")?.is_array() {
        return None;
    }
    let entries = shape.iter().map(|(name, value)| {
        let value = match name.as_str() {
            "coordinates" => numbers(value),
            _ => to_bson(value.clone()),
        };
        (name.clone(), value)
    });
    Some(Bson::Document(entries.collect()))
}

fn cast_id(kind: IdKind, value: &Value) -> Option<Bson> {
    match (kind, value) {
        (_, Value::Null) => None,
        (IdKind::BigInt | IdKind::Number, Value::String(text)) => {
            let number = parse_float(text);
            (!number.is_nan()).then(|| number_to_bson(number))
        }
        (kind, value) => kind.cast(value),
    }
}

pub(crate) fn by_id(
    path: &str,
    kind: IdKind,
    is_many: bool,
    operator: Operator,
    value: &Value,
) -> Document {
    let is_list = matches!(operator, Operator::In | Operator::NotIn | Operator::All);
    if is_list && !value.is_null() {
        let given: Vec<Value> = list(value)
            .into_iter()
            .filter(|value| is_truthy(Some(value)))
            .collect();
        let ids: Vec<Bson> = given.iter().filter_map(|id| cast_id(kind, id)).collect();
        return match operator {
            Operator::All if ids.len() == given.len() => compared(path, operator, ids.into()),
            Operator::All => one_of(path, operator, vec![]),
            operator => one_of(path, operator, ids),
        };
    }
    if value.is_null() {
        let null = Bson::Null;
        let given = if is_list { vec![null].into() } else { null };
        return compared(path, operator, given);
    }
    if let (Value::Array(items), true) = (value, is_many) {
        let ids = items.iter().map(|id| {
            let raw = || to_bson(id.clone());
            cast_id(kind, id).unwrap_or_else(raw)
        });
        return compared(path, operator, ids.collect::<Vec<_>>().into());
    }
    if let (IdKind::Text, Value::String(text)) = (kind, value) {
        match operator {
            Operator::Contains => return doc! { path: pattern(text) },
            Operator::Like | Operator::NotLike => return words(path, operator, text),
            _ => {}
        }
    }
    match cast_id(kind, value) {
        Some(id) => compared(path, operator, id),
        None => one_of(path, operator, vec![]),
    }
}

struct Polymorphic<'b> {
    kinds: Vec<(&'b str, IdKind)>,
}

impl Polymorphic<'_> {
    fn has_custom_ids(&self) -> bool {
        self.kinds.iter().any(|(_, kind)| *kind != IdKind::ObjectId)
    }

    fn cast(&self, slug: &Value, id: &Value) -> Bson {
        let slug = slug.as_str().unwrap_or_default();
        let kind = self.kinds.iter().find(|(known, _)| *known == slug);
        let id_of = |kind: IdKind| cast_id(kind, id);
        kind.and_then(|(_, kind)| id_of(*kind))
            .unwrap_or_else(|| to_bson(id.clone()))
    }

    fn candidates(&self, value: &Value) -> Vec<Bson> {
        if let Value::Object(relation) = value
            && let (Some(to), Some(id)) = (relation.get("relationTo"), relation.get("value"))
        {
            let (slug, id) = (to_bson(to.clone()), self.cast(to, id));
            return vec![
                doc! { "relationTo": &slug, "value": &id }.into(),
                doc! { "value": id, "relationTo": slug }.into(),
            ];
        }
        let Value::String(text) = value else {
            return vec![to_bson(value.clone())];
        };
        let mut found = Vec::new();
        match object_id(text) {
            Some(id) => found.push(Bson::ObjectId(id)),
            None if self.has_custom_ids() => found.push(text.into()),
            None => {}
        }
        let number = to_number(value);
        if self.has_custom_ids() && !number.is_nan() {
            found.push(number_to_bson(number));
        }
        found
    }

    fn compare(&self, path: &str, is_many: bool, operator: Operator, value: &Value) -> Document {
        match (operator, value) {
            (Operator::In | Operator::NotIn | Operator::All, Value::Null) => {
                compared(path, operator, vec![Bson::Null].into())
            }
            (Operator::In | Operator::NotIn, value) => {
                let values = list(value);
                let values = values.iter().filter(|value| is_truthy(Some(value)));
                let found = values.flat_map(|value| self.candidates(value));
                one_of(path, operator, found.collect())
            }
            (Operator::All, value) => {
                let conditions = list(value);
                let conditions = conditions
                    .iter()
                    .map(|value| one_of(path, Operator::In, self.candidates(value)));
                let conditions: Vec<Document> = conditions.collect();
                if conditions.is_empty() {
                    return one_of(path, operator, vec![]);
                }
                doc! { "$and": conditions }
            }
            (_, Value::Array(items)) if is_many => {
                let items = items.iter().map(|item| {
                    let first = self.candidates(item).into_iter().next();
                    first.unwrap_or_else(|| to_bson(item.clone()))
                });
                compared(path, operator, items.collect::<Vec<_>>().into())
            }
            (
                Operator::GreaterThan
                | Operator::GreaterThanEqual
                | Operator::LessThan
                | Operator::LessThanEqual,
                value,
            ) => match self.candidates(value).into_iter().next() {
                Some(value) => compared(path, operator, value),
                None => one_of(path, operator, vec![]),
            },
            (_, value) => one_of(path, operator, self.candidates(value)),
        }
    }
}

fn value_kind(field: &Field) -> Kind {
    match &field.kind {
        FieldKind::Checkbox(_) => Kind::Bool,
        FieldKind::Date(_) => Kind::Date,
        FieldKind::Number(_) => Kind::Number,
        FieldKind::Code(_)
        | FieldKind::Email(_)
        | FieldKind::Radio(_)
        | FieldKind::Select(_)
        | FieldKind::Slug(_)
        | FieldKind::Text(_)
        | FieldKind::Textarea(_) => Kind::Text { options: vec![] },
        _ => Kind::Json,
    }
}

fn converted(kind: &Kind, value: &Value) -> Bson {
    let cast = match (kind, value) {
        (Kind::Bool, Value::String(text)) => kind.cast(&Value::from(text.to_ascii_lowercase())),
        (Kind::Number, Value::String(_)) => {
            let number = to_number(value);
            (!number.is_nan()).then(|| number_to_bson(number))
        }
        (kind, value) => kind.cast(value),
    };
    cast.unwrap_or_else(|| to_bson(value.clone()))
}

fn by_value(field: &Field, path: &str, operator: Operator, value: &Value) -> Option<Document> {
    let kind = value_kind(field);
    let is_many = field.has_many();
    let convert = |value: &Value| converted(&kind, value);
    let has_text = matches!(kind, Kind::Text { .. } | Kind::Json);
    if let Operator::In | Operator::NotIn | Operator::All = operator {
        let values = list(value);
        let values = values
            .iter()
            .filter(|value| !matches!((&kind, value), (Kind::Date, Value::String(text)) if parse_date(text).is_none()));
        let values: Vec<Bson> = values
            .map(|value| match value {
                Value::String(text) if text.is_empty() && matches!(kind, Kind::Number) => {
                    Bson::Null
                }
                value => convert(value),
            })
            .collect();
        return Some(compared(path, operator, values.into()));
    }
    if let (Kind::Date, Value::String(text)) = (&kind, value) {
        parse_date(text)?;
    }
    let is_search = matches!(
        operator,
        Operator::Contains | Operator::Like | Operator::NotLike
    );
    if is_search && value.is_null() {
        return None;
    }
    match (operator, value) {
        (Operator::Contains, value) if is_many => {
            let values = match value {
                Value::Array(items) => items.clone(),
                value => vec![value.clone()],
            };
            if matches!(kind, Kind::Number) || matches!(field.kind, FieldKind::Select(_)) {
                let values = values.iter().map(convert).collect();
                return Some(one_of(path, operator, values));
            }
            let patterns = values
                .iter()
                .map(|value| doc! { path: { "$elemMatch": pattern(&to_text(value)) } });
            Some(doc! { "$or": patterns.collect::<Vec<_>>() })
        }
        (Operator::Contains, value) if has_text => Some(doc! { path: pattern(&to_text(value)) }),
        (Operator::Like | Operator::NotLike, value) if has_text => {
            Some(words(path, operator, &to_text(value)))
        }
        (_, Value::Array(items)) if is_many => {
            let items: Vec<Bson> = items.iter().map(convert).collect();
            Some(compared(path, operator, items.into()))
        }
        (operator, value) => Some(compared(path, operator, convert(value))),
    }
}

impl<'a> Access<'a> {
    pub fn fields(&self, model: &'a Model) -> Fields<'a> {
        let collection = self.config().collection(&model.slug);
        Fields {
            list: &model.fields,
            id: model.id,
            collection: collection.filter(|_| model.source == Source::Collection),
            is_shared: false,
        }
    }

    pub fn localized(&self, path: &str, locale: Option<&str>) -> String {
        let localization = self.config().localization.as_ref();
        let default = localization.map(|localization| localization.default_locale.as_str());
        match locale.or(default) {
            Some(locale) => path.replace("<locale>", locale),
            None => path.into(),
        }
    }

    pub fn join_path(&self, on: &str, related: &Model, locale: Option<&str>) -> Result<String> {
        let found = field_by_path(self.config(), &related.fields, on, false)
            .ok_or_else(|| Error::internal("Relationship field was not found"))?;
        Ok(self.localized(&found.localized_path, locale))
    }

    pub fn filter<'b>(
        &'b self,
        fields: Fields<'b>,
        locale: Option<&'b str>,
        filter: &'b Where,
    ) -> BoxFuture<'b, Result<Document>> {
        Box::pin(async move {
            let mut query = Document::new();
            for clause in &filter.0 {
                match clause {
                    Clause::And(filters) | Clause::Or(filters) => {
                        let mut conditions = Vec::new();
                        for filter in filters {
                            let condition = self.filter(fields, locale, filter).await?;
                            if !condition.is_empty() {
                                conditions.push(condition);
                            }
                        }
                        let key = match clause {
                            Clause::And(_) => "$and",
                            _ => "$or",
                        };
                        if !conditions.is_empty() {
                            add(&mut query, doc! { key: conditions });
                        }
                    }
                    Clause::Field(condition) => {
                        for (operator, value) in &condition.operators {
                            let search = Search {
                                access: self,
                                fields,
                                locale,
                                condition,
                                operator: *operator,
                                value,
                            };
                            if let Some(found) = search.build().await? {
                                add(&mut query, found);
                            }
                        }
                    }
                    Clause::Invalid(_) => {}
                }
            }
            Ok(query)
        })
    }

    async fn matching_ids(&self, model: &Model, filter: Document) -> Result<Vec<Bson>> {
        let options = mongodb::options::FindOptions::builder()
            .projection(doc! { "_id": 1 })
            .build();
        let found = self.find(model, filter, options).await?;
        let ids = found
            .into_iter()
            .filter_map(|mut found| found.remove("_id"));
        Ok(ids.collect())
    }
}

impl<'b> Search<'b> {
    fn refused(&self) -> Error {
        Error::query([format!("{}.{}", self.condition.path, self.operator)])
    }

    async fn build(&self) -> Result<Option<Document>> {
        let Self {
            access,
            fields,
            locale,
            operator,
            value,
            ..
        } = *self;
        let name = self.condition.path.replace("__", ".");
        if name == "id" || name == "_id" {
            if is_spatial(operator) {
                return Err(self.refused());
            }
            return Ok(Some(match operator {
                Operator::Exists => exists(None, fields.id.is_number(), "_id", value),
                operator => by_id("_id", fields.id, false, operator, value),
            }));
        }
        let paths = Paths {
            config: access.config(),
            id_type: IdType::Text,
            locale,
        };
        let start = PathStart {
            collection: fields.collection,
            fields: fields.list,
            parent_is_localized: false,
            show_hidden_fields: true,
            show_hidden_related_fields: true,
        };
        let paths = paths.resolve(start, &name)?;
        if fields.is_shared && paths.last().is_none_or(|path| path.is_invalid) {
            return Ok(Some(doc! { "_id": { "$in": [] } }));
        }
        let Some((target, parents)) = paths.split_last() else {
            return Ok(None);
        };
        let Some(field) = target.field.as_deref() else {
            let message = format!("The path \"{name}\" cannot be queried.");
            return Err(Error::internal(message));
        };
        if parents.is_empty() {
            return self.compare(field, &target.path).await;
        }
        let collection = |index: usize| match paths[index].collection {
            Some(collection) => access.storage.models.collection(&collection.slug),
            None => Err(Error::internal("Collection was not found.")),
        };
        let last = collection(parents.len())?;
        let is_missing = operator == Operator::Exists
            && matches!(target.path.as_str(), "id" | "_id")
            && !is_wanted(last.id.is_number(), value);
        let value = if is_missing {
            true.into()
        } else {
            value.clone()
        };
        let filter = Where(vec![Clause::Field(Condition {
            path: target.path.clone(),
            operators: vec![(operator, value)],
            related_access: self.condition.related_access.clone(),
        })]);
        let mut query = access.filter(access.fields(last), locale, &filter).await?;
        for (index, parent) in parents.iter().enumerate().rev() {
            let related = collection(index + 1)?;
            let field = parent.field.as_deref();
            let is_in = if is_missing && index == 0 {
                "$nin"
            } else {
                "$in"
            };
            query = match field.map(|field| &field.kind) {
                Some(FieldKind::Join(join)) => {
                    let on = access.join_path(&join.on, related, locale)?;
                    let ids = access.distinct(related, &on, query).await?;
                    doc! { "_id": { is_in: ids } }
                }
                _ => {
                    let ids = access.matching_ids(related, query).await?;
                    doc! { &parent.path: { is_in: ids } }
                }
            };
        }
        Ok(Some(query))
    }

    async fn compare(&self, field: &FlattenedField, path: &str) -> Result<Option<Document>> {
        let Self {
            operator, value, ..
        } = *self;
        let is_nested = is_nested_query(value);
        let relation = field.relation_to();
        if is_nested
            && let Operator::Contains | Operator::Equals | Operator::NotEquals = operator
            && let Some(Relation::One(slug)) = relation
            && field.has_many()
        {
            return self.related(slug, path).await.map(Some);
        }
        if is_nested
            && let Operator::Contains | Operator::NotEquals = operator
            && let FieldKind::Join(join) = &field.kind
            && let Relation::One(slug) = &join.collection
        {
            let related = self.access.storage.models.collection(slug)?;
            let on = self.access.join_path(&join.on, related, self.locale)?;
            let filter = Where::from(value.clone());
            let query = self
                .access
                .filter(self.access.fields(related), self.locale, &filter)
                .await?;
            let ids = self.access.distinct(related, &on, query).await?;
            let is_in = if operator == Operator::Contains {
                "$in"
            } else {
                "$nin"
            };
            return Ok(Some(doc! { "_id": { is_in: ids } }));
        }
        if is_nested && operator == Operator::All
            || is_spatial(operator) && !matches!(field.kind, FieldKind::Point(_))
        {
            return Err(self.refused());
        }
        let has_nested = is_nested
            || value
                .as_array()
                .is_some_and(|items| items.iter().any(is_nested_query));
        if has_nested && let Operator::Contains | Operator::Like | Operator::NotLike = operator {
            let message =
                format!("Invalid value for \"{operator}\" on path \"{path}\": expected a string.");
            return Err(Error::api(message, StatusCode::BAD_REQUEST));
        }
        if let Value::String(text) = value
            && let Some(days) = whole_days(self.access.config(), field, operator, text)
        {
            return Ok(Some(doc! { path: days }));
        }
        Ok(match (operator, relation) {
            (Operator::Exists, _) => {
                let is_number = matches!(field.kind, FieldKind::Number(_));
                Some(exists(Some(field), is_number, path, value))
            }
            (Operator::Near, _) => Some(near(path, value)),
            (Operator::Within | Operator::Intersects, _) => Some(match geometry(value) {
                Some(shape) => compared(path, operator, doc! { "$geometry": shape }.into()),
                None => one_of(path, operator, vec![]),
            }),
            (_, Some(relation)) => Some(self.by_relation(field, relation, path)),
            _ => by_value(field, path, operator, value),
        })
    }

    fn by_relation(&self, field: &FlattenedField, relation: &Relation, path: &str) -> Document {
        let models = &self.access.storage.models;
        let kind = |slug: &str| models.collection(slug).map(|model| model.id);
        let is_many = field.has_many();
        let null = Value::Null;
        let value = match self.value {
            Value::String(text) if text == "null" => &null,
            value => value,
        };
        if let Relation::One(slug) = relation {
            let kind = kind(slug).unwrap_or(IdKind::ObjectId);
            return by_id(path, kind, is_many, self.operator, value);
        }
        let path = self.with_locale(path);
        if path.ends_with(".relationTo") {
            let text = Field::from(text("relationTo"));
            return by_value(&text, &path, self.operator, value)
                .unwrap_or_else(|| compared(&path, self.operator, Bson::Null));
        }
        let kinds = relation.collections().iter();
        let kinds = kinds.filter_map(|slug| Some((slug.as_str(), kind(slug).ok()?)));
        let related = Polymorphic {
            kinds: kinds.collect(),
        };
        related.compare(&path, is_many, self.operator, value)
    }

    fn with_locale(&self, path: &str) -> String {
        let (own, part) = match path.rsplit_once('.') {
            Some((own, part @ ("relationTo" | "value"))) => (own, Some(part)),
            _ => (path, None),
        };
        let config = self.access.config();
        let found = field_by_path(config, self.fields.list, own, false);
        let (Some(found), Some(_)) = (found.filter(|found| found.has_localized), self.locale)
        else {
            return path.into();
        };
        let own = self.access.localized(&found.localized_path, self.locale);
        match part {
            Some(part) => format!("{own}.{part}"),
            None => own,
        }
    }

    async fn related(&self, slug: &str, path: &str) -> Result<Document> {
        let access = self.access;
        let related = access.storage.models.collection(slug)?;
        let own = path.rsplit('.').next();
        let own = own.filter(|own| access.locales().iter().any(|locale| locale == own));
        let locale = own.or(self.locale);
        let filter = Where::from(self.value.clone());
        let matching = access
            .filter(access.fields(related), locale, &filter)
            .await?;
        if self.operator != Operator::Equals {
            let ids = access.matching_ids(related, matching).await?;
            return Ok(one_of(path, self.operator, ids));
        }
        if matching.is_empty() {
            return Ok(one_of(path, Operator::NotIn, vec![]));
        }
        let allowed = match &self.condition.related_access {
            Some(readable) => {
                let readable = access
                    .filter(access.fields(related), locale, readable)
                    .await?;
                doc! { "$or": [matching, { "$nor": [readable] }] }
            }
            None => matching,
        };
        let ids = access.matching_ids(related, allowed).await?;
        Ok(doc! { path: { "$not": { "$elemMatch": { "$nin": ids } } } })
    }
}
