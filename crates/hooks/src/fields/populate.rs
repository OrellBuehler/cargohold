use cargohold_contracts::{
    AfterReadFields, BoxFuture, Collection, Document, Field, FieldKind, FlattenedField, Id, Load,
    Locale, NodeRelation, PathSegment, Relation, Req, Result, Select, Value,
    resolve_fallback_locale,
};
use cargohold_fields::js::{is_truthy, to_text};

use super::state::Place;
use crate::join::join_all;

pub(super) struct Population {
    doc: Place,
    kind: PopulationKind,
    locale: Option<Locale>,
}

enum PopulationKind {
    Relation {
        field: Field,
        is_localized: bool,
    },
    Path {
        name: String,
        path: String,
    },
    Node {
        relation: NodeRelation,
        is_selected: bool,
    },
}

impl Population {
    pub fn relation(
        field: &Field,
        doc: &Place,
        is_localized: bool,
        locale: &Option<Locale>,
    ) -> Self {
        Self {
            doc: doc.clone(),
            kind: PopulationKind::Relation {
                field: field.clone(),
                is_localized,
            },
            locale: locale.clone(),
        }
    }

    pub fn path(name: &str, path: &str, doc: &Place, locale: &Option<Locale>) -> Self {
        Self {
            doc: doc.clone(),
            kind: PopulationKind::Path {
                name: name.into(),
                path: path.into(),
            },
            locale: locale.clone(),
        }
    }

    pub fn node(node: &Place, relation: NodeRelation, is_selected: bool) -> Self {
        Self {
            doc: node.clone(),
            kind: PopulationKind::Node {
                relation,
                is_selected,
            },
            locale: None,
        }
    }
}

pub(super) struct Populations<'a> {
    req: Req,
    args: &'a AfterReadFields,
    depth: i64,
    current_depth: i64,
    root: Place,
}

struct Link {
    path: Vec<PathSegment>,
    value: Value,
}

fn links(field: &Field, value: &Value, by_locale: bool) -> Vec<Link> {
    let has_many = field.has_many() || matches!(field.kind, FieldKind::Join(_));
    let link = |path: Vec<PathSegment>, value: &Value| Link {
        path,
        value: value.clone(),
    };
    if let (true, Value::Object(locales)) = (by_locale, value) {
        return locales
            .iter()
            .flat_map(|(locale, value)| match value {
                Value::Array(items) if has_many => items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| link(vec![locale.as_str().into(), index.into()], item))
                    .collect(),
                _ if has_many => Vec::new(),
                value => vec![link(vec![locale.as_str().into()], value)],
            })
            .collect();
    }
    if !has_many {
        return if is_truthy(Some(value)) {
            vec![link(Vec::new(), value)]
        } else {
            Vec::new()
        };
    }
    let (parent, items) = match (value, value.get("docs")) {
        (Value::Array(items), _) => (None, items),
        (_, Some(Value::Array(items))) => (Some("docs".into()), items),
        _ => return Vec::new(),
    };
    let is_polymorphic_join =
        matches!(&field.kind, FieldKind::Join(join) if join.collection.is_polymorphic());
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| is_truthy(Some(item)))
        .map(|(index, item)| {
            let path = parent.clone().into_iter().chain([index.into()]).collect();
            let id = item.get("id").filter(|id| is_truthy(Some(id)));
            link(path, id.filter(|_| !is_polymorphic_join).unwrap_or(item))
        })
        .collect()
}

fn at_mut<'a>(value: &'a mut Value, path: &[PathSegment]) -> Option<&'a mut Value> {
    path.iter().try_fold(value, |value, segment| match segment {
        PathSegment::Key(key) => value.get_mut(key),
        PathSegment::Index(index) => value.get_mut(index),
    })
}

fn remove_nulls(value: &mut Value, is_polymorphic: bool) {
    if let Value::Array(items) = value {
        items.retain(|item| {
            !item.is_null() && !(is_polymorphic && item.get("value") == Some(&Value::Null))
        });
    }
}

impl<'a> Populations<'a> {
    pub fn new(
        req: &Req,
        args: &'a AfterReadFields,
        depth: i64,
        current_depth: i64,
        root: Place,
    ) -> Self {
        Self {
            req: req.clone(),
            args,
            depth,
            current_depth,
            root,
        }
    }

    pub async fn run(&self, populations: Vec<Population>) -> Result<()> {
        let req = self.in_locale(&self.args.locale);
        join_all(populations.into_iter().map(|population| {
            let doc = population.doc;
            let req = if population.locale == self.args.locale {
                req.clone()
            } else {
                self.in_locale(&population.locale)
            };
            match population.kind {
                PopulationKind::Relation {
                    field,
                    is_localized,
                } => Box::pin(self.relation(req, field, doc, is_localized)) as BoxFuture<'_, _>,
                PopulationKind::Path { name, path } => Box::pin(self.path(req, name, path, doc)),
                PopulationKind::Node {
                    relation,
                    is_selected,
                } => Box::pin(self.node(relation, doc, is_selected)),
            }
        }))
        .await?;
        Ok(())
    }

    fn in_locale(&self, locale: &Option<Locale>) -> Req {
        let fallback = self.args.fallback_locale.clone().or_else(|| {
            let localization = self.req.cms.config.localization.as_ref()?;
            Some(resolve_fallback_locale(
                None,
                locale.as_ref()?,
                localization,
            ))
        });
        if *locale == self.req.locale && fallback == self.req.fallback_locale {
            return self.req.clone();
        }
        self.req.with(|req| {
            req.locale = locale.clone();
            req.fallback_locale = fallback;
        })
    }

    async fn node(&self, relation: NodeRelation, node: Place, is_selected: bool) -> Result<()> {
        let NodeRelation {
            collection,
            max_depth,
        } = relation;
        let depth = max_depth.map_or(self.depth, |max_depth| max_depth.min(self.depth));
        let value = node.get("value").filter(|value| is_truthy(Some(value)));
        let Some(value) = value.filter(|_| depth != 0 && self.current_depth <= depth) else {
            return Ok(());
        };
        let Some(collection) = self.req.cms.config.collection(&collection) else {
            return Ok(());
        };
        let id = value.get("id").filter(|id| is_truthy(Some(id)));
        let doc = match Id::from_value(id.unwrap_or(&value)) {
            Some(id) => {
                let mut load = self.load_below(collection, id, depth);
                load.select = load.select.filter(|_| is_selected);
                self.req.data_loader.load(&self.req, load).await?
            }
            None => None,
        };
        node.set("value", doc);
        Ok(())
    }

    async fn relation(&self, req: Req, field: Field, doc: Place, is_localized: bool) -> Result<()> {
        let (relation, max_depth) = match &field.kind {
            FieldKind::Join(kind) => (&kind.collection, kind.max_depth),
            FieldKind::Relationship(kind) => (&kind.relation_to, kind.max_depth),
            FieldKind::Upload(kind) => (&kind.relation_to, kind.max_depth),
            _ => return Ok(()),
        };
        let Some((name, mut value)) = field.name().and_then(|name| Some((name, doc.get(name)?)))
        else {
            return Ok(());
        };
        let depth = max_depth.map_or(self.depth, |max_depth| max_depth.min(self.depth));
        let by_locale = is_localized && req.locale == Some(Locale::All);
        let links = links(&field, &value, by_locale);
        let loaded = join_all(links.into_iter().map(|link| -> BoxFuture<'_, _> {
            Box::pin(async {
                let new = self.populate(&req, relation, link.value, depth).await?;
                Ok((link.path, new))
            })
        }))
        .await?;
        for (path, new) in loaded {
            if let (Some(new), Some(slot)) = (new, at_mut(&mut value, &path)) {
                match slot {
                    Value::Object(link) if relation.is_polymorphic() => {
                        link.insert("value".into(), new);
                    }
                    slot => *slot = new,
                }
            }
        }
        if field.has_many() {
            match &mut value {
                Value::Object(locales) if by_locale => locales
                    .values_mut()
                    .for_each(|items| remove_nulls(items, relation.is_polymorphic())),
                items => remove_nulls(items, relation.is_polymorphic()),
            }
        }
        doc.set(name, value);
        Ok(())
    }

    async fn populate(
        &self,
        req: &Req,
        relation: &Relation,
        link: Value,
        depth: i64,
    ) -> Result<Option<Value>> {
        let (slug, id) = match relation {
            Relation::One(slug) => (slug.as_str(), Some(&link)),
            Relation::Many(_) => {
                let slug = link.get("relationTo").and_then(Value::as_str);
                (slug.unwrap_or_default(), link.get("value"))
            }
        };
        let Some(collection) = req.cms.config.collection(slug) else {
            return Ok(None);
        };
        let Some(id) = id.map(|id| match id {
            Value::Bool(_) => to_text(id).into(),
            id => id.clone(),
        }) else {
            return Ok(None);
        };
        let mut doc = None;
        if let Some(id) = Id::from_value(&id)
            && depth != 0
            && self.current_depth <= depth
        {
            let load = self.load_below(collection, id, depth);
            doc = req.data_loader.load(req, load).await?;
        }
        Ok(Some(match doc {
            Some(doc) if collection.trash && is_truthy(doc.get("deletedAt")) => Value::Null,
            Some(doc) => doc.into(),
            None => id,
        }))
    }

    fn load_below(&self, collection: &Collection, id: Id, depth: i64) -> Load {
        let populate = self.args.populate.as_deref();
        Load {
            current_depth: Some(self.current_depth + 1),
            depth: Some(depth),
            select: populate
                .and_then(|populate| populate.get(&collection.slug))
                .or(collection.default_populate.as_ref())
                .cloned(),
            populate: populate.cloned(),
            ..self.load(&collection.slug, id)
        }
    }

    fn load(&self, slug: &str, id: Id) -> Load {
        Load {
            draft: self.args.draft,
            override_access: self.args.override_access,
            show_hidden_fields: self.args.show_hidden_fields,
            ..Load::new(slug, id)
        }
    }

    async fn path(&self, req: Req, name: String, path: String, doc: Place) -> Result<()> {
        let segments: Vec<_> = path.split('.').collect();
        let target = Target {
            name: &name,
            doc,
            req,
        };
        let root = self.root.snapshot();
        let fields = self.args.entity.flattened_fields();
        self.follow(&target, fields, &root, &segments, false).await
    }

    fn follow<'b>(
        &'b self,
        target: &'b Target<'b>,
        fields: &'b [FlattenedField],
        level: &'b Document,
        segments: &'b [&'b str],
        has_many: bool,
    ) -> BoxFuture<'b, Result<()>> {
        Box::pin(async move {
            let Some((segment, rest)) = segments.split_first() else {
                return Ok(());
            };
            let Some(value) = level.get(*segment) else {
                return Ok(());
            };
            if rest.is_empty() {
                target.write(value.clone(), has_many);
                return Ok(());
            }
            let Some(field) = fields.iter().find(|field| field.name() == Some(segment)) else {
                return Ok(());
            };
            if matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_)) {
                return match value {
                    Value::Object(group) => {
                        self.follow(target, &field.fields, group, rest, false).await
                    }
                    _ => Ok(()),
                };
            }
            let Some(Relation::One(slug)) = field.relation_to() else {
                return Ok(());
            };
            let Some(related) = target.req.cms.config.collection(slug) else {
                return Ok(());
            };
            let related = &related.flattened_fields;
            let values = match value {
                Value::Array(items) if field.has_many() => items.as_slice(),
                _ if field.has_many() => return Ok(()),
                value => std::slice::from_ref(value),
            };
            let select = Select::include([selected(related, rest).as_str()]);
            let docs = join_all(
                values
                    .iter()
                    .filter_map(|value| -> Option<BoxFuture<'_, _>> {
                        let id = Id::from_value(value.get("id").unwrap_or(value))?;
                        let load = Load {
                            current_depth: Some(0),
                            depth: Some(0),
                            select: Some(select.clone()),
                            ..self.load(slug, id)
                        };
                        Some(Box::pin(async {
                            target.req.data_loader.load(&target.req, load).await
                        }))
                    }),
            )
            .await?;
            for doc in docs.into_iter().flatten() {
                let has_many = has_many || field.has_many();
                self.follow(target, related, &doc, rest, has_many).await?;
            }
            Ok(())
        })
    }
}

fn selected(fields: &[FlattenedField], path: &[&str]) -> String {
    let end = path
        .iter()
        .position(|segment| {
            let field = fields.iter().find(|field| field.name() == Some(segment));
            field.is_some_and(|field| field.relation_to().is_some())
        })
        .map_or(path.len(), |index| index + 1);
    path[..end].join(".")
}

struct Target<'a> {
    name: &'a str,
    doc: Place,
    req: Req,
}

impl Target<'_> {
    fn write(&self, value: Value, has_many: bool) {
        if !has_many {
            self.doc.set(self.name, value);
            return;
        }
        self.doc.change(|doc| {
            let values = doc.entry(self.name).or_insert(Value::Null);
            match values {
                Value::Array(values) => values.push(value),
                values => *values = Value::Array(vec![value]),
            }
        });
    }
}
