use std::{fs, path::Path};

use cargohold_contracts::{
    Command, CommandInput, Document, Error, InputParser, Result, Value, js_number, json,
};

use cargohold_fields::js::to_number;

use crate::failure::Failure;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Parse {
    Choices(Vec<String>),
    Number,
    Text,
    With(InputParser),
}

#[derive(Clone, Debug)]
pub(crate) struct Input {
    pub field: String,
    pub flags: String,
    pub description: String,
    pub is_hidden: bool,
    pub is_list: bool,
    pub parse: Parse,
}

impl Input {
    pub fn option(field: &str, flags: &str, description: &str) -> Self {
        Self {
            field: field.into(),
            flags: flags.into(),
            description: description.into(),
            is_hidden: false,
            is_list: flags.ends_with("...>"),
            parse: Parse::Text,
        }
    }

    pub fn hidden(mut self, is_hidden: bool) -> Self {
        self.is_hidden = is_hidden;
        self
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.flags
            .split([' ', '|', ','])
            .filter(|part| part.starts_with('-'))
    }

    pub fn long(&self) -> Option<&str> {
        self.names().find(|name| name.starts_with("--"))
    }

    fn takes_value(&self) -> bool {
        self.flags.contains('<')
    }

    fn is_negative(&self) -> bool {
        self.long().is_some_and(|name| name.starts_with("--no-"))
    }

    fn invalid(&self, text: &str) -> String {
        match self.flags.is_empty() {
            true => format!(
                "command-argument value '{text}' is invalid for argument '{}'",
                self.field
            ),
            false => format!("option '{}' argument '{text}' is invalid", self.flags),
        }
    }

    fn read(&self, text: &str, previous: Option<&Value>) -> Result<Value, Box<Failure>> {
        let add = |values: Vec<Value>| {
            let mut all: Vec<_> = previous
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            all.extend(values);
            Value::from(all)
        };
        let value = match &self.parse {
            Parse::Text => text.into(),
            Parse::Number => number(text),
            Parse::Choices(choices) if choices.iter().any(|choice| choice == text) => text.into(),
            Parse::Choices(choices) => {
                return Err(Failure::usage(
                    "commander.invalidArgument",
                    format!(
                        "error: {}. Allowed choices are {}.",
                        self.invalid(text),
                        choices.join(", ")
                    ),
                ));
            }
            Parse::With(InputParser::Boolean) => match text {
                "true" => true.into(),
                "false" => false.into(),
                _ => return Err(Error::internal("Expected true or false.").into()),
            },
            Parse::With(InputParser::FallbackLocale) if text == "false" => false.into(),
            Parse::With(InputParser::FallbackLocale) => text.into(),
            Parse::With(InputParser::Json) => json_or_file(text)?,
            Parse::With(InputParser::File) if text.starts_with(['{', '@']) => json_or_file(text)?,
            Parse::With(InputParser::File) => text.into(),
            Parse::With(InputParser::Documents) => match json_or_file(text)? {
                Value::Array(documents) => return Ok(add(documents)),
                document => return Ok(add(vec![document])),
            },
            Parse::With(InputParser::SelectedLocales) => {
                let locales = text.split(',').filter(|locale| !locale.is_empty());
                return Ok(add(locales.map(Value::from).collect()));
            }
            Parse::With(InputParser::Sort) => match previous {
                Some(Value::Array(_)) => return Ok(add(vec![text.into()])),
                Some(previous @ Value::String(_)) => json!([previous, text]),
                _ => text.into(),
            },
        };
        Ok(if self.is_list {
            add(vec![value])
        } else {
            value
        })
    }
}

fn number(text: &str) -> Value {
    let number = to_number(&text.into());
    match number.is_finite() {
        true => js_number(number),
        false => json!({ "$number": number.to_string() }),
    }
}

fn read_file(path: &str) -> Result<String> {
    fs::read_to_string(Path::new(path)).map_err(|error| {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        Error::internal(match error.kind() {
            std::io::ErrorKind::NotFound => format!(
                "ENOENT: no such file or directory, open '{}'",
                path.display()
            ),
            _ => format!("{error}, open '{}'", path.display()),
        })
    })
}

fn json_or_file(text: &str) -> Result<Value> {
    let source = match text.strip_prefix('@') {
        Some(path) => read_file(path)?,
        None => text.into(),
    };
    serde_json::from_str(&source).map_err(|error| Error::internal(error.to_string()))
}

pub(crate) fn json_input(text: &str) -> Result<Value> {
    let source = match text {
        "-" => std::io::read_to_string(std::io::stdin())?,
        text => match text.strip_prefix('@') {
            Some(path) => read_file(path)?,
            None => text.into(),
        },
    };
    serde_json::from_str(&source)
        .map_err(|error| Error::internal(format!("Could not parse --input as JSON: {error}")))
}

fn kebab_case(name: &str) -> String {
    let mut kebab = String::new();
    for char in name.chars() {
        if char.is_uppercase() && kebab.ends_with(|last: char| !last.is_uppercase()) {
            kebab.push('-');
        }
        kebab.extend(char.to_lowercase());
    }
    kebab
}

fn default_flags(field: &str, schema: &Value) -> Result<String> {
    let flag = kebab_case(field);
    let is_simple = |schema: &Value| {
        ["integer", "number", "string"]
            .iter()
            .any(|name| schema["type"] == *name)
    };
    Ok(match schema["type"].as_str() {
        Some("boolean") if schema["default"] == true => format!("--no-{flag}"),
        Some("boolean") => format!("--{flag}"),
        Some("array") if is_simple(&schema["items"]) => format!("--{flag} <{field}...>"),
        Some("integer" | "number") => format!("--{flag} <number>"),
        Some("string") => format!("--{flag} <{field}>"),
        _ => {
            return Err(Error::internal(format!(
                "Cannot infer a CLI option for input '{field}'. Configure its flags and parser."
            )));
        }
    })
}

fn describe(schema: &Value, is_required: bool) -> String {
    let default = schema.get("default");
    [
        schema["description"].as_str().map(String::from),
        is_required.then(|| "(required)".into()),
        default.map(|default| format!("(default: {default})")),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

fn parse_of(schema: &Value, input: &CommandInput) -> Parse {
    let is_number = |schema: &Value| schema["type"] == "integer" || schema["type"] == "number";
    if let Some(choices) = schema["enum"].as_array()
        && let Some(choices) = choices
            .iter()
            .map(|choice| choice.as_str().map(String::from))
            .collect()
    {
        return Parse::Choices(choices);
    }
    match input.parse {
        Some(parser) => Parse::With(parser),
        None if is_number(schema) || is_number(&schema["items"]) => Parse::Number,
        None => Parse::Text,
    }
}

pub(crate) struct Inputs {
    pub arguments: Vec<Input>,
    pub options: Vec<Input>,
}

impl Inputs {
    pub fn new(name: &str, command: &Command) -> Result<Self> {
        let empty = Document::new();
        let properties = command.schema["properties"].as_object().unwrap_or(&empty);
        let required: Vec<_> = command.schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let settings = |field: &str| command.inputs.get(field).cloned().unwrap_or_default();
        let mut arguments: Vec<_> = command
            .inputs
            .iter()
            .filter(|(_, input)| input.is_argument)
            .collect();
        arguments.sort_by_key(|(_, input)| input.position.unwrap_or(u8::MAX));
        let arguments = arguments
            .into_iter()
            .map(|(field, input)| {
                let schema = &properties[field];
                Input {
                    field: field.clone(),
                    flags: String::new(),
                    description: describe(schema, required.contains(&field.as_str())),
                    is_hidden: false,
                    is_list: schema["type"] == "array",
                    parse: parse_of(schema, input),
                }
            })
            .collect();
        let mut fields: Vec<_> = properties
            .iter()
            .filter(|(field, _)| !settings(field).is_argument)
            .collect();
        fields.sort_by_key(|(field, _)| !required.contains(&field.as_str()));
        let mut options = fields
            .into_iter()
            .map(|(field, schema)| {
                let input = settings(field);
                let flags = match &input.flags {
                    Some(flags) => flags.clone(),
                    None => default_flags(field, schema)?,
                };
                let description = describe(schema, required.contains(&field.as_str()));
                Ok(Input {
                    parse: parse_of(schema, &input),
                    ..Input::option(field, &flags, &description)
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let reserved = options.iter().map(|option| option.field.as_str());
        if let Some(reserved) = reserved
            .into_iter()
            .find(|own| ["input", "json"].contains(own))
        {
            return Err(Error::internal(format!(
                "CLI command '{name}' cannot register the reserved '--{reserved}' option."
            )));
        }
        options.push(Input::option(
            "input",
            "--input <json|@file|->",
            "Pass base command input as JSON, from a file, or from stdin; explicit arguments and options override it.",
        ));
        Ok(Self { arguments, options })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Parsed {
    pub operands: Vec<String>,
    pub unknown: Vec<String>,
    pub values: Document,
}

fn is_option(argument: &str) -> bool {
    argument.len() > 1 && argument.starts_with('-')
}

fn is_negative_number(argument: &str) -> bool {
    argument.strip_prefix('-').is_some_and(|digits| {
        digits.starts_with(|first: char| first.is_ascii_digit() || first == '.')
            && digits.parse::<f64>().is_ok()
    })
}

pub(crate) fn parse_options(
    options: &[Input],
    arguments: &[String],
    has_commands: bool,
) -> Result<Parsed, Box<Failure>> {
    let mut parsed = Parsed::default();
    let mut rest = arguments.iter().cloned();
    let mut group: Option<String> = None;
    let mut list: Option<&Input> = None;
    let find = |name: &str| {
        options
            .iter()
            .find(|option| option.names().any(|own| own == name))
    };
    while let Some(argument) = group.take().or_else(|| rest.next()) {
        let argument = argument.as_str();
        if argument == "--" {
            if parsed.unknown.is_empty() {
                parsed.operands.extend(rest);
            } else {
                parsed.unknown.push(argument.into());
                parsed.unknown.extend(rest);
            }
            break;
        }
        if let Some(option) = list {
            if !is_option(argument) || is_negative_number(argument) {
                set(&mut parsed.values, option, argument)?;
                continue;
            }
            list = None;
        }
        if let Some(option) = find(argument) {
            if option.takes_value() {
                let value = rest.next().ok_or_else(|| {
                    Failure::usage(
                        "commander.optionMissingArgument",
                        format!("error: option '{}' argument missing", option.flags),
                    )
                })?;
                set(&mut parsed.values, option, &value)?;
                list = option.is_list.then_some(option);
            } else {
                let value = !option.is_negative();
                parsed.values.insert(option.field.clone(), value.into());
            }
            continue;
        }
        let letters = argument.strip_prefix('-').unwrap_or_default();
        if let Some(letter) = letters.chars().next().filter(|letter| *letter != '-')
            && let Some(option) = find(&format!("-{letter}"))
        {
            let others = &letters[letter.len_utf8()..];
            if option.takes_value() {
                set(&mut parsed.values, option, others)?;
            } else {
                parsed.values.insert(option.field.clone(), true.into());
                group = Some(format!("-{others}"));
            }
            continue;
        }
        if argument.starts_with("--")
            && let Some((name, value)) = argument.split_once('=')
            && let Some(option) = find(name).filter(|option| option.takes_value())
        {
            set(&mut parsed.values, option, value)?;
            continue;
        }
        let is_unknown = is_option(argument) && (has_commands || !is_negative_number(argument));
        if is_unknown || !parsed.unknown.is_empty() {
            parsed.unknown.push(argument.into());
        } else {
            parsed.operands.push(argument.into());
        }
    }
    Ok(parsed)
}

fn set(values: &mut Document, option: &Input, text: &str) -> Result<(), Box<Failure>> {
    let value = option.read(text, values.get(&option.field))?;
    values.insert(option.field.clone(), value);
    Ok(())
}

pub(crate) fn parse_arguments(
    arguments: &[Input],
    command: &str,
    received: &[String],
) -> Result<Document, Box<Failure>> {
    let has_list = arguments.last().is_some_and(|argument| argument.is_list);
    if !has_list && received.len() > arguments.len() {
        let expected = arguments.len();
        let plural = if expected == 1 { "" } else { "s" };
        return Err(Failure::usage(
            "commander.excessArguments",
            format!(
                "error: too many arguments for '{command}'. Expected {expected} argument{plural} but got {}: {}.",
                received.len(),
                received.join(", ")
            ),
        ));
    }
    let mut values = Document::new();
    for (index, argument) in arguments.iter().enumerate() {
        let own = match argument.is_list {
            true => received.get(index..).unwrap_or_default(),
            false => received.get(index..=index).unwrap_or_default(),
        };
        for text in own {
            let value = argument.read(text, values.get(&argument.field))?;
            values.insert(argument.field.clone(), value);
        }
    }
    Ok(values)
}
