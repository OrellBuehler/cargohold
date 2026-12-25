use cargohold_contracts::{Value, js_number_to_string};
use indexmap::IndexMap;

use super::{InputValue, Scalar, Schema, Type, TypeKind, TypeRef};
use crate::language::{block_string, print_string};

const DEFAULT_DEPRECATION_REASON: &str = "No longer supported";

impl Schema {
    pub fn print(&self) -> String {
        let types: Vec<String> = self
            .names()
            .values()
            .map(|id| self.get(*id))
            .filter(|kind| !kind.name.starts_with("__") && !is_specified_scalar(kind))
            .map(|kind| self.print_type(kind))
            .collect();
        types.join("\n\n")
    }

    fn print_type(&self, printed: &Type) -> String {
        let description = print_description(printed.description.as_deref(), "", true);
        let name = &printed.name;
        let body = match &printed.kind {
            TypeKind::Scalar(scalar) => {
                let url = scalar
                    .specified_by()
                    .map(|url| format!(" @specifiedBy(url: {})", print_string(url)))
                    .unwrap_or_default();
                format!("scalar {name}{url}")
            }
            TypeKind::Enum(values) => {
                let values = values.iter().enumerate().map(|(index, (name, value))| {
                    print_description(value.description.as_deref(), "  ", index == 0)
                        + "  "
                        + name
                        + &print_deprecated(value.deprecation.as_deref())
                });
                format!("enum {name}{}", print_block(values))
            }
            TypeKind::Object { fields, .. } => {
                let fields = fields.iter().enumerate().map(|(index, (name, field))| {
                    print_description(field.description.as_deref(), "  ", index == 0)
                        + "  "
                        + name
                        + &self.print_args(&field.args, "  ")
                        + ": "
                        + &self.describe(&field.type_ref)
                        + &print_deprecated(field.deprecation.as_deref())
                });
                format!("type {name}{}", print_block(fields))
            }
            TypeKind::Union { types, .. } => {
                let names: Vec<&str> = types.iter().map(|id| self.get(*id).name.as_str()).collect();
                format!("union {name} = {}", names.join(" | "))
            }
            TypeKind::Input(fields) => {
                let fields = fields.iter().enumerate().map(|(index, (name, field))| {
                    print_description(field.description.as_deref(), "  ", index == 0)
                        + "  "
                        + &self.print_input_value(name, field)
                });
                format!("input {name}{}", print_block(fields))
            }
        };
        description + &body
    }

    fn print_args(&self, args: &IndexMap<String, InputValue>, indentation: &str) -> String {
        if args.is_empty() {
            return String::new();
        }
        if args.values().all(|arg| arg.description.is_none()) {
            let args: Vec<String> = args
                .iter()
                .map(|(name, arg)| self.print_input_value(name, arg))
                .collect();
            return format!("({})", args.join(", "));
        }
        let inner = format!("  {indentation}");
        let args: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(index, (name, arg))| {
                print_description(arg.description.as_deref(), &inner, index == 0)
                    + &inner
                    + &self.print_input_value(name, arg)
            })
            .collect();
        format!("(\n{}\n{indentation})", args.join("\n"))
    }

    fn print_input_value(&self, name: &str, value: &InputValue) -> String {
        let default = value
            .default_value
            .as_ref()
            .and_then(|default| self.print_default(default, &value.type_ref))
            .map(|default| format!(" = {default}"))
            .unwrap_or_default();
        format!(
            "{name}: {}{default}{}",
            self.describe(&value.type_ref),
            print_deprecated(value.deprecation.as_deref())
        )
    }

    pub fn print_default(&self, value: &Value, type_ref: &TypeRef) -> Option<String> {
        match (type_ref, value) {
            (TypeRef::NonNull(_), Value::Null) => None,
            (TypeRef::NonNull(inner), value) => self.print_default(value, inner),
            (_, Value::Null) => Some("null".into()),
            (TypeRef::List(inner), Value::Array(items)) => {
                let items: Vec<String> = items
                    .iter()
                    .filter_map(|item| self.print_default(item, inner))
                    .collect();
                Some(format!("[{}]", items.join(", ")))
            }
            (TypeRef::List(inner), value) => self.print_default(value, inner),
            (TypeRef::Named(id), value) => match (&self.get(*id).kind, value) {
                (TypeKind::Input(fields), Value::Object(object)) => {
                    let fields: Vec<String> = fields
                        .iter()
                        .filter_map(|(name, field)| {
                            let value = self.print_default(object.get(name)?, &field.type_ref)?;
                            Some(format!("{name}: {value}"))
                        })
                        .collect();
                    Some(format!("{{{}}}", fields.join(", ")))
                }
                (TypeKind::Enum(values), value) => values
                    .iter()
                    .find(|(_, one)| one.value == *value)
                    .map(|(name, _)| name.clone()),
                (_, Value::Bool(value)) => Some(value.to_string()),
                (_, Value::Number(number)) => {
                    Some(js_number_to_string(number.as_f64().unwrap_or_default()))
                }
                (TypeKind::Scalar(Scalar::Id), Value::String(text)) if is_integer(text) => {
                    Some(text.clone())
                }
                (_, Value::String(text)) => Some(print_string(text)),
                _ => None,
            },
        }
    }
}

fn is_integer(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits == "0"
        || (digits.starts_with(|digit: char| ('1'..='9').contains(&digit))
            && digits.chars().all(|digit| digit.is_ascii_digit()))
}

fn is_specified_scalar(kind: &Type) -> bool {
    matches!(
        kind.kind,
        TypeKind::Scalar(
            Scalar::Boolean | Scalar::Float | Scalar::Id | Scalar::Int | Scalar::String
        )
    )
}

fn print_block(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.collect();
    match items.is_empty() {
        true => String::new(),
        false => format!(" {{\n{}\n}}", items.join("\n")),
    }
}

fn print_deprecated(reason: Option<&str>) -> String {
    match reason {
        None => String::new(),
        Some(DEFAULT_DEPRECATION_REASON) => " @deprecated".into(),
        Some(reason) => format!(" @deprecated(reason: {})", print_string(reason)),
    }
}

fn print_description(description: Option<&str>, indentation: &str, is_first: bool) -> String {
    let Some(description) = description else {
        return String::new();
    };
    let text = match block_string::is_printable(description) {
        true => block_string::print(description),
        false => print_string(description),
    };
    let prefix = match !indentation.is_empty() && !is_first {
        true => format!("\n{indentation}"),
        false => indentation.into(),
    };
    prefix + &text.replace('\n', &format!("\n{indentation}")) + "\n"
}
