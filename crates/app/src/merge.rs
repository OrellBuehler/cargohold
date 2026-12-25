use cargohold_contracts::{DisabledIn, Field, FieldAdmin, FieldKind, SelectOption, Toggle};

pub(crate) fn merge_base_fields(fields: &mut Vec<Field>, base: Vec<Field>) {
    for field in base {
        let position = field
            .name()
            .and_then(|name| crate::position_of(fields, name));
        match position {
            Some(position) => {
                let own = fields.remove(position);
                fields.push(merge(field, own));
            }
            None => fields.push(field),
        }
    }
}

fn merge(base: Field, mut own: Field) -> Field {
    let parts = &mut *own;
    let field = &mut parts.base;
    field.label = field.label.take().or_else(|| base.label.clone());
    field.required |= base.required;
    field.localized |= base.localized;
    field.unique |= base.unique;
    field.index |= base.index;
    field.hidden |= base.hidden;
    field.virtual_field = field
        .virtual_field
        .take()
        .or_else(|| base.virtual_field.clone());
    field.save_to_jwt = field
        .save_to_jwt
        .take()
        .or_else(|| base.save_to_jwt.clone());
    field.default_value = field
        .default_value
        .take()
        .or_else(|| base.default_value.clone());
    macro_rules! fill {
        ($($name:ident)+) => {
            $(field.access.$name = field.access.$name.take().or_else(|| base.access.$name.clone());)+
        };
    }
    fill!(create read update validate);
    macro_rules! join {
        ($($name:ident)+) => {
            $(field.hooks.$name.splice(0..0, base.hooks.$name.iter().cloned());)+
        };
    }
    join!(after_change after_read before_change before_duplicate before_validate);
    merge_admin(&mut field.admin, &base.admin);

    match (&mut parts.kind, &base.kind) {
        (FieldKind::Select(own), FieldKind::Select(base)) => {
            own.options = merge_options(&base.options, &own.options);
        }
        (FieldKind::Radio(own), FieldKind::Radio(base)) => {
            own.options = merge_options(&base.options, &own.options);
        }
        (FieldKind::Group(own), FieldKind::Group(base)) => {
            merge_base_fields(&mut own.fields, base.fields.clone());
        }
        (FieldKind::Array(own), FieldKind::Array(base)) => {
            merge_base_fields(&mut own.fields, base.fields.clone());
        }
        (FieldKind::Json(own), FieldKind::Json(base)) => {
            own.interface_name = own
                .interface_name
                .take()
                .or_else(|| base.interface_name.clone());
            own.json_schema = own.json_schema.take().or_else(|| base.json_schema.clone());
        }
        _ => {}
    }
    own
}

fn merge_admin(own: &mut FieldAdmin, base: &FieldAdmin) {
    own.hidden |= base.hidden;
    own.read_only = own.read_only.or(base.read_only);
    let components = &mut own.components;
    components.field = components
        .field
        .take()
        .or_else(|| base.components.field.clone());
    own.disabled = match (std::mem::take(&mut own.disabled), &base.disabled) {
        (Toggle::Unset, base) => base.clone(),
        (Toggle::Enabled(own), Toggle::Enabled(base)) if own != DisabledIn::default() => {
            DisabledIn {
                bulk_edit: own.bulk_edit.or(base.bulk_edit),
                column: own.column.or(base.column),
                field: own.field.or(base.field),
                filter: own.filter.or(base.filter),
                group_by: own.group_by.or(base.group_by),
            }
            .into()
        }
        (own, _) => own,
    };
}

fn merge_options(base: &[SelectOption], own: &[SelectOption]) -> Vec<SelectOption> {
    let find = |options: &[SelectOption], value: &str| {
        options.iter().find(|one| one.value() == value).cloned()
    };
    let mut merged: Vec<SelectOption> = base
        .iter()
        .map(|option| find(own, option.value()).unwrap_or_else(|| option.clone()))
        .collect();
    merged.extend(
        own.iter()
            .filter(|option| find(base, option.value()).is_none())
            .cloned(),
    );
    merged
}
