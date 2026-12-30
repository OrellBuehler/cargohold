use std::collections::BTreeSet;

use oxc::ast::ast::{
    ArrayExpressionElement, Expression, ObjectPropertyKind, PropertyKey, UnaryOperator,
};
use serde_json::{Map, Number, Value};

pub fn literal(expression: &Expression<'_>) -> Option<Value> {
    Some(match expression.get_inner_expression() {
        Expression::StringLiteral(string) => string.value.as_str()?.into(),
        Expression::TemplateLiteral(template) => template.single_quasi()?.as_str()?.into(),
        Expression::NumericLiteral(number) => number_value(number.value),
        Expression::BooleanLiteral(boolean) => boolean.value.into(),
        Expression::NullLiteral(_) => Value::Null,
        Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::UnaryNegation => {
            match &unary.argument {
                Expression::NumericLiteral(number) => number_value(-number.value),
                _ => return None,
            }
        }
        Expression::ArrayExpression(array) => array
            .elements
            .iter()
            .map(|element| match element {
                ArrayExpressionElement::SpreadElement(_) | ArrayExpressionElement::Elision(_) => {
                    None
                }
                element => literal(element.as_expression()?),
            })
            .collect::<Option<Vec<_>>>()?
            .into(),
        Expression::ObjectExpression(object) => {
            let mut map = Map::new();
            for property in &object.properties {
                let ObjectPropertyKind::ObjectProperty(property) = property else {
                    return None;
                };
                map.insert(key(&property.key)?, literal(&property.value)?);
            }
            map.into()
        }
        _ => return None,
    })
}

pub fn add_texts(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| add_texts(item, found)),
        Value::Object(object) => object.values().for_each(|item| add_texts(item, found)),
        Value::String(text) => {
            found.insert(text.clone());
        }
        _ => {}
    }
}

pub fn key(key: &PropertyKey<'_>) -> Option<String> {
    key.static_name()?.as_str().map(str::to_string)
}

pub fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9e15 {
        Value::from(number as i64)
    } else {
        Number::from_f64(number).map_or(Value::Null, Value::Number)
    }
}
