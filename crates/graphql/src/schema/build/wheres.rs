use super::{names::*, *};
use cargohold_contracts::{FieldKind, Relation, SelectOption};

const EQUALITY: [&str; 2] = ["equals", "not_equals"];
const PARTIAL: [&str; 2] = ["like", "contains"];
const COMPARISON: [&str; 4] = [
    "greater_than_equal",
    "greater_than",
    "less_than_equal",
    "less_than",
];
const LISTS: [&str; 3] = ["in", "not_in", "all"];
const GEO_JSON: [&str; 2] = ["within", "intersects"];

impl Builder<'_> {
    pub fn where_input(&mut self, name: &str, fields: &[Field]) -> TypeId {
        let mut inputs = Inputs::new();
        for field in fields.iter().filter(|field| !field.hidden) {
            self.add_wheres(&mut inputs, field, name, None);
        }
        if top_level_id(fields).is_none() {
            let id = self.operators("id", &FieldKind::Text(Default::default()), false, name);
            if let Some(id) = id {
                inputs.insert("id".into(), InputValue::new(id));
            }
        }
        let name = format_name(name);
        let and = self.input(format!("{name}_where_and"), Inputs::new());
        let or = self.input(format!("{name}_where_or"), Inputs::new());
        inputs.insert("AND".into(), InputValue::new(named(and).list()));
        inputs.insert("OR".into(), InputValue::new(named(or).list()));
        for id in [and, or] {
            self.types[id.0].kind = TypeKind::Input(inputs.clone());
        }
        self.input(format!("{name}_where"), inputs)
    }

    fn add_wheres(
        &mut self,
        into: &mut Inputs,
        field: &Field,
        parent_name: &str,
        parent_path: Option<&str>,
    ) {
        let path = field.name().map(|name| match parent_path {
            Some(parent) => format!("{parent}__{name}"),
            None => name.into(),
        });
        match &field.kind {
            FieldKind::Ui(_) => {}
            FieldKind::Array(_)
            | FieldKind::Collapsible(_)
            | FieldKind::Group(_)
            | FieldKind::Row(_)
            | FieldKind::Tab(_)
            | FieldKind::Tabs(_) => {
                for nested in field.fields() {
                    self.add_wheres(into, nested, parent_name, path.as_deref().or(parent_path));
                }
            }
            kind => {
                let Some(path) = path else { return };
                let filter = match field.relation_to() {
                    Some(Relation::Many(slugs)) => {
                        let name = format!("{}_Relation", combine(parent_name, &path));
                        Some(self.relation_input(name, "_RelationTo", slugs))
                    }
                    _ => self.operators(&path, kind, field.required, parent_name),
                };
                if let Some(filter) = filter {
                    into.insert(format_name(&path), InputValue::new(filter));
                }
            }
        }
    }

    fn operators(
        &mut self,
        path: &str,
        kind: &FieldKind,
        is_required: bool,
        parent_name: &str,
    ) -> Option<TypeId> {
        let json = scalar(Scalar::Json);
        let mut fields = Inputs::new();
        let mut add = |names: &[&str], type_ref: &TypeRef| {
            for name in names {
                let is_list = LISTS.contains(name);
                let type_ref = if is_list {
                    type_ref.clone().list()
                } else {
                    type_ref.clone()
                };
                fields.insert((*name).into(), InputValue::new(type_ref));
            }
        };
        match kind {
            FieldKind::Checkbox(_) => add(&EQUALITY, &scalar(Scalar::Boolean)),
            FieldKind::Code(_) | FieldKind::Textarea(_) => {
                let string = scalar(Scalar::String);
                add(&EQUALITY, &string);
                add(&PARTIAL, &string);
            }
            FieldKind::Date(_) => {
                let date = scalar(Scalar::DateTime);
                add(&EQUALITY, &date);
                add(&COMPARISON, &date);
                add(&["like"], &date);
            }
            FieldKind::Email(_) | FieldKind::Text(_) => {
                let text = scalar(if matches!(kind, FieldKind::Email(_)) {
                    Scalar::EmailAddress
                } else {
                    Scalar::String
                });
                add(&EQUALITY, &text);
                add(&PARTIAL, &text);
                add(&LISTS, &text);
            }
            FieldKind::Json(_) => {
                add(&EQUALITY, &json);
                add(&PARTIAL, &json);
                add(&GEO_JSON, &json);
            }
            FieldKind::Number(_) => {
                let number = scalar(if path == "id" {
                    Scalar::Int
                } else {
                    Scalar::Float
                });
                add(&EQUALITY, &number);
                add(&COMPARISON, &number);
            }
            FieldKind::Point(_) => {
                let point = scalar(Scalar::Float).list();
                let geo_json = named(self.geo_json());
                add(&EQUALITY, &point);
                add(&COMPARISON, &point);
                add(&["near"], &point);
                add(&GEO_JSON, &geo_json);
            }
            FieldKind::Radio(kind) => {
                let options = named(self.where_enum(parent_name, path, &kind.options));
                add(&EQUALITY, &options);
                add(&PARTIAL, &options);
            }
            FieldKind::Select(kind) => {
                let options = named(self.where_enum(parent_name, path, &kind.options));
                add(&EQUALITY, &options);
                add(&LISTS, &options);
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                add(&EQUALITY, &json);
                add(&LISTS, &json);
                let has_many = match kind {
                    FieldKind::Relationship(kind) => kind.has_many,
                    FieldKind::Upload(kind) => kind.has_many,
                    _ => false,
                };
                if has_many {
                    add(&["contains"], &json);
                }
            }
            FieldKind::RichText(_) => {
                add(&EQUALITY, &json);
                add(&PARTIAL, &json);
            }
            _ => return None,
        }
        if !is_required {
            add(&["exists"], &scalar(Scalar::Boolean));
        }
        Some(self.input(format!("{}_operator", combine(parent_name, path)), fields))
    }

    fn where_enum(&mut self, parent_name: &str, path: &str, options: &[SelectOption]) -> TypeId {
        let name = format!("{}_Input", combine(parent_name, path));
        if let Some(id) = self.where_enums.get(&name) {
            return *id;
        }
        let id = self.enumeration(&name, options.iter().map(SelectOption::value));
        self.where_enums.insert(name, id);
        id
    }

    fn geo_json(&mut self) -> TypeId {
        if let Some(id) = self.geo_json {
            return id;
        }
        let fields = Inputs::from([
            ("type".into(), InputValue::new(Scalar::String)),
            ("coordinates".into(), InputValue::new(Scalar::Json)),
        ]);
        let id = self.input("GeoJSONObject", fields);
        self.geo_json = Some(id);
        id
    }
}
