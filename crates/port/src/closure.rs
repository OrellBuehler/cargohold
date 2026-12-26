use oxc::{
    ast::{
        AstKind,
        ast::{ArrowFunctionBody, ChainElement, Expression, LogicalOperator, Statement},
    },
    span::GetSpan,
};
use serde_json::Value;

use crate::{
    emit::filter,
    graph::{Node, NodeKind},
    json::{key, literal},
    project::{FileId, Project, Resolved, SiteId},
    rust::{json, quote},
    shapes::Signature,
};

enum Body<'e, 'a> {
    Empty,
    Value(&'e Expression<'a>),
}

fn body<'a>(project: &Project<'a>, site: SiteId) -> Option<Body<'a, 'a>> {
    let statements = match project.kind(site) {
        AstKind::ArrowFunctionExpression(arrow) => match &arrow.body {
            ArrowFunctionBody::FunctionBody(body) => &body.statements,
            body => return Some(Body::Value(body.as_expression()?)),
        },
        AstKind::Function(function) if !function.generator => &function.body.as_ref()?.statements,
        _ => return None,
    };
    match statements.as_slice() {
        [] => Some(Body::Empty),
        [Statement::ReturnStatement(statement)] => Some(match &statement.argument {
            Some(argument) => Body::Value(argument),
            None => Body::Empty,
        }),
        _ => None,
    }
}

pub fn convert(project: &Project<'_>, site: SiteId, signature: &Signature) -> Option<String> {
    let value = match body(project, site)? {
        Body::Value(expression) => literal(expression)?,
        Body::Empty => {
            let is_optional = matches!(
                signature.output,
                "()" | "FieldHookOutput"
                    | "Option<Document>"
                    | "Option<OperationArgs>"
                    | "Option<OperationResult>"
                    | "Option<AfterErrorResult>"
                    | "Option<MeResult>"
                    | "Option<Response>"
            );
            return is_optional.then(|| "|_| ()".into());
        }
    };
    let text = match (signature.output, &value) {
        ("Access" | "bool", Value::Bool(boolean)) => boolean.to_string(),
        ("Access", Value::Object(_)) => filter(&value),
        ("Validity", Value::Bool(true)) => "Validity::Valid".into(),
        ("Validity", Value::String(message)) => format!("Validity::from({})", quote(message)),
        ("String", Value::String(text)) if signature.is_sync => {
            format!("{}.to_string()", quote(text))
        }
        ("Option<String>", Value::String(text)) if signature.is_sync => {
            format!("Some({}.to_string())", quote(text))
        }
        ("String" | "Option<String>", Value::String(text)) => quote(text),
        ("Value", _) if signature.is_sync => format!("json!({})", json(&value)),
        ("Value", Value::String(text)) => quote(text),
        ("Value", Value::Bool(boolean)) => boolean.to_string(),
        ("Value" | "FieldHookOutput", _) => format!("json!({})", json(&value)),
        _ => return None,
    };
    Some(format!("|_| {text}"))
}

pub fn label(node: &Node, signature: &Signature) -> Option<String> {
    let NodeKind::Function {
        source: Some(source),
        ..
    } = &node.kind
    else {
        return None;
    };
    if signature.args != "I18n" {
        return None;
    }
    let source: String = source.split_whitespace().collect();
    let key = source
        .strip_prefix("({t})=>t(")?
        .strip_suffix(')')?
        .trim_matches(['"', '\'']);
    key.chars()
        .all(|letter| letter.is_alphanumeric() || letter == ':')
        .then(|| format!("|i18n: I18n| i18n.t({})", quote(key)))
}

pub enum Environment {
    Unused,
    Variable(String),
    Unclear,
}

pub fn environment(
    project: &Project<'_>,
    file: FileId,
    expression: &Expression<'_>,
) -> Environment {
    match text(project, file, expression) {
        Text::Variable(text) => Environment::Variable(text),
        Text::Literal(_) => Environment::Unused,
        Text::Other(true) => Environment::Unclear,
        Text::Other(false) => Environment::Unused,
    }
}

enum Text {
    Literal(String),
    Variable(String),
    Other(bool),
}

fn text(project: &Project<'_>, file: FileId, expression: &Expression<'_>) -> Text {
    let expression = expression.get_inner_expression();
    if let Some(name) = variable(expression) {
        return Text::Variable(variable_or_empty(name));
    }
    let source = expression.span().source_text(project.files[file].source);
    let other = Text::Other(source.contains("process.env"));
    match expression {
        Expression::LogicalExpression(logical)
            if matches!(
                logical.operator,
                LogicalOperator::Or | LogicalOperator::Coalesce
            ) =>
        {
            let Some(names) = variables(&logical.left) else {
                return other;
            };
            let default = match text(project, file, &logical.right) {
                Text::Literal(text) => format!("{}.into()", quote(&text)),
                Text::Variable(text) => text,
                Text::Other(_) => return other,
            };
            Text::Variable(match default == "\"\".into()" {
                true => format!("{names}.unwrap_or_default()"),
                false => format!("{names}.unwrap_or_else(|_| {default})"),
            })
        }
        Expression::TemplateLiteral(template) if !template.expressions.is_empty() => {
            let mut format = String::new();
            let mut arguments = Vec::new();
            for (at, part) in template.quasis.iter().enumerate() {
                let Some(part) = part.value.cooked.as_ref().and_then(|part| part.as_str()) else {
                    return other;
                };
                format.push_str(&part.replace('{', "{{").replace('}', "}}"));
                match template
                    .expressions
                    .get(at)
                    .map(|part| text(project, file, part))
                {
                    Some(Text::Literal(text)) => {
                        format.push_str(&text.replace('{', "{{").replace('}', "}}"));
                    }
                    Some(Text::Variable(text)) => {
                        format.push_str("{}");
                        arguments.push(text);
                    }
                    Some(Text::Other(_)) => return other,
                    None => {}
                }
            }
            match arguments.is_empty() {
                true => Text::Literal(format.replace("{{", "{").replace("}}", "}")),
                false => Text::Variable(format!(
                    "format!({}, {})",
                    quote(&format),
                    arguments.join(", ")
                )),
            }
        }
        Expression::Identifier(_) => match initializer(project, file, expression) {
            Some((file, value)) => text(project, file, value),
            None => other,
        },
        Expression::StaticMemberExpression(member) => {
            let Some((file, value)) = initializer(project, file, &member.object) else {
                return other;
            };
            let Expression::ObjectExpression(object) = value.get_inner_expression() else {
                return other;
            };
            let value = object.properties.iter().rev().find_map(|property| {
                let property = property.as_property()?;
                (key(&property.key)?.as_str() == member.property.name.as_str())
                    .then_some(&property.value)
            });
            value.map_or(other, |value| text(project, file, value))
        }
        _ => match literal(expression) {
            Some(Value::String(text)) => Text::Literal(text),
            Some(Value::Number(number)) => Text::Literal(number.to_string()),
            _ => other,
        },
    }
}

fn initializer<'a>(
    project: &Project<'a>,
    file: FileId,
    expression: &Expression<'_>,
) -> Option<(FileId, &'a Expression<'a>)> {
    let Expression::Identifier(identifier) = expression.get_inner_expression() else {
        return None;
    };
    let scoping = project.files[file].semantic.scoping();
    let symbol = scoping
        .get_reference(identifier.reference_id())
        .symbol_id()?;
    match project.resolve(file, symbol) {
        Resolved::Local(file, symbol) => Some((file, project.files[file].initializer(symbol)?)),
        _ => None,
    }
}

pub fn variable_or_empty(name: &str) -> String {
    format!("env::var({}).unwrap_or_default()", quote(name))
}

pub fn address(project: &Project<'_>, file: FileId, expression: &Expression<'_>) -> Option<String> {
    match text(project, file, expression) {
        Text::Literal(text) => Some(quote(&text)),
        Text::Variable(text) => Some(text),
        Text::Other(_) => None,
    }
}

fn variables(expression: &Expression<'_>) -> Option<String> {
    match expression.get_inner_expression() {
        Expression::LogicalExpression(logical) => Some(format!(
            "{}.or_else(|_| {})",
            variables(&logical.left)?,
            variables(&logical.right)?
        )),
        expression => Some(format!("env::var({})", quote(variable(expression)?))),
    }
}

fn variable<'e>(expression: &'e Expression<'_>) -> Option<&'e str> {
    let member = match expression {
        Expression::StaticMemberExpression(member) => member,
        Expression::ChainExpression(chain) => match &chain.expression {
            ChainElement::StaticMemberExpression(member) => member,
            _ => return None,
        },
        _ => return None,
    };
    let Expression::StaticMemberExpression(environment) = member.object.get_inner_expression()
    else {
        return None;
    };
    let Expression::Identifier(process) = environment.object.get_inner_expression() else {
        return None;
    };
    (process.name == "process" && environment.property.name == "env")
        .then_some(member.property.name.as_str())
}
