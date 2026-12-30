use cargohold_contracts::{
    ColumnPreference, Component, DisabledIn, Document, EditorComponents, Field, FieldKind,
    FlattenedField, Req, SanitizedCollection, Toggle, Value, json,
};

use crate::form_state::is_hidden_or_disabled;

#[derive(Clone, Copy)]
pub(crate) enum Allowed<'a> {
    All,
    Fields(Option<&'a Value>),
}

impl<'a> Allowed<'a> {
    pub(crate) fn of(fields: Option<&'a Value>) -> Self {
        match fields {
            Some(Value::Bool(true)) => Self::All,
            fields => Self::Fields(fields),
        }
    }

    fn child(self, name: Option<&str>) -> Self {
        match (self, name) {
            (Self::Fields(fields), Some(name)) => {
                let own = fields.and_then(|fields| fields.get(name));
                Self::of(own.and_then(|own| own.get("fields")).or(own))
            }
            _ => self,
        }
    }

    fn can_read(self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Fields(fields) => fields
                .and_then(|fields| fields.get(name))
                .is_some_and(|own| {
                    *own == true || own.get("read").is_some_and(|read| *read == true)
                }),
        }
    }
}

fn is_skipped(field: &Field) -> bool {
    let is_disabled = match &field.admin.disabled {
        Toggle::Enabled(disabled) => {
            *disabled == DisabledIn::default() || disabled.column == Some(true)
        }
        _ => false,
    };
    let is_ui = matches!(field.kind, FieldKind::Ui(_));
    is_disabled || (!is_ui && is_hidden_or_disabled(field) && field.name() != Some("id"))
}

fn is_shown(field: &Field, allowed: Allowed<'_>) -> bool {
    if is_skipped(field) {
        return false;
    }
    match (&field.kind, field.name()) {
        (FieldKind::Tabs(_) | FieldKind::Ui(_), _) | (_, None | Some("id")) => true,
        (
            FieldKind::Array(_)
            | FieldKind::Group(_)
            | FieldKind::Row(_)
            | FieldKind::Collapsible(_),
            _,
        ) => true,
        (_, Some(name)) => allowed.can_read(name),
    }
}

pub(crate) struct Column<'a> {
    pub(crate) accessor: String,
    pub(crate) field: &'a Field,
}

struct Place<'a> {
    allowed: Option<Allowed<'a>>,
    prefix: Option<String>,
}

impl<'a> Place<'a> {
    fn inside(&self, name: Option<&str>) -> Self {
        let prefix = match (&self.prefix, name) {
            (Some(prefix), Some(name)) => Some(format!("{prefix}.{name}")),
            (None, Some(name)) => Some(name.into()),
            (prefix, None) => prefix.clone(),
        };
        Self {
            allowed: self.allowed.map(|allowed| allowed.child(name)),
            prefix,
        }
    }
}

fn flatten<'a>(fields: &'a [Field], place: &Place<'_>, columns: &mut Vec<Column<'a>>) {
    for field in fields {
        if place
            .allowed
            .is_some_and(|allowed| !is_shown(field, allowed))
        {
            continue;
        }
        let name = field.name();
        match &field.kind {
            FieldKind::Group(group) => {
                if let Some(name) = name {
                    let accessor = name.into();
                    columns.push(Column { accessor, field });
                }
                flatten(&group.fields, &place.inside(name), columns);
            }
            FieldKind::Tabs(tabs) => {
                for tab in &tabs.tabs {
                    flatten(tab.fields(), &place.inside(tab.name()), columns);
                }
            }
            FieldKind::Row(_) | FieldKind::Collapsible(_) => {
                flatten(field.fields(), &place.inside(None), columns);
            }
            _ => {
                let accessor = match (&place.prefix, name) {
                    (Some(_), Some("id")) => continue,
                    (Some(prefix), Some(name)) => format!("{prefix}.{name}"),
                    (_, name) => name.unwrap_or_default().into(),
                };
                columns.push(Column { accessor, field });
            }
        }
    }
}

pub(crate) fn columns<'a>(fields: &'a [Field], allowed: Option<Allowed<'_>>) -> Vec<Column<'a>> {
    let mut columns = Vec::new();
    let place = Place {
        allowed,
        prefix: None,
    };
    flatten(fields, &place, &mut columns);
    columns
}

fn remaining<'a>(
    fields: &'a [Field],
    title: Option<&str>,
    allowed: Allowed<'_>,
    names: &mut Vec<&'a str>,
) {
    for field in fields.iter().filter(|field| is_shown(field, allowed)) {
        match (&field.kind, field.name()) {
            (FieldKind::Tabs(tabs), _) => {
                for tab in &tabs.tabs {
                    match tab.name() {
                        Some(name) => names.push(name),
                        None => remaining(tab.fields(), title, allowed, names),
                    }
                }
            }
            (_, None) => remaining(field.fields(), title, allowed, names),
            (_, Some(name)) if field.affects_data() && Some(name) == title => {}
            (_, Some(name)) => names.push(name),
        }
    }
}

fn active(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<ColumnPreference> {
    let names = names.into_iter();
    names
        .map(|name| ColumnPreference {
            accessor: name.into(),
            active: true,
        })
        .collect()
}

pub(crate) fn of_collection(
    collection: &SanitizedCollection,
    allowed: Allowed<'_>,
    preferred: Option<Vec<ColumnPreference>>,
) -> Vec<ColumnPreference> {
    if let Some(mut preferred) = preferred.filter(|preferred| !preferred.is_empty()) {
        let known = columns(&collection.fields, None);
        preferred.retain(|column| {
            column.accessor == "id" || known.iter().any(|known| known.accessor == column.accessor)
        });
        return preferred;
    }
    let admin = &collection.admin;
    if !admin.default_columns.is_empty() {
        return active(&admin.default_columns);
    }
    let title = admin.use_as_title.as_deref();
    let mut names = Vec::from_iter(title);
    remaining(&collection.fields, title, allowed, &mut names);
    let has_id = collection
        .fields
        .iter()
        .any(|field| field.name() == Some("id"));
    if !has_id {
        names.push("id");
    }
    active(names.into_iter().take(4))
}

pub(crate) fn of_collections(
    req: &Req,
    slugs: &[String],
    permissions: impl Fn(&str) -> Option<Value>,
    preferred: Option<Vec<ColumnPreference>>,
) -> Vec<ColumnPreference> {
    let mut accessors: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for slug in slugs {
        let Some(collection) = req.cms.config.collection(slug) else {
            continue;
        };
        let allowed = permissions(slug);
        let allowed = match &allowed {
            Some(allowed) => Allowed::of(Some(allowed)),
            None => Allowed::All,
        };
        for column in columns(&collection.fields, Some(allowed)) {
            if !accessors.contains(&column.accessor) {
                accessors.push(column.accessor);
            }
        }
        let mut own = Vec::new();
        remaining(&collection.fields, None, allowed, &mut own);
        for name in own {
            if !names.iter().any(|known| known == name) {
                names.push(name.into());
            }
        }
    }
    match preferred.filter(|preferred| !preferred.is_empty()) {
        Some(mut preferred) => {
            preferred
                .retain(|column| column.accessor == "id" || accessors.contains(&column.accessor));
            preferred
        }
        None => active(names.into_iter().take(4)),
    }
}

pub(crate) fn from_query(columns: Option<&Value>) -> Option<Vec<ColumnPreference>> {
    let parsed: Value;
    let columns = match columns? {
        Value::String(text) if text.is_empty() => return None,
        Value::String(text) => {
            parsed = serde_json::from_str(text)
                .unwrap_or_else(|_| text.split(',').map(Value::from).collect());
            parsed.as_array()?
        }
        columns => columns.as_array()?,
    };
    let columns = columns.iter().filter_map(|column| match column {
        Value::String(name) => {
            let hidden = name.strip_prefix('-');
            Some(ColumnPreference {
                accessor: hidden.unwrap_or(name).into(),
                active: hidden.is_none(),
            })
        }
        column => Some(ColumnPreference {
            accessor: column.get("accessor")?.as_str()?.into(),
            active: column.get("active").is_some_and(|active| *active == true),
        }),
    });
    Some(columns.collect())
}

pub(crate) fn to_query(columns: &[ColumnPreference]) -> Value {
    let columns = columns.iter();
    columns
        .map(|column| {
            let mark = if column.active { "" } else { "-" };
            format!("{mark}{}", column.accessor)
        })
        .collect()
}

fn add_to_select(select: &mut Document, accessor: &str) {
    let Some((name, rest)) = accessor.split_once('.') else {
        select.insert(accessor.into(), true.into());
        return;
    };
    let level = select.entry(name).or_insert(Value::Null);
    if !level.is_object() {
        *level = json!({});
    }
    if let Value::Object(level) = level {
        add_to_select(level, rest);
    }
}

pub(crate) fn to_select(columns: &[ColumnPreference]) -> Document {
    let mut select = Document::new();
    for column in columns.iter().filter(|column| column.active) {
        add_to_select(&mut select, &column.accessor);
    }
    select
}

pub(crate) fn cell(field: &Field) -> Option<Component> {
    match &field.admin.components.cell {
        Some(cell) => Some(cell.clone()).filter(|cell| *cell != Component::Disabled),
        None => editor(field).map(|editor| editor.cell),
    }
}

pub(crate) fn editor(field: &Field) -> Option<EditorComponents> {
    match &field.kind {
        FieldKind::RichText(kind) => Some(kind.editor.as_ref()?.components()),
        _ => None,
    }
}

pub(crate) fn add_timezones(fields: &[FlattenedField], select: &mut Document) {
    for field in fields {
        let Some(name) = field.name() else {
            continue;
        };
        match (&field.kind, select.get_mut(name)) {
            (FieldKind::Date(date), Some(value)) if date.timezone.is_some() => {
                if *value != false {
                    select.insert(format!("{name}_tz"), true.into());
                }
            }
            (_, Some(Value::Object(level))) => add_timezones(&field.fields, level),
            _ => {}
        }
    }
}
