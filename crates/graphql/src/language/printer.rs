use std::fmt::Write;

use super::{ast::*, block_string};
use crate::text::natural_compare;

pub fn print_string(value: &str) -> String {
    let mut text = String::from("\"");
    for character in value.chars() {
        match character {
            '\u{8}' => text.push_str("\\b"),
            '\t' => text.push_str("\\t"),
            '\n' => text.push_str("\\n"),
            '\u{c}' => text.push_str("\\f"),
            '\r' => text.push_str("\\r"),
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\0'..='\u{1f}' | '\u{7f}'..='\u{9f}' => {
                let _ = write!(text, "\\u{:04X}", character as u32);
            }
            character => text.push(character),
        }
    }
    text.push('"');
    text
}

pub fn print_type(node: &TypeNode) -> String {
    match &node.kind {
        TypeNodeKind::Named(name) => (*name).into(),
        TypeNodeKind::List(inner) => format!("[{}]", print_type(inner)),
        TypeNodeKind::NonNull(inner) => format!("{}!", print_type(inner)),
    }
}

pub fn print_value(node: &ValueNode) -> String {
    let mut text = String::new();
    write_value(&mut text, node, false);
    text
}

pub fn print_sorted_value(node: &ValueNode) -> String {
    let mut text = String::new();
    write_value(&mut text, node, true);
    text
}

fn write_value(text: &mut String, node: &ValueNode, is_sorted: bool) {
    match &node.kind {
        ValueKind::Variable(name) => {
            text.push('$');
            text.push_str(name.value);
        }
        ValueKind::Int(value) | ValueKind::Float(value) | ValueKind::Enum(value) => {
            text.push_str(value);
        }
        ValueKind::String { value, block: true } => text.push_str(&block_string::print(value)),
        ValueKind::String { value, .. } => text.push_str(&print_string(value)),
        ValueKind::Boolean(value) => text.push_str(if *value { "true" } else { "false" }),
        ValueKind::Null => text.push_str("null"),
        ValueKind::List(values) => {
            text.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                write_value(text, value, is_sorted);
            }
            text.push(']');
        }
        ValueKind::Object(fields) => {
            let mut fields: Vec<&ObjectField> = fields.iter().collect();
            if is_sorted {
                fields.sort_by(|one, two| natural_compare(one.name.value, two.name.value));
            }
            text.push('{');
            for (index, field) in fields.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                text.push_str(field.name.value);
                text.push_str(": ");
                write_value(text, &field.value, is_sorted);
            }
            text.push('}');
        }
    }
}
