use std::mem;

use cargohold_contracts::{
    ArrayField, BlocksField, CheckboxField, CodeField, CollapsibleField, Collection, Config,
    DateField, EmailField, Field, FieldBuilder, FieldKind, GroupField, JoinField, JsonField,
    NumberField, PointField, RadioField, RelationshipField, RichTextField, RowField, SelectField,
    SlugField, TabField, TabsField, TextField, TextareaField, UiField, UploadField,
};

pub trait OfKind: Into<FieldKind> {
    fn of(kind: FieldKind) -> Option<Self>;
}

macro_rules! kinds {
    ($($variant:ident($kind:ident))+) => {
        $(impl OfKind for $kind {
            fn of(kind: FieldKind) -> Option<Self> {
                match kind {
                    FieldKind::$variant(kind) => Some(kind),
                    _ => None,
                }
            }
        })+
    };
}

kinds! {
    Array(ArrayField)
    Blocks(BlocksField)
    Checkbox(CheckboxField)
    Code(CodeField)
    Collapsible(CollapsibleField)
    Date(DateField)
    Email(EmailField)
    Group(GroupField)
    Join(JoinField)
    Json(JsonField)
    Number(NumberField)
    Point(PointField)
    Radio(RadioField)
    Relationship(RelationshipField)
    RichText(RichTextField)
    Row(RowField)
    Select(SelectField)
    Slug(SlugField)
    Tab(TabField)
    Tabs(TabsField)
    Text(TextField)
    Textarea(TextareaField)
    Ui(UiField)
    Upload(UploadField)
}

pub fn change_collection(
    config: &mut Config,
    slug: &str,
    change: impl FnOnce(Collection) -> Collection,
) {
    let mut collections = config.collections.iter_mut();
    if let Some(own) = collections.find(|own| own.slug == slug) {
        *own = change(mem::take(own));
    }
}

pub fn change_field<K: OfKind>(
    fields: &mut [Field],
    path: &str,
    change: impl FnOnce(FieldBuilder<K>) -> FieldBuilder<K>,
) {
    if let Some(field) = field_at(fields, path)
        && let Some(kind) = K::of(field.kind.clone())
    {
        let base = field.base.clone();
        let changed = change(FieldBuilder { base, kind });
        *field = Field::new(changed.base, changed.kind);
    }
}

fn field_at<'f>(fields: &'f mut [Field], path: &str) -> Option<&'f mut Field> {
    let (name, rest) = path
        .split_once('.')
        .map_or((path, None), |(name, rest)| (name, Some(rest)));
    for field in fields {
        let is_named = field.name() == Some(name);
        if is_named && rest.is_none() {
            return Some(field);
        }
        let inner = match rest {
            Some(rest) if is_named => rest,
            _ if field.name().is_none() => path,
            _ => continue,
        };
        if let Some(found) = field
            .fields_mut()
            .and_then(|fields| field_at(fields, inner))
        {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{date, group, row, text};

    use super::*;

    #[test]
    fn fields_are_changed_in_place() {
        let mut fields: Vec<Field> = vec![
            text("title").into(),
            group("to")
                .field(row().field(text("url")).field(date("at")))
                .into(),
        ];
        change_field(&mut fields, "to.url", |field: FieldBuilder<TextField>| {
            field.required()
        });
        change_field(&mut fields, "title", |field: FieldBuilder<DateField>| {
            field.required()
        });
        change_field(&mut fields, "to", |field: FieldBuilder<GroupField>| {
            field.field(text("own"))
        });
        let to = fields[1].fields();
        assert!(to[0].fields()[0].required);
        assert!(!fields[0].required);
        assert_eq!(to[1].name(), Some("own"));
    }
}
