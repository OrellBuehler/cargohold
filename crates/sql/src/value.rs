use cargohold_contracts::{
    Document, Error, Result, Value, js_date_string, js_number, js_number_to_string, json,
};

use crate::table::{Column, ColumnType, Node, RelationNode, Table};

#[derive(Debug, Default)]
pub struct Values<'a> {
    pub columns: Vec<(&'a Column, Option<String>)>,
    pub relations: Vec<RelationRow<'a>>,
}

#[derive(Debug)]
pub struct RelationRow<'a> {
    pub order: Option<usize>,
    pub path: &'a str,
    pub target: &'a Column,
    pub id: Option<String>,
}

impl Table {
    pub fn values(&self, document: &Document) -> Result<Values<'_>> {
        let mut values = Values::default();
        self.collect(&self.layout, document, "", &mut values)?;
        Ok(values)
    }

    fn collect<'a>(
        &'a self,
        layout: &'a [(String, Node)],
        document: &Document,
        prefix: &str,
        values: &mut Values<'a>,
    ) -> Result<()> {
        for (name, node) in layout {
            let Some(value) = document.get(name) else {
                continue;
            };
            match node {
                Node::Column(index) => {
                    let column = &self.columns[*index];
                    values
                        .columns
                        .push((column, column.column_type.to_text(value)?));
                }
                Node::Group(layout) => {
                    if let Value::Object(group) = value {
                        self.collect(layout, group, &format!("{prefix}{name}."), values)?;
                    }
                }
                Node::Relation(node) => {
                    let items = match value {
                        Value::Array(items) => items,
                        value => std::slice::from_ref(value),
                    };
                    for (index, item) in items.iter().enumerate() {
                        values
                            .relations
                            .extend(self.relation_row(node, index, item)?);
                    }
                }
                Node::Unstored | Node::UnstoredList => {
                    let is_empty = match value {
                        Value::Null => true,
                        Value::Array(items) => items.is_empty(),
                        _ => false,
                    };
                    if !is_empty {
                        return Err(Error::not_implemented(&format!(
                            "storing {}.{prefix}{name}",
                            self.name
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn relation_row<'a>(
        &'a self,
        node: &'a RelationNode,
        index: usize,
        item: &Value,
    ) -> Result<Option<RelationRow<'a>>> {
        let (slug, id) = match &node.collection {
            Some(slug) => (slug.as_str(), item),
            None => match (item["relationTo"].as_str(), &item["value"]) {
                (Some(slug), id) => (slug, id),
                (None, _) => return Ok(None),
            },
        };
        let target = self.relations.as_ref().and_then(|relations| {
            let index = *relations.targets.get(slug)?;
            relations.table.columns.get(index)
        });
        let Some(target) = target else {
            return Err(Error::internal(format!(
                "{} cannot point to {slug}.",
                node.path
            )));
        };
        let id = target.column_type.to_text(id)?;
        Ok(id.is_some().then(|| RelationRow {
            order: node.has_many.then_some(index + 1),
            path: &node.path,
            target,
            id,
        }))
    }

    pub fn document(&self, values: &[Option<&str>], relations: Option<&str>) -> Result<Document> {
        let relations: Vec<Vec<Value>> = match relations {
            Some(relations) => serde_json::from_str(relations)?,
            None => Vec::new(),
        };
        self.assemble(&self.layout, values, &relations)
    }

    fn related(&self, node: &RelationNode, relations: &[Vec<Value>]) -> Option<Value> {
        let targets = &self.relations.as_ref()?.targets;
        let mut related = relations
            .iter()
            .filter(|row| row.first().and_then(Value::as_str) == Some(&node.path))
            .filter_map(|row| {
                let (slug, id) = targets
                    .keys()
                    .zip(&row[1..])
                    .find(|(_, id)| !id.is_null())?;
                Some(match node.collection {
                    Some(_) => id.clone(),
                    None => json!({ "relationTo": slug, "value": id }),
                })
            });
        if node.has_many {
            Some(related.collect())
        } else {
            related.next()
        }
    }

    fn assemble(
        &self,
        layout: &[(String, Node)],
        values: &[Option<&str>],
        relations: &[Vec<Value>],
    ) -> Result<Document> {
        let mut document = Document::with_capacity(layout.len());
        for (name, node) in layout {
            let value = match node {
                Node::Column(index) => match values.get(*index).copied().flatten() {
                    Some(text) => self.columns[*index].column_type.from_text(text)?,
                    None => Value::Null,
                },
                Node::Group(layout) => self.assemble(layout, values, relations)?.into(),
                Node::Relation(node) => match self.related(node, relations) {
                    Some(related) => related,
                    None => continue,
                },
                Node::UnstoredList => Value::Array(Vec::new()),
                Node::Unstored => continue,
            };
            document.insert(name.clone(), value);
        }
        Ok(document)
    }
}

impl ColumnType {
    pub fn to_text(self, value: &Value) -> Result<Option<String>> {
        Ok(Some(match (self, value) {
            (_, Value::Null) => return Ok(None),
            (Self::Json | Self::Point, value) => value.to_string(),
            (Self::Timestamp, Value::Number(number)) => {
                js_date_string(number.as_f64().unwrap_or_default() as i64)
            }
            (Self::Integer | Self::Numeric | Self::Varchar, Value::Object(related))
                if related.contains_key("id") =>
            {
                return self.to_text(&related["id"]);
            }
            (_, Value::String(text)) => text.clone(),
            (_, Value::Bool(value)) => value.to_string(),
            (_, Value::Number(number)) => number.as_i64().map_or_else(
                || js_number_to_string(number.as_f64().unwrap_or(f64::NAN)),
                |number| number.to_string(),
            ),
            (Self::Varchar, value) => value.to_string(),
            (_, value) => return Err(Error::internal(format!("Invalid value {value}"))),
        }))
    }

    pub fn from_text(self, text: &str) -> Result<Value> {
        Ok(match self {
            Self::Boolean => matches!(text, "t" | "true").into(),
            Self::Integer | Self::Serial => text.parse::<i64>()?.into(),
            Self::Json | Self::Point => text.parse()?,
            Self::Numeric => js_number(text.parse()?),
            Self::Timestamp | Self::Varchar => text.into(),
        })
    }
}
