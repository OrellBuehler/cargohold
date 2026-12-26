use cargohold_contracts::{
    Document as Data, FieldKind, FlattenedField, SanitizedConfig, Select, SelectMode, Value,
};
use cargohold_query::block_select;
use mongodb::bson::{Document, doc};

struct Projection<'a> {
    config: &'a SanitizedConfig,
    paths: Document,
}

#[derive(Clone, Copy)]
struct Place<'a> {
    prefix: &'a str,
    parent_is_localized: bool,
}

impl Projection<'_> {
    fn add(&mut self, place: Place<'_>, name: &str) {
        let Place { prefix, .. } = place;
        match &self.config.localization {
            Some(localization) if prefix.contains("<locale>") => {
                for locale in &localization.locales {
                    let prefix = prefix.replace("<locale>", &locale.code);
                    self.paths.insert(format!("{prefix}{name}"), 1);
                }
            }
            _ => {
                self.paths.insert(format!("{prefix}{name}"), 1);
            }
        }
    }

    fn fields(
        &mut self,
        fields: &[FlattenedField],
        select: Option<&Data>,
        mode: SelectMode,
        place: Place<'_>,
    ) {
        for field in fields {
            let Some(name) = field.name() else {
                continue;
            };
            let Some(select) = select else {
                self.add(place, name);
                continue;
            };
            let own = select.get(name);
            let nested = match (mode, own) {
                (SelectMode::Include, None | Some(Value::Null | Value::Bool(false)))
                | (SelectMode::Exclude, Some(Value::Bool(false))) => continue,
                (SelectMode::Include, Some(Value::Bool(true))) | (SelectMode::Exclude, None) => {
                    self.add(place, name);
                    continue;
                }
                (_, Some(Value::Object(nested))) => nested,
                _ => {
                    self.add(place, name);
                    continue;
                }
            };
            self.container(field, name, nested, mode, place);
        }
    }

    fn container(
        &mut self,
        field: &FlattenedField,
        name: &str,
        select: &Data,
        mode: SelectMode,
        place: Place<'_>,
    ) {
        let is_localized =
            field.localized && !place.parent_is_localized && self.config.localization.is_some();
        let locale = if is_localized { "<locale>." } else { "" };
        let prefix = format!("{}{name}.{locale}", place.prefix);
        let nested = Place {
            prefix: &prefix,
            parent_is_localized: place.parent_is_localized || field.localized,
        };
        match &field.kind {
            FieldKind::Group(_) | FieldKind::Tab(_) => {
                self.fields(&field.fields, Some(select), mode, nested);
            }
            FieldKind::Array(_) => {
                let mut select = select.clone();
                if mode == SelectMode::Include {
                    select.insert("id".into(), true.into());
                }
                self.fields(&field.fields, Some(&select), mode, nested);
            }
            FieldKind::Blocks(_) => {
                let select = Value::Object(select.clone());
                let config = self.config;
                self.add(nested, "blockType");
                for block in field
                    .blocks
                    .iter()
                    .filter_map(|block| block.resolve(config))
                {
                    let (own, mode) = block_select(Some(&select), mode, &block.slug);
                    let own = own.as_ref().and_then(Value::as_object);
                    self.fields(&block.flattened_fields, own, mode, nested);
                }
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) => self.add(place, name),
            _ => {}
        }
    }
}

pub(crate) fn projection(
    config: &SanitizedConfig,
    fields: &[FlattenedField],
    select: Option<&Select>,
) -> Option<Document> {
    let select = select?;
    let mut projection = Projection {
        config,
        paths: doc! { "_id": 1 },
    };
    let place = Place {
        prefix: "",
        parent_is_localized: false,
    };
    projection.fields(fields, Some(&select.0), select.mode(), place);
    let all = projection.paths;
    let is_covered = |path: &str| {
        let ends = path.match_indices('.').map(|(end, _)| end);
        ends.into_iter().any(|end| all.contains_key(&path[..end]))
    };
    let paths = all.keys().filter(|path| !is_covered(path));
    Some(paths.map(|path| (path.clone(), 1.into())).collect())
}
