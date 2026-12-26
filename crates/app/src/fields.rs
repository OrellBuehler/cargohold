use std::collections::HashSet;

use cargohold_contracts::{
    Block, BlockRef, DefaultValue, DisabledIn, Error, Field, FieldKind, Function, Label, Position,
    Relation, Result, SelectOption, Timezone, TimezoneOption, Toggle, ValidateArgs, Validity,
    Value, select,
};
use cargohold_fields::{clear_duplicated_slug, generate_slug};

use crate::{
    base_fields::{block_name_field, id_field},
    hooks,
    labels::{format_labels, to_words},
    timezones::check_timezones,
};

pub(crate) struct Shared {
    pub default_timezone: Option<String>,
    pub is_localized: bool,
    pub relationships: HashSet<String>,
    pub timezones: Vec<TimezoneOption>,
    pub upload_transforms: Value,
    pub users: Vec<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Place {
    pub allows_joins: bool,
    pub is_localized: bool,
    pub is_nested: bool,
    pub index_path: String,
    pub schema_path: String,
}

pub(crate) struct FieldSanitizer<'a> {
    pub shared: &'a Shared,
    pub reserved: &'a [&'static str],
}

fn paths(field: &Field, index: usize, place: &Place) -> (String, String) {
    let schema = &place.schema_path;
    if let Some(name) = field.name() {
        return (String::new(), join_path(schema, name));
    }
    let index_path = match place.index_path.as_str() {
        "" => index.to_string(),
        parent => format!("{parent}-{index}"),
    };
    let is_in_unnamed = schema
        .rsplit('.')
        .next()
        .is_some_and(|segment| segment.starts_with("_index-"));
    let schema_path = if is_in_unnamed {
        format!("{schema}-{index}")
    } else {
        join_path(schema, &format!("_index-{index_path}"))
    };
    (index_path, schema_path)
}

pub(crate) fn join_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.into()
    } else {
        format!("{parent}.{name}")
    }
}

fn shown_name(field: &Field) -> &str {
    match &field.label {
        Some(Label::Text(label)) => label,
        _ => field.name().unwrap_or_default(),
    }
}

pub(crate) fn duplicate_name(name: &str) -> Error {
    Error::configuration(
        "DuplicateFieldName",
        format!(
            "A field with the name '{name}' was found multiple times on the same level. Field names must be unique."
        ),
    )
}

impl FieldSanitizer<'_> {
    pub fn all(&self, fields: &mut Vec<Field>, place: &Place) -> Result<()> {
        self.fields(fields, place, &mut HashSet::new())
    }

    fn fields(
        &self,
        fields: &mut Vec<Field>,
        place: &Place,
        names: &mut HashSet<String>,
    ) -> Result<()> {
        let mut index = 0;
        while index < fields.len() {
            let timezone = self.field(&mut fields[index], index, place, names)?;
            index += 1;
            if let Some(timezone) = timezone {
                fields.insert(index, timezone);
                index += 1;
            }
        }
        Ok(())
    }

    pub fn field(
        &self,
        field: &mut Field,
        index: usize,
        place: &Place,
        names: &mut HashSet<String>,
    ) -> Result<Option<Field>> {
        let affects_data = field.affects_data();
        let name = field.name().unwrap_or_default().to_owned();
        let (index_path, schema_path) = paths(field, index, place);

        if affects_data {
            if !place.is_nested && self.reserved.contains(&name.as_str()) {
                return Err(Error::configuration(
                    "ReservedFieldName",
                    format!("Field {} has reserved name '{name}'.", shown_name(field)),
                ));
            }
            if name.contains('.') {
                return Err(Error::configuration(
                    "InvalidFieldName",
                    format!(
                        "Field {} has invalid name '{name}'. Field names can not include periods (.) and must be alphanumeric.",
                        shown_name(field)
                    ),
                ));
            }
        }
        if field.label.is_none() && !name.is_empty() {
            field.label = Some(to_words(&name).into());
        }
        self.kind_defaults(field, place)?;

        if affects_data {
            if names.contains(&name) {
                return Err(duplicate_name(&name));
            }
            if !["blockName", "id"].contains(&name.as_str()) {
                names.insert(name.clone());
            }
            if !self.shared.is_localized {
                field.localized = false;
            }
            if field.virtual_field.is_some() {
                if field.validate.is_none() {
                    field.validate = Some(Function::new(|_: ValidateArgs| Validity::Valid));
                }
                field.admin.read_only.get_or_insert(true);
            }
            if field.access.validate.is_none() {
                field.access.validate = field.access.update.clone();
            }
            hooks::set_before_duplicate(field, place.is_localized);
        }

        let is_localized = place.is_localized || field.localized;
        self.children(
            field,
            &Place {
                allows_joins: place.allows_joins,
                index_path: if affects_data {
                    String::new()
                } else {
                    index_path
                },
                is_localized,
                is_nested: place.is_nested || affects_data,
                schema_path,
            },
            names,
        )?;

        if matches!(field.kind, FieldKind::Ui(_)) {
            match &mut field.admin.disabled {
                Toggle::Enabled(disabled) if *disabled != DisabledIn::default() => {
                    disabled.bulk_edit.get_or_insert(true);
                }
                Toggle::Unset => field.admin.disabled = disabled_in_bulk_edit(),
                _ => {}
            }
        }
        self.timezone(field, &name)
    }

    fn kind_defaults(&self, field: &mut Field, place: &Place) -> Result<()> {
        let name = field.name().unwrap_or_default().to_owned();
        let shown = shown_name(field).to_owned();
        let has_label = !matches!(&field.label, None | Some(Label::Hidden))
            && !matches!(&field.label, Some(Label::Text(label)) if label.is_empty());
        let type_name = field.kind.type_name();
        let parts = &mut **field;
        match &mut parts.kind {
            FieldKind::Checkbox(_) if parts.base.required => {
                parts
                    .base
                    .default_value
                    .get_or_insert(DefaultValue::Value(false.into()));
            }
            FieldKind::Join(join) => {
                if !place.allows_joins {
                    return Err(Error::internal(
                        "Join fields cannot be added to arrays, blocks or globals.",
                    ));
                }
                if join.orderable && join.collection.is_polymorphic() {
                    return Err(Error::internal(
                        "Orderable joins must target a single collection",
                    ));
                }
                join.max_depth.get_or_insert(1);
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                let relation = match &parts.kind {
                    FieldKind::Relationship(kind) => &kind.relation_to,
                    FieldKind::Upload(kind) => &kind.relation_to,
                    _ => return Ok(()),
                };
                if matches!(relation, Relation::Many(collections) if collections.is_empty()) {
                    return Err(Error::internal(format!(
                        "Field \"{name}\" of type \"{type_name}\" has an empty relationTo array. At least one collection must be specified."
                    )));
                }
                for relationship in relation.collections() {
                    if !self.shared.relationships.contains(relationship) {
                        return Err(Error::configuration(
                            "InvalidFieldRelationship",
                            format!("Field {shown} has invalid relationship '{relationship}'."),
                        ));
                    }
                }
                if matches!(parts.kind, FieldKind::Upload(_)) {
                    parts.base.admin.is_sortable.get_or_insert(true);
                }
            }
            FieldKind::Slug(_) => {
                parts.base.admin.position.get_or_insert(Position::Sidebar);
                let hooks = &mut parts.base.hooks;
                hooks.before_change.insert(0, generate_slug());
                hooks.before_duplicate.insert(0, clear_duplicated_slug());
            }
            FieldKind::Array(kind) => {
                if !kind.fields.iter().any(|field| field.name() == Some("id")) {
                    kind.fields.push(id_field());
                }
                if has_label {
                    kind.labels.get_or_insert_with(|| format_labels(&name));
                }
            }
            FieldKind::Blocks(kind) if has_label => {
                kind.labels.get_or_insert_with(|| format_labels(&name));
            }
            _ => {}
        }
        Ok(())
    }

    fn children(
        &self,
        field: &mut Field,
        place: &Place,
        names: &mut HashSet<String>,
    ) -> Result<()> {
        let affects_data = field.affects_data();
        let parts = &mut **field;
        match &mut parts.kind {
            FieldKind::Blocks(kind) => {
                let mut slugs = HashSet::new();
                for block in &mut kind.blocks {
                    let slug = match &*block {
                        BlockRef::Slug(slug) => slug.clone(),
                        BlockRef::Block(block) => block.slug.clone(),
                    };
                    if !slugs.insert(slug.clone()) {
                        return Err(duplicate_name(&slug));
                    }
                    if let BlockRef::Block(block) = block {
                        self.block(
                            block,
                            &Place {
                                is_localized: place.is_localized,
                                is_nested: true,
                                schema_path: join_path(&place.schema_path, &slug),
                                ..Place::default()
                            },
                        )?;
                    }
                }
                Ok(())
            }
            FieldKind::Tabs(kind) => {
                for (index, tab) in kind.tabs.iter_mut().enumerate() {
                    self.tab(tab, index, place, names)?;
                }
                Ok(())
            }
            _ => match field.fields_mut() {
                Some(fields) if affects_data => self.fields(fields, place, &mut HashSet::new()),
                Some(fields) => self.fields(fields, place, names),
                None => Ok(()),
            },
        }
    }

    fn tab(
        &self,
        tab: &mut Field,
        index: usize,
        place: &Place,
        names: &mut HashSet<String>,
    ) -> Result<()> {
        let name = tab.name().map(str::to_owned);
        if let Some(name) = &name
            && tab.label.is_none()
        {
            tab.label = Some(to_words(name).into());
        }
        let (index_path, schema_path) = paths(tab, index, place);
        let has_condition = tab.admin.condition.is_some();
        let is_localized = place.is_localized || (name.is_some() && tab.localized);
        if let FieldKind::Tab(kind) = &mut tab.kind
            && has_condition
        {
            kind.id.get_or_insert_with(|| schema_path.clone());
        }
        let place = Place {
            allows_joins: place.allows_joins,
            index_path,
            is_localized,
            is_nested: place.is_nested || name.is_some(),
            schema_path,
        };
        let Some(fields) = tab.fields_mut() else {
            return Ok(());
        };
        if name.is_some() {
            self.fields(fields, &place, &mut HashSet::new())
        } else {
            self.fields(fields, &place, names)
        }
    }

    pub fn block(&self, block: &mut Block, place: &Place) -> Result<()> {
        block.fields.push(id_field());
        block.fields.push(block_name_field());
        if block.labels.is_none() {
            block.labels = Some(format_labels(&block.slug));
        }
        self.all(&mut block.fields, place)
    }

    fn timezone(&self, field: &Field, name: &str) -> Result<Option<Field>> {
        let FieldKind::Date(kind) = &field.kind else {
            return Ok(None);
        };
        let config = match &kind.timezone {
            None | Some(Timezone::Enabled(false)) => return Ok(None),
            Some(Timezone::Enabled(true)) => None,
            Some(Timezone::Config(config)) => Some(&**config),
        };
        let timezones = match config {
            Some(config) if !config.supported_timezones.is_empty() => &config.supported_timezones,
            _ => &self.shared.timezones,
        };
        check_timezones(
            timezones,
            &format!("field \"{name}\" timezone.supportedTimezones"),
        )?;
        let default = match (&timezones[..], config) {
            ([only], _) => Some(only.value.clone()),
            (_, Some(config)) => config.default_timezone.clone(),
            (_, None) => self.shared.default_timezone.clone(),
        };
        let own_name = format!("{name}_tz");
        let label = match &field.label {
            Some(Label::Text(label)) => format!("{label} Tz"),
            _ => to_words(&own_name),
        };
        let options = timezones.iter().map(|timezone| SelectOption::Labeled {
            label: timezone.label.as_str().into(),
            value: timezone.value.clone(),
        });
        let mut own = select(own_name, options).label(label);
        own.base.admin.hidden = true;
        own.base.required = field.required || config.is_some_and(|config| config.required);
        own.base.default_value = default.map(DefaultValue::from);
        let own = Field::from(own);
        Ok(Some(
            match config.and_then(|config| config.override_field.as_ref()) {
                Some(change) => change.call(own),
                None => own,
            },
        ))
    }
}

pub(crate) fn disabled_in_bulk_edit() -> Toggle<DisabledIn> {
    Toggle::Enabled(DisabledIn {
        bulk_edit: Some(true),
        ..DisabledIn::default()
    })
}

pub(crate) fn any_localized(fields: &[Field]) -> bool {
    fields.iter().any(|field| {
        field.localized
            || any_localized(field.fields())
            || matches!(&field.kind, FieldKind::Blocks(kind) if kind.blocks.iter().any(|block| {
                matches!(block, BlockRef::Block(block) if any_localized(&block.fields))
            }))
    })
}
