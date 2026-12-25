use cargohold_contracts::{
    BoxFuture, Clause, Condition, Document, Field, FieldKind, FindDistinct, Node, Operator, Page,
    Populate, Relation, Req, Result, Select, Sort, Value, json,
};
use cargohold_fields::js::{is_truthy, to_text};
use cargohold_hooks::join_all;

use super::{Rows, number};
use crate::{
    component::Props,
    table::{self, custom_cells},
};

pub(super) struct Groups {
    pub(super) data: Value,
    pub(super) docs: Vec<Document>,
    pub(super) parts: Props,
}

fn field_of<'a>(fields: &'a [Field], name: &str) -> Option<&'a Field> {
    fields.iter().find_map(|field| {
        let is_same = field.name() == Some(name) && field.affects_data();
        is_same
            .then_some(field)
            .or_else(|| field_of(field.fields(), name))
    })
}

fn relation(field: Option<&Field>) -> Option<&Relation> {
    match &field?.kind {
        FieldKind::Relationship(kind) => Some(&kind.relation_to),
        _ => None,
    }
}

fn title_of<'a>(req: &'a Req, slug: &str) -> &'a str {
    let collection = req.cms.config.collection(slug);
    let title = collection.and_then(|collection| collection.admin.use_as_title.as_deref());
    title.unwrap_or("id")
}

fn populated(value: &Value) -> Option<(Option<&str>, &Value)> {
    let relation_to = value.get("relationTo").and_then(Value::as_str);
    match value.get("value") {
        Some(related) if relation_to.is_some() => Some((relation_to, related)),
        _ => value.get("id").map(|_| (None, value)),
    }
}

fn searched(value: &Value) -> Value {
    let id = |related: &Value| to_text(related.get("id").unwrap_or(related));
    match populated(value) {
        Some((Some(slug), related)) => json!({ "relationTo": slug, "value": id(related) }),
        Some((None, related)) => id(related).into(),
        None => value.clone(),
    }
}

fn key(value: &Value) -> String {
    match populated(value) {
        Some((Some(slug), related)) => format!("{slug}:{}", to_text(related)),
        _ => to_text(value),
    }
}

fn heading(req: &Req, relation: &Relation, value: &Value) -> Option<String> {
    let (slug, related) = populated(value)?;
    let slug = slug.or_else(|| relation.collections().first().map(String::as_str))?;
    let title = related.get(title_of(req, slug));
    title.filter(|title| is_truthy(Some(title))).map(to_text)
}

pub(super) async fn find(
    rows: &Rows<'_>,
    group_by: &str,
    by_group: Option<&Value>,
) -> Result<Groups> {
    let req = rows.req;
    let collection = rows.collection;
    let path = group_by.strip_prefix('-').unwrap_or(group_by);
    let field = field_of(&collection.fields, path);
    let relation = relation(field);
    let mut distinct = FindDistinct::new(collection.slug.as_str(), path)
        .depth(1)
        .sort(Sort::from(group_by))
        .trash(rows.is_trash)
        .filter(rows.filter.clone());
    distinct.limit = Some(rows.limit).filter(|limit| *limit != 0);
    distinct.page = Some(rows.page).filter(|page| *page != 0);
    distinct.populate = relation.map(|relation| -> Populate {
        let slugs = relation.collections().iter();
        slugs
            .map(|slug| (slug.clone(), Select::include([title_of(req, slug)])))
            .collect()
    });
    let read = &req.cms.operations.read;
    let distinct = read.find_distinct(req.clone(), distinct).await?;

    let groups = distinct.values.iter().map(|value| {
        Box::pin(async move {
            let value = value.get(path).unwrap_or(&Value::Null);
            let searched = searched(value);
            let settings = by_group.and_then(|groups| groups.get(to_text(&searched)));
            let setting = |name: &str| number(settings.and_then(|own| own.get(name)));
            let mut filter = rows.filter.clone();
            let is_same = vec![(Operator::Equals, searched.clone())];
            filter.0.push(Clause::Field(Condition::new(path, is_same)));
            let page = rows.find(filter, setting("limit"), setting("page")).await?;
            if page.docs.is_empty() {
                return Ok(None);
            }
            let mut group = Props::from([
                ("value".into(), key(&searched).into()),
                ("data".into(), json!(page).into()),
            ]);
            let cells = custom_cells(&rows.table(&page.docs)).await?;
            if !cells.is_empty() {
                group.insert("customCells".into(), Node::object(cells));
            }
            if let Some(heading) = relation.and_then(|relation| heading(req, relation, value)) {
                group.insert("heading".into(), heading.into());
            }
            Ok(Some((page.docs, Node::object(group))))
        }) as BoxFuture<'_, Result<Option<(Vec<Document>, Node)>>>
    });
    let mut docs = Vec::new();
    let mut nodes = Vec::new();
    for (own, node) in join_all(groups).await?.into_iter().flatten() {
        docs.extend(own);
        nodes.push(node);
    }
    let data = Page {
        docs: vec![Document::new(); distinct.values.len()],
        info: distinct.info,
    };
    let mut parts = table::props(table::table(rows.table(&docs)).await?);
    parts.shift_remove("customCells");
    parts.insert("groups".into(), nodes.into_iter().collect());
    Ok(Groups {
        data: json!(data),
        docs,
        parts,
    })
}
