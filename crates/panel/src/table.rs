use cargohold_contracts::{
    ColumnPreference, Component, DocUrlArgs, Document, Element, Field, FieldKind, Id, Node, Req,
    Result, SanitizedCollection, Table, Value, json,
};
use indexmap::IndexMap;

use crate::{
    columns::{Allowed, Column, cell, columns, editor},
    component::{self, Props},
    form_state::is_hidden_or_disabled,
    url,
};

const INSTRUCTIONS_CELL: &str = "@cargohold/panel#LLMInstructionsCell";

pub(crate) struct Links<'a> {
    pub(crate) req: &'a Req,
    pub(crate) collection: &'a SanitizedCollection,
    pub(crate) hierarchy_parent: Option<&'a str>,
    pub(crate) view_type: Option<&'a str>,
}

impl Links<'_> {
    fn default_url(&self, id: &Id) -> String {
        let config = &self.req.cms.config;
        let slug = &self.collection.slug;
        if let Some(parent) = self.hierarchy_parent {
            let query = Document::from_iter([
                (parent.to_owned(), json!(id)),
                ("view".into(), "hierarchy".into()),
            ]);
            let query = url::query_string(&query);
            return url::admin(config, &format!("/collections/{slug}{query}"));
        }
        let trash = match self.view_type {
            Some("trash") => "/trash",
            _ => "",
        };
        let id = url::encode(&id.to_string());
        url::admin(config, &format!("/collections/{slug}{trash}/{id}"))
    }

    async fn url(&self, doc: &Document, id: &Id) -> Result<Option<String>> {
        let default_url = self.default_url(id);
        let Some(format) = &self.collection.admin.format_doc_url else {
            return Ok(Some(default_url));
        };
        let args = DocUrlArgs {
            req: self.req.clone(),
            doc: doc.clone(),
            collection_slug: self.collection.slug.clone(),
            default_url,
            view_type: self.view_type.map(str::to_owned),
        };
        format.call(args).await
    }

    pub(crate) async fn custom(
        &self,
        docs: &[Document],
    ) -> Result<Option<IndexMap<String, Option<String>>>> {
        if self.collection.admin.format_doc_url.is_none() {
            return Ok(None);
        }
        let mut urls = IndexMap::new();
        for doc in docs {
            if let Some(id) = doc.get("id").and_then(Id::from_value) {
                urls.insert(id.to_string(), self.url(doc, &id).await?);
            }
        }
        Ok(Some(urls))
    }
}

fn value_at<'a>(doc: &'a Document, accessor: &str) -> Option<&'a Value> {
    let (first, rest) = match accessor.split_once('.') {
        Some((first, rest)) => (first, Some(rest)),
        None => (accessor, None),
    };
    let value = doc.get(first)?;
    match rest {
        Some(rest) => value_at(value.as_object()?, rest),
        None => Some(value),
    }
}

fn is_active(columns: &[ColumnPreference], accessor: &str) -> bool {
    let mut columns = columns.iter();
    columns
        .find(|column| column.accessor == accessor)
        .is_some_and(|column| column.active)
}

fn is_linked(shown: &[Column<'_>], preferred: &[ColumnPreference], accessor: &str) -> bool {
    let first = preferred.iter().find(|column| {
        let is_known =
            column.accessor == "id" || shown.iter().any(|shown| shown.accessor == column.accessor);
        column.active && is_known
    });
    first.is_some_and(|first| first.accessor == accessor)
}

async fn instructions(
    links: &Links<'_>,
    column: &Column<'_>,
    is_linked: bool,
    docs: &[Document],
) -> Result<Node> {
    let mut cells = Vec::new();
    for doc in docs {
        let value = value_at(doc, &column.accessor);
        let text = match (value, &column.field.kind) {
            (Some(Value::String(text)), _) => text.clone(),
            (Some(value), FieldKind::RichText(kind)) if !value.is_null() => kind
                .editor
                .as_ref()
                .and_then(|editor| editor.write_markdown(value).ok())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let id = doc.get("id").and_then(Id::from_value);
        let href = match &id {
            Some(id) if is_linked => links.url(doc, id).await?,
            _ => None,
        };
        let mut cell = Element::new(INSTRUCTIONS_CELL).prop("text", text);
        if let Some(href) = href {
            cell = cell.prop("href", href);
        }
        cells.push(Node::from(cell));
    }
    Ok(cells.into_iter().collect())
}

pub(crate) struct TableArgs<'a> {
    pub(crate) fields: &'a [Field],
    pub(crate) allowed: Allowed<'a>,
    pub(crate) columns: &'a [ColumnPreference],
    pub(crate) docs: &'a [Document],
    pub(crate) links: Option<Links<'a>>,
}

pub(crate) async fn custom_cells(args: &TableArgs<'_>) -> Result<IndexMap<String, Node>> {
    let shown = columns(args.fields, Some(args.allowed));
    let mut cells = IndexMap::new();
    for column in &shown {
        let Some(own) = cell(column.field).filter(|_| !is_hidden_or_disabled(column.field)) else {
            continue;
        };
        let is_group = matches!(column.field.kind, FieldKind::Group(_));
        let is_active = is_active(args.columns, &column.accessor);
        let node = match &args.links {
            _ if !is_active && is_group => Node::from(json!([])),
            _ if !is_active => continue,
            Some(links) if component::name(&own).as_deref() == Some(INSTRUCTIONS_CELL) => {
                let is_linked = is_linked(&shown, args.columns, &column.accessor);
                instructions(links, column, is_linked, args.docs).await?
            }
            _ => {
                let editor = editor(column.field).filter(|editor| editor.cell != own);
                let standard = editor.map(|editor| component::node(&editor.cell, &Props::new()));
                component::node_or(&own, &Props::new(), standard.unwrap_or_default())
            }
        };
        cells.insert(column.accessor.clone(), node);
    }
    Ok(cells)
}

fn custom_labels(args: &TableArgs<'_>) -> IndexMap<String, Node> {
    if args.links.is_none() {
        return IndexMap::new();
    }
    let shown = columns(args.fields, Some(args.allowed));
    let labels = shown.into_iter().filter_map(|column| {
        if is_hidden_or_disabled(column.field) {
            return None;
        }
        let label = column.field.admin.components.label.as_ref()?;
        Some((column.accessor, component::node(label, &Props::new())))
    });
    labels.collect()
}

pub(crate) async fn table(args: TableArgs<'_>) -> Result<Table> {
    let mut table = Table::new(args.columns.to_vec());
    table.custom_cells = custom_cells(&args).await?;
    table.custom_labels = custom_labels(&args);
    if let Some(links) = &args.links {
        if let Some(urls) = links.custom(args.docs).await? {
            table.document_urls = urls;
        }
        table.hierarchy_parent_field_name = links.hierarchy_parent.map(str::to_owned);
    }
    Ok(table)
}

pub(crate) fn filters(collection: &SanitizedCollection) -> Node {
    let fields = collection.fields.iter();
    let filters = fields.filter_map(|field| {
        if is_hidden_or_disabled(field) {
            return None;
        }
        let filter: &Component = field.admin.components.filter.as_ref()?;
        let node = component::node(filter, &Props::new());
        Some((field.name()?.to_owned(), node))
    });
    Node::map(filters)
}

pub(crate) fn props(table: Table) -> Props {
    let mut props = Props::from([("columns".into(), json!(table.columns).into())]);
    let maps = [
        ("customCellProps", table.custom_cell_props),
        ("customCells", table.custom_cells),
        ("customLabels", table.custom_labels),
    ];
    for (name, map) in maps {
        if !map.is_empty() {
            props.insert(name.into(), Node::object(map));
        }
    }
    if !table.document_urls.is_empty() {
        props.insert("documentURLs".into(), json!(table.document_urls).into());
    }
    if let Some(name) = table.hierarchy_parent_field_name {
        props.insert("hierarchyParentFieldName".into(), name.into());
    }
    props
}
