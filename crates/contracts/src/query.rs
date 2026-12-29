use std::{fmt, str::FromStr};

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Document, Value};

macro_rules! operators {
    ($($variant:ident $method:ident $name:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Operator {
            $($variant,)+
        }

        impl Operator {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }

        impl FieldPath {
            $(
                pub fn $method(self, value: impl Into<Value>) -> Where {
                    self.is(Operator::$variant, value)
                }
            )+
        }
    };
}

operators! {
    Equals equals "equals",
    Contains contains "contains",
    NotEquals not_equals "not_equals",
    In is_in "in",
    All all "all",
    NotIn not_in "not_in",
    Exists exists "exists",
    GreaterThan greater_than "greater_than",
    GreaterThanEqual greater_than_equal "greater_than_equal",
    LessThan less_than "less_than",
    LessThanEqual less_than_equal "less_than_equal",
    Like like "like",
    NotLike not_like "not_like",
    Within within "within",
    Intersects intersects "intersects",
    Near near "near",
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownOperator;

impl FromStr for Operator {
    type Err = UnknownOperator;

    fn from_str(name: &str) -> Result<Self, UnknownOperator> {
        Self::ALL
            .iter()
            .copied()
            .find(|operator| operator.as_str() == name)
            .ok_or(UnknownOperator)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Where(pub Vec<Clause>);

#[derive(Clone, Debug, PartialEq)]
pub enum Clause {
    And(Vec<Where>),
    Or(Vec<Where>),
    Field(Condition),
    Invalid(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub path: String,
    pub operators: Vec<(Operator, Value)>,
    pub related_access: Option<Where>,
}

impl Condition {
    pub fn new(path: impl Into<String>, operators: Vec<(Operator, Value)>) -> Self {
        Self {
            path: path.into(),
            operators,
            related_access: None,
        }
    }
}

pub struct FieldPath(String);

pub fn field(path: impl Into<String>) -> FieldPath {
    FieldPath(path.into())
}

impl FieldPath {
    pub fn is(self, operator: Operator, value: impl Into<Value>) -> Where {
        let operators = vec![(operator, value.into())];
        Where(vec![Clause::Field(Condition::new(self.0, operators))])
    }
}

impl Where {
    pub fn all_of(filters: impl IntoIterator<Item = Self>) -> Self {
        Self(vec![Clause::And(filters.into_iter().collect())])
    }

    pub fn any_of(filters: impl IntoIterator<Item = Self>) -> Self {
        Self(vec![Clause::Or(filters.into_iter().collect())])
    }

    pub fn and(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self::all_of([self, other])
    }

    pub fn or(self, other: Self) -> Self {
        Self::any_of([self, other])
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<Value> for Where {
    fn from(value: Value) -> Self {
        match value {
            Value::Object(object) => object.into(),
            Value::Array(items) => {
                let items = items.into_iter().enumerate();
                let object: Document = items
                    .map(|(index, item)| (index.to_string(), item))
                    .collect();
                object.into()
            }
            _ => Self::default(),
        }
    }
}

impl From<Document> for Where {
    fn from(object: Document) -> Self {
        let mut clauses = Vec::with_capacity(object.len());
        for (path, constraint) in object {
            let group = path.to_ascii_lowercase();
            match constraint {
                Value::Array(filters) if group == "and" => {
                    clauses.push(Clause::And(filters.into_iter().map(Self::from).collect()));
                }
                Value::Array(filters) if group == "or" => {
                    clauses.push(Clause::Or(filters.into_iter().map(Self::from).collect()));
                }
                Value::Array(_) => clauses.push(Clause::Invalid(path)),
                Value::String(text) if text.is_empty() => clauses.push(Clause::Invalid(path)),
                Value::String(text) => clauses.extend(
                    (0..text.encode_utf16().count())
                        .map(|index| Clause::Invalid(format!("{path}.{index}"))),
                ),
                Value::Object(constraint) => {
                    let mut operators = Vec::with_capacity(constraint.len());
                    for (name, value) in constraint {
                        match name.parse() {
                            Ok(operator) => operators.push((operator, value)),
                            Err(_) => clauses.push(Clause::Invalid(format!("{path}.{name}"))),
                        }
                    }
                    clauses.push(Clause::Field(Condition::new(path, operators)));
                }
                Value::Null | Value::Bool(_) | Value::Number(_) => {}
            }
        }
        Self(clauses)
    }
}

impl From<Where> for Value {
    fn from(filter: Where) -> Self {
        let mut object = Document::new();
        let mut repeated = Vec::new();
        for clause in filter.0 {
            let (path, value): (String, Self) = match clause {
                Clause::And(filters) => ("and".into(), filters.into_iter().collect()),
                Clause::Or(filters) => ("or".into(), filters.into_iter().collect()),
                Clause::Field(condition) => (
                    condition.path,
                    condition
                        .operators
                        .into_iter()
                        .map(|(operator, value)| (operator.to_string(), value))
                        .collect(),
                ),
                Clause::Invalid(path) => (path, Self::from("")),
            };
            if object.contains_key(&path) {
                repeated.push(Self::Object(Document::from_iter([(path, value)])));
            } else {
                object.insert(path, value);
            }
        }
        if repeated.is_empty() {
            return Self::Object(object);
        }
        repeated.insert(0, Self::Object(object));
        Self::Object(Document::from_iter([("and".into(), repeated.into())]))
    }
}

impl Serialize for Where {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Value::from(self.clone()).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Where {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(Self::from)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Sort(pub Vec<String>);

impl Sort {
    pub fn keys(&self) -> impl Iterator<Item = SortKey<'_>> {
        self.0.iter().map(|key| match key.strip_prefix('-') {
            Some(path) => SortKey {
                path,
                descending: true,
            },
            None => SortKey {
                path: key,
                descending: false,
            },
        })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortKey<'a> {
    pub path: &'a str,
    pub descending: bool,
}

impl From<&str> for Sort {
    fn from(sort: &str) -> Self {
        Self(
            sort.split(',')
                .map(|key| key.trim().to_string())
                .filter(|key| !key.is_empty())
                .collect(),
        )
    }
}

impl<const N: usize> From<[&str; N]> for Sort {
    fn from(keys: [&str; N]) -> Self {
        Self(keys.map(str::to_string).into())
    }
}

impl From<Vec<String>> for Sort {
    fn from(keys: Vec<String>) -> Self {
        Self(keys)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl<'de> Deserialize<'de> for Sort {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match OneOrMany::deserialize(deserializer)? {
            OneOrMany::One(sort) => sort.as_str().into(),
            OneOrMany::Many(keys) => Self(keys),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    Include,
    Exclude,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Select(pub Document);

impl Select {
    pub fn include<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        Self::from_paths(paths, true)
    }

    pub fn exclude<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        Self::from_paths(paths, false)
    }

    fn from_paths<'a>(paths: impl IntoIterator<Item = &'a str>, selected: bool) -> Self {
        let mut root = Document::new();
        for path in paths {
            let (parents, name) = path.rsplit_once('.').unwrap_or(("", path));
            let mut level = &mut root;
            for parent in parents.split('.').filter(|parent| !parent.is_empty()) {
                let child = level.entry(parent).or_insert(Value::Null);
                if !child.is_object() {
                    *child = Value::Object(Document::new());
                }
                let Value::Object(object) = child else {
                    unreachable!()
                };
                level = object;
            }
            level.insert(name.into(), selected.into());
        }
        Self(root)
    }

    pub fn mode(&self) -> SelectMode {
        fn find(level: &Document) -> SelectMode {
            for value in level.values() {
                match value {
                    Value::Bool(false) => return SelectMode::Exclude,
                    Value::Object(child) => return find(child),
                    _ => {}
                }
            }
            SelectMode::Include
        }
        find(&self.0)
    }

    pub fn child(&self, key: &str) -> Option<Self> {
        self.0.get(key)?.as_object().cloned().map(Self)
    }
}

impl From<Document> for Select {
    fn from(select: Document) -> Self {
        Self(select)
    }
}

pub type Populate = IndexMap<String, Select>;

#[derive(Clone, Debug, PartialEq)]
pub enum Joins {
    Disabled,
    Paths(IndexMap<String, Option<Join>>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Join {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub count: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<Sort>,
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub filter: Option<Where>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum FalseOr<T> {
    False(bool),
    Value(T),
}

impl Serialize for Joins {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Disabled => serializer.serialize_bool(false),
            Self::Paths(paths) => {
                serializer.collect_map(paths.iter().map(|(path, join)| match join {
                    None => (path, FalseOr::False(false)),
                    Some(join) => (path, FalseOr::Value(join)),
                }))
            }
        }
    }
}

impl<'de> Deserialize<'de> for Joins {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        type Paths = IndexMap<String, FalseOr<Join>>;
        Ok(match FalseOr::<Paths>::deserialize(deserializer)? {
            FalseOr::False(false) => Self::Disabled,
            FalseOr::False(true) => Self::Paths(IndexMap::new()),
            FalseOr::Value(paths) => Self::Paths(
                paths
                    .into_iter()
                    .map(|(path, join)| match join {
                        FalseOr::False(false) => (path, None),
                        FalseOr::False(true) => (path, Some(Join::default())),
                        FalseOr::Value(join) => (path, Some(join)),
                    })
                    .collect(),
            ),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Locale {
    All,
    Code(String),
}

impl Locale {
    pub fn as_str(&self) -> &str {
        match self {
            Self::All => "all",
            Self::Code(code) => code,
        }
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            Self::All => None,
            Self::Code(code) => Some(code),
        }
    }
}

impl From<&str> for Locale {
    fn from(locale: &str) -> Self {
        match locale {
            "all" | "*" => Self::All,
            code => Self::Code(code.into()),
        }
    }
}

impl Serialize for Locale {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Locale {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|locale| locale.as_str().into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Locales(pub Vec<Locale>);

impl From<Locale> for Locales {
    fn from(locale: Locale) -> Self {
        Self(vec![locale])
    }
}

impl From<&str> for Locales {
    fn from(locale: &str) -> Self {
        Locale::from(locale).into()
    }
}

impl<const N: usize> From<[&str; N]> for Locales {
    fn from(locales: [&str; N]) -> Self {
        Self(locales.map(Locale::from).into())
    }
}

impl<'de> Deserialize<'de> for Locales {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match OneOrMany::deserialize(deserializer)? {
            OneOrMany::One(locale) => locale.as_str().into(),
            OneOrMany::Many(locales) => Self(
                locales
                    .iter()
                    .map(|locale| locale.as_str().into())
                    .collect(),
            ),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FallbackLocale {
    Disabled,
    Codes(Vec<String>),
}

impl FallbackLocale {
    pub fn codes(&self) -> &[String] {
        match self {
            Self::Disabled => &[],
            Self::Codes(codes) => codes,
        }
    }
}

impl From<&str> for FallbackLocale {
    fn from(locale: &str) -> Self {
        match locale {
            "false" | "none" | "null" | "" => Self::Disabled,
            code => Self::Codes(vec![code.into()]),
        }
    }
}

impl Serialize for FallbackLocale {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Disabled => serializer.serialize_bool(false),
            Self::Codes(codes) => match codes.as_slice() {
                [code] => serializer.serialize_str(code),
                codes => codes.serialize(serializer),
            },
        }
    }
}

impl<'de> Deserialize<'de> for FallbackLocale {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match FalseOr::<OneOrMany>::deserialize(deserializer)? {
            FalseOr::False(_) => Self::Disabled,
            FalseOr::Value(OneOrMany::One(code)) => code.as_str().into(),
            FalseOr::Value(OneOrMany::Many(codes)) => Self::Codes(codes),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T = Document> {
    pub docs: Vec<T>,
    #[serde(flatten)]
    pub info: PageInfo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DistinctPage {
    #[serde(flatten)]
    pub info: PageInfo,
    pub values: Vec<Document>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PageInfo {
    pub has_next_page: bool,
    pub has_prev_page: bool,
    pub limit: i64,
    pub next_page: Option<i64>,
    pub page: i64,
    pub paging_counter: i64,
    pub prev_page: Option<i64>,
    pub total_docs: i64,
    pub total_pages: i64,
}

impl PageInfo {
    pub fn new(total_docs: i64, limit: i64, page: i64) -> Self {
        if total_docs == 0 {
            return Self::unpaged(0, limit, page);
        }
        let total_pages = if limit > 0 {
            (total_docs + limit - 1) / limit
        } else {
            1
        };
        Self {
            has_next_page: total_pages > page,
            has_prev_page: page > 1,
            limit,
            next_page: (total_pages > page).then_some(page + 1),
            page,
            paging_counter: (page - 1) * limit + 1,
            prev_page: (page > 1).then_some(page - 1),
            total_docs,
            total_pages,
        }
    }

    pub fn unpaged(total_docs: i64, limit: i64, page: i64) -> Self {
        Self {
            has_next_page: false,
            has_prev_page: false,
            limit,
            next_page: None,
            page,
            paging_counter: 1,
            prev_page: None,
            total_docs,
            total_pages: 1,
        }
    }

    pub fn empty(limit: i64) -> Self {
        Self {
            paging_counter: 0,
            total_pages: 0,
            ..Self::unpaged(0, limit, 1)
        }
    }
}

impl<T> Page<T> {
    pub fn map<U>(self, convert: impl FnMut(T) -> U) -> Page<U> {
        Page {
            docs: self.docs.into_iter().map(convert).collect(),
            info: self.info,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{from_value, json, to_value};

    use super::*;

    #[test]
    fn where_keeps_payloads_shape_and_order() {
        let filter = json!({
            "title": { "equals": "a", "exists": true },
            "or": [{ "count": { "greater_than": 3 } }, { "and": [{ "tags.name": { "in": ["x"] } }] }],
        });
        let parsed: Where = from_value(filter.clone()).unwrap();
        assert_eq!(to_value(&parsed).unwrap(), filter);
        assert_eq!(Value::from(parsed), filter);
    }

    #[test]
    fn where_keeps_invalid_parts() {
        let invalid = |filter: Value| -> Vec<String> {
            let clauses = Where::from(filter).0.into_iter();
            clauses
                .filter_map(|clause| match clause {
                    Clause::Invalid(path) => Some(path),
                    _ => None,
                })
                .collect()
        };
        let filter = json!({ "a": { "nope": 1, "like": "x" }, "b": [1], "c": "xy", "d": "" });
        assert_eq!(invalid(filter), ["a.nope", "b", "c.0", "c.1", "d"]);
        assert_eq!(invalid(json!(["x"])), ["0.0"]);
        let filter = Where::from(json!({ "a": { "nope": 1 }, "b": { "equals": 2 } }));
        assert_eq!(invalid(filter.into()), ["a.nope"]);
    }

    #[test]
    fn where_builder() {
        let filter = field("tags")
            .contains(field("name").equals("x"))
            .and(field("count").is_in([1, 2]));
        assert_eq!(
            to_value(filter).unwrap(),
            json!({ "and": [
                { "tags": { "contains": { "name": { "equals": "x" } } } },
                { "count": { "in": [1, 2] } },
            ] })
        );
    }

    #[test]
    fn where_keeps_repeated_paths() {
        let any = |name: &str| Clause::Or(vec![field(name).exists(true)]);
        let mut filter = field("title").equals("a");
        filter.0.extend(field("title").not_equals("b").0);
        filter.0.extend([any("x"), any("y")]);
        assert_eq!(
            to_value(filter).unwrap(),
            json!({ "and": [
                { "title": { "equals": "a" }, "or": [{ "x": { "exists": true } }] },
                { "title": { "not_equals": "b" } },
                { "or": [{ "y": { "exists": true } }] },
            ] })
        );
    }

    #[test]
    fn select_modes() {
        let include = Select::include(["title", "group.text"]);
        assert_eq!(
            to_value(&include).unwrap(),
            json!({ "title": true, "group": { "text": true } })
        );
        assert_eq!(include.mode(), SelectMode::Include);
        assert_eq!(Select::exclude(["a.b"]).mode(), SelectMode::Exclude);
    }

    #[test]
    fn joins_and_locales_parse() {
        let joins = json!({ "posts": false, "tags": { "limit": 2, "sort": ["-title"] } });
        assert_eq!(
            to_value(from_value::<Joins>(joins.clone()).unwrap()).unwrap(),
            joins
        );
        assert_eq!(from_value::<Joins>(json!(false)).unwrap(), Joins::Disabled);
        assert_eq!(from_value::<Locale>(json!("*")).unwrap(), Locale::All);
        assert_eq!(
            from_value::<Locales>(json!(["en", "de"])).unwrap(),
            Locales::from(["en", "de"])
        );
        assert_eq!(
            from_value::<Locales>(json!("all")).unwrap(),
            Locale::All.into()
        );
        assert_eq!(
            from_value::<FallbackLocale>(json!("none")).unwrap(),
            FallbackLocale::Disabled
        );
        assert_eq!(
            from_value::<Sort>(json!("a,-b")).unwrap(),
            Sort::from(["a", "-b"])
        );
    }

    #[test]
    fn page_numbers() {
        let info = PageInfo::new(25, 10, 2);
        assert_eq!(
            (info.total_pages, info.next_page, info.paging_counter),
            (3, Some(3), 11)
        );
    }
}
