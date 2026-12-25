use cargohold_contracts::{Document, Value, js_date_string, js_number};
use cargohold_fields::{js::to_number, parse_date};
use indexmap::IndexMap;

use super::EnumValue;
use crate::{
    error::{GraphqlError, Result},
    language::{
        ast::{ValueKind, ValueNode},
        print_value,
    },
    text::{did_you_mean, inspect, suggestions},
};

const JSON_URL: &str = "http://www.ecma-international.org/publications/files/ECMA-ST/ECMA-404.pdf";
const EMAIL_URL: &str = "https://html.spec.whatwg.org/multipage/input.html#valid-e-mail-address";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scalar {
    Any,
    Boolean,
    DateTime,
    EmailAddress,
    Float,
    Id,
    Int,
    Json,
    JsonObject,
    String,
}

pub enum LiteralError {
    Reported(GraphqlError),
    Described(String),
    Unknown,
}

impl From<GraphqlError> for LiteralError {
    fn from(error: GraphqlError) -> Self {
        Self::Reported(error)
    }
}

fn is_whole(number: f64) -> bool {
    number.is_finite() && number.fract() == 0.0
}

fn is_int(number: f64) -> bool {
    (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&number)
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}

impl Scalar {
    pub fn name(self) -> &'static str {
        match self {
            Scalar::Any => "",
            Scalar::Boolean => "Boolean",
            Scalar::DateTime => "DateTime",
            Scalar::EmailAddress => "EmailAddress",
            Scalar::Float => "Float",
            Scalar::Id => "ID",
            Scalar::Int => "Int",
            Scalar::Json => "JSON",
            Scalar::JsonObject => "JSONObject",
            Scalar::String => "String",
        }
    }

    pub fn description(self) -> Option<&'static str> {
        Some(match self {
            Scalar::Any => return None,
            Scalar::Boolean => "The `Boolean` scalar type represents `true` or `false`.",
            Scalar::DateTime => {
                "A date-time string at UTC, such as 2007-12-03T10:15:30Z, compliant with the `date-time` format outlined in section 5.6 of the RFC 3339 profile of the ISO 8601 standard for representation of dates and times using the Gregorian calendar."
            }
            Scalar::EmailAddress => {
                "A field whose value conforms to the standard internet email address format as specified in HTML Spec: https://html.spec.whatwg.org/multipage/input.html#valid-e-mail-address."
            }
            Scalar::Float => {
                "The `Float` scalar type represents signed double-precision fractional values as specified by [IEEE 754](https://en.wikipedia.org/wiki/IEEE_floating_point)."
            }
            Scalar::Id => {
                "The `ID` scalar type represents a unique identifier, often used to refetch an object or as key for a cache. The ID type appears in a JSON response as a String; however, it is not intended to be human-readable. When expected as an input type, any string (such as `\"4\"`) or integer (such as `4`) input value will be accepted as an ID."
            }
            Scalar::Int => {
                "The `Int` scalar type represents non-fractional signed whole numeric values. Int can represent values between -(2^31) and 2^31 - 1."
            }
            Scalar::Json => {
                "The `JSON` scalar type represents JSON values as specified by [ECMA-404](http://www.ecma-international.org/publications/files/ECMA-ST/ECMA-404.pdf)."
            }
            Scalar::JsonObject => {
                "The `JSONObject` scalar type represents JSON objects as specified by [ECMA-404](http://www.ecma-international.org/publications/files/ECMA-ST/ECMA-404.pdf)."
            }
            Scalar::String => {
                "The `String` scalar type represents textual data, represented as UTF-8 character sequences. The String type is most often used by GraphQL to represent free-form human-readable text."
            }
        })
    }

    pub fn specified_by(self) -> Option<&'static str> {
        match self {
            Scalar::EmailAddress => Some(EMAIL_URL),
            Scalar::Json | Scalar::JsonObject => Some(JSON_URL),
            _ => None,
        }
    }

    pub fn serialize(self, value: &Value) -> Result<Value> {
        let fail = |message: String| Err(GraphqlError::new(message));
        match self {
            Scalar::Any | Scalar::Json => Ok(value.clone()),
            Scalar::Boolean => match value {
                Value::Bool(_) => Ok(value.clone()),
                Value::Number(_) => Ok((number(value) != Some(0.0)).into()),
                _ => fail(format!(
                    "Boolean cannot represent a non boolean value: {}",
                    inspect(value)
                )),
            },
            Scalar::DateTime => match value {
                Value::String(text) => read_date_time(text),
                Value::Number(_) => {
                    Ok(js_date_string(number(value).unwrap_or_default() as i64).into())
                }
                _ => fail(format!(
                    "DateTime cannot be serialized from a non string, non numeric or non Date type {value}"
                )),
            },
            Scalar::EmailAddress => read_email(value),
            Scalar::Float => match output_number(value) {
                Some(number) if number.is_finite() => Ok(js_number(number)),
                _ => fail(format!(
                    "Float cannot represent non numeric value: {}",
                    inspect(value)
                )),
            },
            Scalar::Id => match value {
                Value::String(_) => Ok(value.clone()),
                Value::Number(_) if number(value).is_some_and(is_whole) => {
                    Ok(inspect(value).into())
                }
                _ => fail(format!("ID cannot represent value: {}", inspect(value))),
            },
            Scalar::Int => match output_number(value) {
                Some(number) if is_whole(number) => match is_int(number) {
                    true => Ok(js_number(number)),
                    false => fail(format!(
                        "Int cannot represent non 32-bit signed integer value: {}",
                        inspect(value)
                    )),
                },
                _ => fail(format!(
                    "Int cannot represent non-integer value: {}",
                    inspect(value)
                )),
            },
            Scalar::JsonObject => read_object(value).map_err(GraphqlError::new),
            Scalar::String => match value {
                Value::String(_) => Ok(value.clone()),
                Value::Bool(value) => Ok(value.to_string().into()),
                Value::Number(_) => Ok(inspect(value).into()),
                _ => fail(format!("String cannot represent value: {}", inspect(value))),
            },
        }
    }

    pub fn parse_value(self, value: &Value) -> Result<Value, LiteralError> {
        let fail = |message: String| Err(GraphqlError::new(message).into());
        match self {
            Scalar::Any | Scalar::Json => Ok(value.clone()),
            Scalar::Boolean => match value {
                Value::Bool(_) => Ok(value.clone()),
                _ => fail(format!(
                    "Boolean cannot represent a non boolean value: {}",
                    inspect(value)
                )),
            },
            Scalar::DateTime => match value {
                Value::String(text) => Ok(read_date_time(text)?),
                _ => fail(format!(
                    "DateTime cannot represent non string or Date type {value}"
                )),
            },
            Scalar::EmailAddress => Ok(read_email(value)?),
            Scalar::Float => match value {
                Value::Number(_) => Ok(value.clone()),
                _ => fail(format!(
                    "Float cannot represent non numeric value: {}",
                    inspect(value)
                )),
            },
            Scalar::Id => match value {
                Value::String(_) => Ok(value.clone()),
                Value::Number(_) if number(value).is_some_and(is_whole) => {
                    Ok(inspect(value).into())
                }
                _ => fail(format!("ID cannot represent value: {}", inspect(value))),
            },
            Scalar::Int => match number(value) {
                Some(number) if is_whole(number) => match is_int(number) {
                    true => Ok(js_number(number)),
                    false => fail(format!(
                        "Int cannot represent non 32-bit signed integer value: {}",
                        inspect(value)
                    )),
                },
                _ => fail(format!(
                    "Int cannot represent non-integer value: {}",
                    inspect(value)
                )),
            },
            Scalar::JsonObject => read_object(value).map_err(LiteralError::Described),
            Scalar::String => match value {
                Value::String(_) => Ok(value.clone()),
                _ => fail(format!(
                    "String cannot represent a non string value: {}",
                    inspect(value)
                )),
            },
        }
    }

    pub fn parse_literal(
        self,
        node: &ValueNode,
        variables: Option<&Document>,
    ) -> Result<Value, LiteralError> {
        let fail = |message: String| Err(GraphqlError::new(message).at([node.position]).into());
        let at_node = |error: GraphqlError| error.at([node.position]);
        match (self, &node.kind) {
            (Scalar::Any, _) => untyped(node, variables).ok_or(LiteralError::Unknown),
            (Scalar::Boolean, ValueKind::Boolean(value)) => Ok((*value).into()),
            (Scalar::Boolean, _) => fail(format!(
                "Boolean cannot represent a non boolean value: {}",
                print_value(node)
            )),
            (Scalar::DateTime, ValueKind::String { value, .. }) => {
                Ok(read_date_time(value).map_err(at_node)?)
            }
            (Scalar::DateTime, kind) => {
                let value = match kind {
                    ValueKind::Boolean(false) => "false".into(),
                    ValueKind::Boolean(true) => "true".into(),
                    ValueKind::Int(value) | ValueKind::Float(value) | ValueKind::Enum(value) => {
                        String::from(*value)
                    }
                    _ => "false".into(),
                };
                fail(format!(
                    "DateTime cannot represent non string or Date type {value}"
                ))
            }
            (Scalar::EmailAddress, ValueKind::String { value, .. }) => {
                Ok(read_email(&value.as_str().into()).map_err(at_node)?)
            }
            (Scalar::EmailAddress, kind) => fail(format!(
                "Can only validate strings as email addresses but got a: {}",
                kind_name(kind)
            )),
            (Scalar::Float, ValueKind::Int(value) | ValueKind::Float(value)) => {
                Ok(js_number(value.parse().unwrap_or(f64::NAN)))
            }
            (Scalar::Float, _) => fail(format!(
                "Float cannot represent non numeric value: {}",
                print_value(node)
            )),
            (Scalar::Id, ValueKind::String { value, .. }) => Ok(value.as_str().into()),
            (Scalar::Id, ValueKind::Int(value)) => Ok((*value).into()),
            (Scalar::Id, _) => fail(format!(
                "ID cannot represent a non-string and non-integer value: {}",
                print_value(node)
            )),
            (Scalar::Int, ValueKind::Int(value)) => {
                let number = value.parse().unwrap_or(f64::NAN);
                if !is_int(number) {
                    return fail(format!(
                        "Int cannot represent non 32-bit signed integer value: {value}"
                    ));
                }
                Ok(js_number(number))
            }
            (Scalar::Int, _) => fail(format!(
                "Int cannot represent non-integer value: {}",
                print_value(node)
            )),
            (Scalar::JsonObject, kind) if !matches!(kind, ValueKind::Object(_)) => {
                Err(LiteralError::Described(format!(
                    "JSONObject cannot represent non-object value: {}",
                    print_value(node)
                )))
            }
            (Scalar::Json | Scalar::JsonObject, _) => {
                json(self.name(), node, variables)?.ok_or(LiteralError::Unknown)
            }
            (Scalar::String, ValueKind::String { value, .. }) => Ok(value.as_str().into()),
            (Scalar::String, _) => fail(format!(
                "String cannot represent a non string value: {}",
                print_value(node)
            )),
        }
    }
}

fn output_number(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(value) => Some(f64::from(u8::from(*value))),
        Value::Number(_) => number(value),
        Value::String(text) if !text.is_empty() => Some(to_number(value)),
        _ => None,
    }
}

fn read_object(value: &Value) -> std::result::Result<Value, String> {
    match value {
        Value::Object(_) => Ok(value.clone()),
        value => Err(cargohold_fields::js::to_text(value)),
    }
    .map_err(|value| format!("JSONObject cannot represent non-object value: {value}"))
}

fn read_date_time(text: &str) -> Result<Value> {
    let upper = text.to_uppercase();
    match is_date_time(&upper).then(|| parse_date(&upper)).flatten() {
        Some(milliseconds) => Ok(js_date_string(milliseconds).into()),
        None => Err(GraphqlError::new(format!(
            "DateTime cannot represent an invalid date-time-string {text}."
        ))),
    }
}

fn is_date_time(text: &str) -> bool {
    let shape = |text: &str, pattern: &str| {
        text.len() == pattern.len()
            && text
                .bytes()
                .zip(pattern.bytes())
                .all(|(byte, expected)| match expected {
                    b'0' => byte.is_ascii_digit(),
                    expected => byte == expected,
                })
    };
    let two = |text: &str| text.parse::<u32>().unwrap_or(u32::MAX);
    let Some((date, rest)) = text.split_at_checked(19) else {
        return false;
    };
    if !shape(date, "0000-00-00T00:00:00") {
        return false;
    }
    let year: u32 = date[..4].parse().unwrap_or_default();
    let days = match two(&date[5..7]) {
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    let is_valid = (1..=days).contains(&two(&date[8..10]))
        && two(&date[11..13]) < 24
        && two(&date[14..16]) < 60
        && two(&date[17..19]) < 60;
    let zone = match rest.strip_prefix('.') {
        Some(fraction) => {
            let zone = fraction.trim_start_matches(|digit: char| digit.is_ascii_digit());
            if zone.len() == fraction.len() {
                return false;
            }
            zone
        }
        None => rest,
    };
    let has_zone = zone == "Z"
        || ((shape(zone, "+00:00") || shape(zone, "-00:00"))
            && two(&zone[1..3]) < 24
            && two(&zone[4..6]) < 60);
    is_valid && has_zone
}

fn read_email(value: &Value) -> Result<Value> {
    let Value::String(text) = value else {
        return Err(GraphqlError::new(format!(
            "Value is not string: {}",
            cargohold_fields::js::to_text(value)
        )));
    };
    let is_local =
        |byte: u8| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte);
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    let is_valid = text.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && local.bytes().all(is_local) && domain.split('.').all(is_label)
    });
    if !is_valid {
        return Err(GraphqlError::new(format!(
            "Value is not a valid email address: {text}"
        )));
    }
    Ok(value.clone())
}

fn kind_name(kind: &ValueKind) -> &'static str {
    match kind {
        ValueKind::Variable(_) => "Variable",
        ValueKind::Int(_) => "IntValue",
        ValueKind::Float(_) => "FloatValue",
        ValueKind::String { .. } => "StringValue",
        ValueKind::Boolean(_) => "BooleanValue",
        ValueKind::Null => "NullValue",
        ValueKind::Enum(_) => "EnumValue",
        ValueKind::List(_) => "ListValue",
        ValueKind::Object(_) => "ObjectValue",
    }
}

fn json(
    type_name: &str,
    node: &ValueNode,
    variables: Option<&Document>,
) -> Result<Option<Value>, LiteralError> {
    Ok(Some(match &node.kind {
        ValueKind::Enum(_) => {
            return Err(LiteralError::Described(format!(
                "{type_name} cannot represent value: {}",
                print_value(node)
            )));
        }
        ValueKind::Boolean(value) => (*value).into(),
        ValueKind::String { value, .. } => value.as_str().into(),
        ValueKind::Int(value) | ValueKind::Float(value) => {
            js_number(value.parse().unwrap_or(f64::NAN))
        }
        ValueKind::Null => Value::Null,
        ValueKind::List(items) => items
            .iter()
            .map(|item| Ok(json(type_name, item, variables)?.unwrap_or_default()))
            .collect::<Result<_, LiteralError>>()?,
        ValueKind::Object(fields) => {
            let mut object = Document::new();
            for field in fields {
                match json(type_name, &field.value, variables)? {
                    Some(value) => object.insert(field.name.value.into(), value),
                    None => object.shift_remove(field.name.value),
                };
            }
            object.into()
        }
        ValueKind::Variable(name) => {
            return Ok(variables.and_then(|variables| variables.get(name.value).cloned()));
        }
    }))
}

fn untyped(node: &ValueNode, variables: Option<&Document>) -> Option<Value> {
    Some(match &node.kind {
        ValueKind::Boolean(value) => (*value).into(),
        ValueKind::String { value, .. } => value.as_str().into(),
        ValueKind::Enum(value) => (*value).into(),
        ValueKind::Int(value) | ValueKind::Float(value) => {
            js_number(value.parse().unwrap_or(f64::NAN))
        }
        ValueKind::Null => Value::Null,
        ValueKind::List(items) => items
            .iter()
            .map(|item| untyped(item, variables).unwrap_or_default())
            .collect(),
        ValueKind::Object(fields) => fields
            .iter()
            .filter_map(|field| Some((field.name.value.into(), untyped(&field.value, variables)?)))
            .collect::<Document>()
            .into(),
        ValueKind::Variable(name) => variables?.get(name.value)?.clone(),
    })
}

fn suggest_value(values: &IndexMap<String, EnumValue>, unknown: &str) -> String {
    let names = suggestions(unknown, values.keys().map(String::as_str));
    did_you_mean(Some("the enum value"), &names)
}

pub fn serialize_enum(
    name: &str,
    values: &IndexMap<String, EnumValue>,
    value: &Value,
) -> Result<Value> {
    values
        .iter()
        .rev()
        .find(|(_, one)| one.value == *value)
        .map(|(name, _)| name.as_str().into())
        .ok_or_else(|| {
            GraphqlError::new(format!(
                "Enum \"{name}\" cannot represent value: {}",
                inspect(value)
            ))
        })
}

pub fn parse_enum_value(
    name: &str,
    values: &IndexMap<String, EnumValue>,
    value: &Value,
) -> Result<Value> {
    let Value::String(text) = value else {
        let value = inspect(value);
        return Err(GraphqlError::new(format!(
            "Enum \"{name}\" cannot represent non-string value: {value}.{}",
            suggest_value(values, &value)
        )));
    };
    match values.get(text) {
        Some(value) => Ok(value.value.clone()),
        None => Err(GraphqlError::new(format!(
            "Value \"{text}\" does not exist in \"{name}\" enum.{}",
            suggest_value(values, text)
        ))),
    }
}

pub fn parse_enum_literal(
    name: &str,
    values: &IndexMap<String, EnumValue>,
    node: &ValueNode,
) -> Result<Value> {
    let text = print_value(node);
    let message = match &node.kind {
        ValueKind::Enum(value) => match values.get(*value) {
            Some(value) => return Ok(value.value.clone()),
            None => format!("Value \"{text}\" does not exist in \"{name}\" enum."),
        },
        _ => format!("Enum \"{name}\" cannot represent non-enum value: {text}."),
    };
    let suggestion = suggest_value(values, &text);
    Err(GraphqlError::new(message + &suggestion).at([node.position]))
}
