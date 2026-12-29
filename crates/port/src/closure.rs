use oxc::ast::{
    AstKind,
    ast::{ArrowFunctionBody, ChainElement, Expression, LogicalOperator, Statement},
};
use serde_json::Value;

use crate::{
    emit::filter,
    graph::{Node, NodeKind},
    json::{key, literal},
    project::{FileId, Project, Resolved, SiteId},
    rust::{json, quote},
    shapes::Signature,
    translate::VALIDATORS,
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

pub fn default_validator(node: &Node, signature: &Signature) -> Option<String> {
    let NodeKind::Function {
        name,
        source: Some(source),
        ..
    } = &node.kind
    else {
        return None;
    };
    let is_own = node.site.is_none() && source.contains("validation:");
    (is_own && signature.args == "ValidateArgs" && VALIDATORS.contains(&name.as_str()))
        .then(|| format!("|args: ValidateArgs| validity(args.valid_{name}(&args.value))"))
}

enum Text {
    Literal(String),
    Variable(String),
    Other,
}

fn text(project: &Project<'_>, file: FileId, expression: &Expression<'_>) -> Text {
    let expression = expression.get_inner_expression();
    if let Some(name) = variable(expression) {
        return Text::Variable(variable_or_empty(name));
    }
    match expression {
        Expression::LogicalExpression(logical)
            if matches!(
                logical.operator,
                LogicalOperator::Or | LogicalOperator::Coalesce
            ) =>
        {
            let is_or = logical.operator == LogicalOperator::Or;
            let right = text(project, file, &logical.right);
            if let (Text::Literal(default), Some(name)) = (&right, variable(&logical.left))
                && default.is_empty()
            {
                return Text::Variable(variable_or_empty(name));
            }
            let Some(left) = optional(&logical.left) else {
                return Text::Other;
            };
            let right = match (right, optional(&logical.right)) {
                (Text::Literal(default), _) => quote(&default),
                (_, Some(right)) => right,
                (Text::Variable(right), _) => right,
                (Text::Other, _) => return Text::Other,
            };
            let method = if is_or { "truthy_or" } else { "defined_or" };
            Text::Variable(format!("{left}.{method}({right}).to_text()"))
        }
        Expression::TemplateLiteral(template) if !template.expressions.is_empty() => {
            let mut format = String::new();
            let mut arguments = Vec::new();
            for (at, part) in template.quasis.iter().enumerate() {
                let Some(part) = part.value.cooked.as_ref().and_then(|part| part.as_str()) else {
                    return Text::Other;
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
                    Some(Text::Other) => return Text::Other,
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
            None => Text::Other,
        },
        Expression::StaticMemberExpression(member) => {
            let Some((file, value)) = initializer(project, file, &member.object) else {
                return Text::Other;
            };
            let Expression::ObjectExpression(object) = value.get_inner_expression() else {
                return Text::Other;
            };
            let value = object.properties.iter().rev().find_map(|property| {
                let property = property.as_property()?;
                (key(&property.key)?.as_str() == member.property.name.as_str())
                    .then_some(&property.value)
            });
            value.map_or(Text::Other, |value| text(project, file, value))
        }
        _ => match literal(expression) {
            Some(Value::String(text)) => Text::Literal(text),
            Some(Value::Number(number)) => Text::Literal(number.to_string()),
            _ => Text::Other,
        },
    }
}

pub fn initializer<'a>(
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

pub const NODE_ENV: &str = "NODE_ENV";

pub fn variable_or_empty(name: &str) -> String {
    match name {
        NODE_ENV => "node_env()".into(),
        name => format!("env::var({}).unwrap_or_default()", quote(name)),
    }
}

pub fn read_variable(name: &str) -> String {
    match name {
        NODE_ENV => "Some(node_env())".into(),
        name => format!("env::var({}).ok()", quote(name)),
    }
}

pub fn variable_text(
    project: &Project<'_>,
    file: FileId,
    expression: &Expression<'_>,
) -> Option<String> {
    match text(project, file, expression) {
        Text::Variable(text) => Some(text),
        Text::Literal(_) | Text::Other => None,
    }
}

pub fn address(project: &Project<'_>, file: FileId, expression: &Expression<'_>) -> Option<String> {
    match text(project, file, expression) {
        Text::Literal(text) => Some(quote(&text)),
        Text::Variable(text) => Some(text),
        Text::Other => None,
    }
}

fn optional(expression: &Expression<'_>) -> Option<String> {
    let expression = expression.get_inner_expression();
    let Expression::LogicalExpression(logical) = expression else {
        return Some(read_variable(variable(expression)?));
    };
    let method = match logical.operator {
        LogicalOperator::Or => "truthy_or",
        LogicalOperator::Coalesce => "defined_or",
        LogicalOperator::And => return None,
    };
    Some(format!(
        "{}.{method}({})",
        optional(&logical.left)?,
        optional(&logical.right)?
    ))
}

pub fn variable<'e>(expression: &'e Expression<'_>) -> Option<&'e str> {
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
