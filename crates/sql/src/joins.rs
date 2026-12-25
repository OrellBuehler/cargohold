use std::cell::Cell;

use cargohold_contracts::{
    Clause, Condition, Document, Error, Join as Query, Operator, Relation, Result, Sort, Value,
    Where, js_number, json,
};
use cargohold_query::{append_version, draft_sort};

use crate::{
    compare::{Target, list},
    layout::{Entity, JoinNode, NodeKind, Stored},
    query::{At, Builder, Filter, Limits, segments},
    schema::ColumnKind,
    sql::Sql,
    store::Store,
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct JoinPlace<'a> {
    pub entity: &'a Entity,
    pub alias: &'a str,
    pub path: &'a str,
    pub is_localized: bool,
    pub reads_versions: bool,
    pub reads_drafts: bool,
    pub locale: Option<&'a str>,
}

#[derive(Debug)]
pub(crate) struct JoinRead {
    pub documents: Sql,
    pub count: Option<Sql>,
    limit: i64,
    id_kinds: Vec<ColumnKind>,
    targets: Option<Vec<String>>,
    is_localized: bool,
}

struct Branch {
    filter: Filter,
    id: Sql,
    id_kind: ColumnKind,
}

impl Store {
    pub(crate) fn read_join(
        &self,
        join: &JoinNode,
        query: &Query,
        place: JoinPlace<'_>,
        aliases: &Cell<usize>,
    ) -> Result<JoinRead> {
        let limit = query.limit.unwrap_or(join.default_limit).max(0);
        let sort = query.sort.as_ref().filter(|sort| !sort.is_empty());
        let sort = sort.or(join.default_sort.as_ref());
        let everything = Where::default();
        let filter = query.filter.as_ref().unwrap_or(&everything);
        let limits = Limits {
            limit: (limit > 0).then_some(limit + 1),
            offset: (query.page.unwrap_or(1) - 1).max(0) * limit,
        };
        let branch = |slug: &str, sort: Option<&Sort>, is_shared: bool| {
            self.join_branch(slug, join, filter, sort, is_shared, place, aliases)
        };
        let (rows, all_rows, id_kinds, targets) = match &join.collection {
            Relation::One(slug) => {
                let Branch {
                    filter,
                    id,
                    id_kind,
                } = branch(slug, sort, false)?;
                let locale = filter.locale().filter(|_| place.is_localized);
                let mut value = Sql::default();
                value.array().append(id).push(", ");
                value.append(locale.clone().unwrap_or_else(|| "null".into()));
                value.push(") as value");
                let group = locale.as_ref();
                (
                    filter.ids(&value, group, &limits),
                    filter.ids(&value, group, &Limits::default()),
                    vec![id_kind],
                    None,
                )
            }
            Relation::Many(slugs) => {
                self.check_shared_paths(slugs, filter)?;
                let has_created_at = slugs.iter().any(|slug| {
                    let entity = self.collection(slug);
                    entity.is_ok_and(|entity| entity.has_field("createdAt"))
                });
                let default = Sort::from(if has_created_at { "-createdAt" } else { "id" });
                let sort = Sort(sort.unwrap_or(&default).0.iter().take(1).cloned().collect());
                let mut selects = Vec::with_capacity(slugs.len());
                let mut id_kinds = Vec::with_capacity(slugs.len());
                for (index, slug) in slugs.iter().enumerate() {
                    let Branch {
                        filter,
                        id,
                        id_kind,
                    } = branch(slug, Some(&sort), true)?;
                    let mut value = Sql::default();
                    value
                        .array()
                        .append(id.clone())
                        .push(&format!(", {index}) as value, "));
                    value.bind(Some(slug.clone())).either("::text", "");
                    value.push(" as target, ");
                    value.append(id).either("::text", "").push(" as id, ");
                    value.append(filter.sort_value()).push(" as sort");
                    let mut select = Sql::default();
                    select.either("(", "").append(filter.unordered_ids(&value));
                    select.either(")", "");
                    selects.push(select);
                    id_kinds.push(id_kind);
                }
                let union = Sql::joined(" union all ", selects);
                let descending = sort.keys().any(|key| key.descending);
                let mut rows = Sql::from("select value from (");
                rows.append(union.clone()).push(") joined order by sort");
                rows.push(if descending { " desc" } else { "" });
                rows.push(", target, length(id), id").append(limits.sql());
                (rows, union, id_kinds, Some(slugs.clone()))
            }
        };
        let mut documents = Sql::default();
        documents.rows().either("page.value", "json(page.value)");
        documents.push(") from (").append(rows).push(") page");
        documents.end_rows();
        let count = query.count.then(|| {
            let mut count = Sql::from("(select count(*) from (");
            count.append(all_rows).push(") page)");
            count
        });
        Ok(JoinRead {
            documents,
            count,
            limit,
            id_kinds,
            targets,
            is_localized: place.is_localized,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn join_branch(
        &self,
        slug: &str,
        join: &JoinNode,
        filter: &Where,
        sort: Option<&Sort>,
        is_shared: bool,
        place: JoinPlace<'_>,
        aliases: &Cell<usize>,
    ) -> Result<Branch> {
        let reads_drafts = (place.reads_versions || place.reads_drafts) && self.has_drafts(slug);
        let entity = if reads_drafts {
            self.collection_versions(slug)?
        } else {
            self.collection(slug)?
        };
        let mut builder = Builder::new(self, aliases);
        if is_shared {
            builder.share(slug);
        }
        let alias = builder.alias();
        let at = At::new(entity, &alias, place.locale);
        let on = if reads_drafts {
            format!("version.{}", join.on)
        } else {
            join.on.clone()
        };
        let unsupported = || {
            Error::internal(format!(
                "The join {} cannot follow {on} of {slug}.",
                place.path
            ))
        };
        let (target, _) = builder.resolve(&at, &segments(&on), &Value::Null)?;
        let mut condition = match target {
            Target::Column { column, .. } => column,
            Target::Related(targets) => {
                let own = targets
                    .into_iter()
                    .find(|(target, ..)| *target == place.entity.slug);
                own.ok_or_else(unsupported)?.1
            }
            Target::RelationTo(_) => return Err(unsupported()),
        };
        condition.push(" = ").push(place.alias);
        condition.push(if place.reads_versions {
            ".\"parent_id\""
        } else {
            ".\"id\""
        });
        let own_filter = if reads_drafts {
            builder.filter(&at, &append_version(filter.clone()))?
        } else {
            builder.filter(&at, filter)?
        };
        let version_sort = reads_drafts.then(|| draft_sort(sort));
        let order = builder.order(&at, version_sort.as_ref().or(sort));
        let mut filter = builder.finish(&at, own_filter, order);
        filter.and(condition);
        let mut id = Sql::default();
        id.push(&alias);
        let id_key = if reads_drafts {
            id.push(".\"parent_id\"");
            let mut latest = Sql::default();
            latest.push(&alias).push(".\"latest\"");
            filter.and(latest);
            "parentID"
        } else {
            id.push(".\"id\"");
            "id"
        };
        let table = self.schema.table(&entity.rows.table);
        let column = table.and_then(|table| {
            let columns = &table.columns;
            columns.get(id_key).or_else(|| columns.get("parent"))
        });
        Ok(Branch {
            filter,
            id,
            id_kind: column.map_or(ColumnKind::Varchar, |column| column.kind.clone()),
        })
    }

    fn check_shared_paths(&self, slugs: &[String], filter: &Where) -> Result<()> {
        let mut conditions = Vec::new();
        collect_conditions(filter, &mut conditions);
        for condition in &conditions {
            let path = condition.path.as_str();
            let entities = slugs.iter().map(|slug| self.collection(slug));
            let entities = entities.collect::<Result<Vec<_>>>()?;
            let mut shapes = Vec::new();
            for shape in entities
                .iter()
                .filter_map(|entity| self.shape(entity, path))
            {
                if !shapes.contains(&shape) {
                    shapes.push(shape);
                }
            }
            let column = path.replace('.', "_");
            let is_ambiguous = conditions
                .iter()
                .any(|other| other.path != path && other.path.replace('.', "_") == column);
            let is_supported = matches!(&shapes[..], [shape] if shape != &Shape::Unsupported);
            for (operator, value) in &condition.operators {
                let is_operator_supported = match (&shapes[..], operator) {
                    (_, Operator::In | Operator::NotIn) if list(value).is_none() => false,
                    ([Shape::Choices], operator) => matches!(
                        operator,
                        Operator::Contains
                            | Operator::Equals
                            | Operator::Exists
                            | Operator::In
                            | Operator::Like
                    ),
                    (_, operator) => !matches!(
                        operator,
                        Operator::All | Operator::Intersects | Operator::Near | Operator::Within
                    ),
                };
                if is_ambiguous || !is_supported || !is_operator_supported {
                    return Err(Error::query([format!("{path}.{operator}")]));
                }
            }
        }
        Ok(())
    }

    fn shape(&self, entity: &Entity, path: &str) -> Option<Shape> {
        match path {
            "relationTo" => return Some(Shape::Value("text".into())),
            "id" => {
                let kind = entity.rows.id_kind(&self.schema)?;
                return Some(Shape::Value(kind.type_name()));
            }
            _ => {}
        }
        let mut nodes = &entity.rows.fields;
        let mut is_localized = false;
        let mut segments = path.split('.').peekable();
        while let Some(name) = segments.next() {
            let node = nodes.iter().find(|node| node.name == name)?;
            is_localized |= node.is_localized;
            let is_last = segments.peek().is_none();
            match &node.kind {
                NodeKind::Group(fields) if !is_last => nodes = fields,
                NodeKind::Choices(_) if is_last && !is_localized => return Some(Shape::Choices),
                NodeKind::Column(column) if is_last => {
                    let kind = &column.column.kind;
                    return Some(Shape::Value(match (&column.stored, kind) {
                        (Stored::Related(_), kind) => format!("relationship {}", kind.type_name()),
                        (_, ColumnKind::Enum { options, .. }) => options.join(","),
                        (_, kind) => kind.type_name(),
                    }));
                }
                _ => return Some(Shape::Unsupported),
            }
        }
        None
    }
}

#[derive(PartialEq)]
enum Shape {
    Choices,
    Unsupported,
    Value(String),
}

fn collect_conditions<'a>(filter: &'a Where, conditions: &mut Vec<&'a Condition>) {
    for clause in &filter.0 {
        match clause {
            Clause::And(filters) | Clause::Or(filters) => {
                for filter in filters {
                    collect_conditions(filter, conditions);
                }
            }
            Clause::Field(condition) => conditions.push(condition),
            Clause::Invalid(_) => {}
        }
    }
}

impl JoinRead {
    pub fn value(&self, documents: Value, count: Option<Value>, locales: &[String]) -> Value {
        let rows = match documents {
            Value::Array(rows) => rows,
            _ => Vec::new(),
        };
        let mut rows = rows.into_iter().filter_map(|row| match row {
            Value::Array(mut row) if row.len() == 2 => Some((row.remove(0), row.remove(0))),
            _ => None,
        });
        let limit = match self.limit {
            0 => usize::MAX,
            limit => limit as usize,
        };
        let id = |value: Value, target: usize| match self.id_kinds.get(target) {
            Some(ColumnKind::Numeric) => match value.as_f64() {
                Some(number) => js_number(number),
                None => value,
            },
            _ => value,
        };
        let result = |mut docs: Vec<Value>| {
            let has_next_page = docs.len() > limit;
            docs.truncate(limit);
            let mut result = Document::new();
            result.insert("docs".into(), docs.into());
            result.insert("hasNextPage".into(), has_next_page.into());
            result
        };
        let mut value = if self.is_localized {
            let mut docs: Document = locales
                .iter()
                .map(|locale| (locale.clone(), json!([])))
                .collect();
            for (value, locale) in rows {
                if let Some(Value::Array(docs)) =
                    locale.as_str().and_then(|code| docs.get_mut(code))
                {
                    docs.push(id(value, 0));
                }
            }
            let docs = docs.into_iter().map(|(locale, docs)| match docs {
                Value::Array(docs) => (locale, result(docs).into()),
                other => (locale, other),
            });
            docs.collect()
        } else {
            let docs = rows.by_ref().map(|(value, target)| match &self.targets {
                Some(targets) => {
                    let index = target.as_u64().unwrap_or_default() as usize;
                    json!({ "relationTo": targets.get(index), "value": id(value, index) })
                }
                None => json!({ "id": id(value, 0) }),
            });
            result(docs.collect())
        };
        if let Some(count) = count {
            value.insert("totalDocs".into(), count);
        }
        value.into()
    }
}
