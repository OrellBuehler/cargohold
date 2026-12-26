use oxc::ast::ast::{
    ArrayExpressionElement, CallExpression, Expression, NewExpression, ObjectExpression,
};

use super::{
    Kind, Output, Part, Result, TOOL_RESPONSE, Term, Translator, callbacks::only_expressions, part,
    stop, values::Property,
};
use crate::{project::FileId, rust::quote};

type Parts<'e, 'a> = Vec<(String, &'e Expression<'a>)>;

impl<'a> Translator<'_, 'a> {
    pub fn answer(&mut self, object: &ObjectExpression<'a>, output: Output) -> Result<String> {
        let mut base = None;
        let mut parts = Vec::new();
        for property in self.properties(object)? {
            match property {
                Property::Value(key, value) => parts.push((key, value)),
                Property::Spread(value) if base.is_none() && parts.is_empty() => {
                    let term = self.value(value)?;
                    match (output, term.kind) {
                        (Output::Tool, Kind::Fields(TOOL_RESPONSE)) => base = Some(term.code),
                        _ => return stop("returns an object with other properties"),
                    }
                }
                _ => return stop("returns an object with other properties"),
            }
        }
        match (output, base) {
            (Output::Tool, Some(base)) => self.changed_response(&base, parts),
            (Output::Tool, None) => self.tool_response(parts),
            (Output::Prompt, _) => {
                let [(key, list)] = parts.as_slice() else {
                    return stop("returns more than `messages`");
                };
                match (key.as_str(), self.messages(list)?) {
                    ("messages", Some(code)) => Ok(code),
                    ("messages", None) => {
                        let list = self.listed_as(list)?;
                        Ok(format!("PromptResponse {{ messages: {list} }}"))
                    }
                    _ => stop(format!("returns `{key}`")),
                }
            }
            _ => {
                let [(key, list)] = parts.as_slice() else {
                    return stop("returns more than `contents`");
                };
                match (key.as_str(), self.contents(list)?) {
                    ("contents", Some(code)) => Ok(code),
                    ("contents", None) => {
                        let list = self.listed_as(list)?;
                        Ok(format!("ResourceResponse {{ contents: {list} }}"))
                    }
                    _ => stop(format!("returns `{key}`")),
                }
            }
        }
    }

    pub fn listed_as(&mut self, list: &Expression<'a>) -> Result<String> {
        let term = self.value(list)?;
        Ok(format!("list_of({})", self.by_reference(&term)?))
    }

    fn owned_text(&mut self, text: &Expression<'a>) -> Result<String> {
        let term = self.value(text)?;
        match term.constant.as_str() {
            Some(text) => Ok(quote(text)),
            None => self.string(&term),
        }
    }

    fn items<'e>(
        &mut self,
        list: &'e Expression<'a>,
        names: &[&str],
    ) -> Result<Option<Vec<Vec<&'e Expression<'a>>>>> {
        let Expression::ArrayExpression(list) = list.get_inner_expression() else {
            return Ok(None);
        };
        let mut items = Vec::new();
        for item in &list.elements {
            let object = match item {
                ArrayExpressionElement::SpreadElement(_) => None,
                item => item.as_expression().map(Expression::get_inner_expression),
            };
            let Some(Expression::ObjectExpression(object)) = object else {
                return Ok(None);
            };
            let mut own: Parts = Vec::new();
            for property in self.properties(object)? {
                match property {
                    Property::Value(key, value) => own.push((key, value)),
                    _ => return Ok(None),
                }
            }
            let find = |name: &&str| Some(own.iter().find(|(key, _)| key == name)?.1);
            match names.iter().map(find).collect::<Option<Vec<_>>>() {
                Some(values) if own.len() == names.len() => items.push(values),
                _ => return Ok(None),
            }
        }
        Ok((!items.is_empty()).then_some(items))
    }

    fn is_text(&mut self, kind: &Expression<'a>) -> bool {
        matches!(kind.get_inner_expression(), Expression::StringLiteral(kind) if kind.value == "text")
    }

    fn tool_response(&mut self, parts: Parts<'_, 'a>) -> Result<String> {
        let content = parts.iter().find(|(key, _)| key == "content");
        let texts = match content {
            Some((_, content)) => self.items(content, &["type", "text"])?,
            None => None,
        };
        let texts = texts.filter(|items| items.iter().all(|item| self.is_text(item[0])));
        let mut code = match (texts, content) {
            (Some(items), _) => {
                let mut code = String::from("ToolResponse");
                for (at, item) in items.iter().enumerate() {
                    let method = if at == 0 { "::text" } else { ".and_text" };
                    code.push_str(&format!("{method}({})", self.owned_text(item[1])?));
                }
                code
            }
            (None, Some((_, content))) => {
                let list = self.listed_as(content)?;
                format!("ToolResponse {{ content: {list}, ..ToolResponse::default() }}")
            }
            (None, None) => "ToolResponse::default()".into(),
        };
        for (key, value) in &parts {
            let setter = match key.as_str() {
                "content" => continue,
                "doc" => {
                    let term = self.value(value)?;
                    format!("doc({})", self.document(&term)?)
                }
                "isError" => format!("is_error({})", self.condition(value)?.into_code()),
                "structuredContent" => {
                    let term = self.value(value)?;
                    format!("structured_content({})", self.json(&term, true)?)
                }
                _ => return stop(format!("returns `{key}`")),
            };
            code.push_str(&format!(".{setter}"));
        }
        Ok(code)
    }

    fn changed_response(&mut self, base: &str, parts: Parts<'_, 'a>) -> Result<String> {
        let mut own = Vec::new();
        for (key, value) in parts {
            own.push(match key.as_str() {
                "content" => format!("content: {}", self.listed_as(value)?),
                "isError" => format!("is_error: Some({})", self.condition(value)?.into_code()),
                "structuredContent" => {
                    let term = self.value(value)?;
                    format!("structured_content: {}", self.json_option(&term, true)?)
                }
                _ => return stop(format!("returns `{key}`")),
            });
        }
        Ok(match own.is_empty() {
            true => base.into(),
            false => format!("ToolResponse {{ {}, ..{base} }}", own.join(", ")),
        })
    }

    fn messages(&mut self, list: &Expression<'a>) -> Result<Option<String>> {
        let Some(items) = self.items(list, &["role", "content"])? else {
            return Ok(None);
        };
        let mut code = String::from("PromptResponse::new()");
        for item in items {
            let (Expression::StringLiteral(role), Expression::ObjectExpression(content)) = (
                item[0].get_inner_expression(),
                item[1].get_inner_expression(),
            ) else {
                return Ok(None);
            };
            let role = role.value.as_str().unwrap_or_default();
            let content = self.properties(content)?;
            let (mut text, mut is_text) = (None, content.len() == 2);
            for property in content {
                match property {
                    Property::Value(key, value) if key == "type" => {
                        is_text &= self.is_text(value);
                    }
                    Property::Value(key, value) if key == "text" => text = Some(value),
                    _ => return Ok(None),
                }
            }
            let Some(text) = text.filter(|_| is_text && matches!(role, "assistant" | "user"))
            else {
                return Ok(None);
            };
            code.push_str(&format!(".{role}({})", self.owned_text(text)?));
        }
        Ok(Some(code))
    }

    fn contents(&mut self, list: &Expression<'a>) -> Result<Option<String>> {
        let Some(items) = self.items(list, &["uri", "text"])? else {
            return Ok(None);
        };
        let mut code = String::from("ResourceResponse");
        for (at, item) in items.iter().enumerate() {
            let method = if at == 0 { "::text" } else { ".and_text" };
            let (uri, text) = (self.owned_text(item[0])?, self.owned_text(item[1])?);
            let uri = match uri.strip_suffix(".to_string()") {
                Some(own) if at + 1 == items.len() => own.into(),
                Some(own) => format!("{own}.as_str()"),
                None => uri,
            };
            code.push_str(&format!("{method}({uri}, {text})"));
        }
        Ok(Some(code))
    }

    pub fn stripe_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let mut path = Vec::new();
        let mut place = &call.callee;
        let client = loop {
            let Some(Part::Static(member)) = part(place) else {
                return Ok(None);
            };
            path.insert(0, member.property.name.as_str());
            place = &member.object;
            let is_client = path.len() > 1 && !matches!(part(place), Some(Part::Call(_)));
            if is_client
                && let Ok(term) = self.try_out(|own| own.value(place))
                && term.kind == Kind::Stripe
            {
                break term;
            }
        };
        let Some(arguments) = only_expressions(&call.arguments) else {
            return stop("spreads a list");
        };
        let mut given = Vec::new();
        for argument in arguments {
            let term = self.value(argument)?;
            given.push(match (path[0], term.kind) {
                ("webhooks", Kind::Text) if term.is_place => format!("&{}", term.code),
                ("webhooks", _) => format!("&{}", self.text(&term)?),
                _ => self.stripe_argument(&term)?,
            });
        }
        let given = given.join(", ");
        match path.as_slice() {
            ["webhooks", "constructEvent"] => {
                self.must_throw()?;
                let code = format!("Stripe::construct_event({given})?");
                Ok(Some(Term::new(code, Kind::Item)))
            }
            ["webhooks", ..] => stop(format!("calls {}", self.snippet(&call.callee))),
            path => {
                let path = quote(&path.join("."));
                let code = format!("{}.call({path}, [{given}])", client.code);
                self.wait(&code, Kind::Item).map(Some)
            }
        }
    }

    pub fn is_stripe(&self, file: FileId, callee: &Expression<'a>) -> bool {
        self.imported_in(file, callee)
            .is_some_and(|(package, name)| {
                package == "stripe" && matches!(&*name, "default" | "Stripe")
            })
    }

    pub fn new_stripe(&mut self, new: &NewExpression<'a>) -> Result<Term> {
        let arguments = only_expressions(&new.arguments).unwrap_or_default();
        let [key, options @ ..] = arguments.as_slice() else {
            return stop("makes a Stripe client without a key");
        };
        let key = self.value(key)?;
        let mut code = match (key.kind, key.is_place) {
            (Kind::Text, true) => format!("Stripe::new(&{})", key.code),
            _ => format!("Stripe::new(&{})", self.text(&key)?),
        };
        if let [options] = options {
            let Expression::ObjectExpression(options) = options.get_inner_expression() else {
                return stop("makes a Stripe client with computed options");
            };
            for option in self.properties(options)? {
                match option {
                    Property::Value(key, value) if key == "apiVersion" => {
                        let version = self.value(value)?;
                        let Some(version) = version.constant.as_str() else {
                            return stop("makes a Stripe client with a computed version");
                        };
                        code.push_str(&format!(".api_version({})", quote(version)));
                    }
                    Property::Value(key, _) if matches!(&*key, "appInfo" | "typescript") => {}
                    _ => return stop("makes a Stripe client with other options"),
                }
            }
        }
        Ok(Term::new(code, Kind::Stripe))
    }

    fn stripe_argument(&mut self, term: &Term) -> Result<String> {
        Ok(match term.kind {
            Kind::Bool | Kind::Integer | Kind::Text => format!("Value::from({})", term.code),
            Kind::Constant => super::values::constant_value(&term.constant),
            Kind::Item if !term.is_place => term.code.clone(),
            _ => format!("{}.unwrap_or_default()", self.json_option(term, false)?),
        })
    }
}
