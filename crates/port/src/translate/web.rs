use oxc::ast::ast::{Argument, CallExpression, Expression, NewExpression};
use serde_json::Value;

use super::{
    Kind, Part, Result, Stop, Term, Translator,
    callbacks::only_expressions,
    errors::status_name,
    outputs::constant_json,
    part, snake, stop,
    values::{Property, constant_code},
};
use crate::{project::Resolved, rust::quote};

impl<'a> Translator<'_, 'a> {
    pub fn must_throw(&self) -> Result<()> {
        match self.mode.throws {
            true => Ok(()),
            false => Err(Stop::Throws),
        }
    }

    fn crypto_function(&self, callee: &Expression<'a>) -> Option<String> {
        if let Some(Part::Static(member)) = part(callee)
            && let Expression::Identifier(object) = member.object.get_inner_expression()
        {
            let scoping = self.project.files[self.file].semantic.scoping();
            let is_crypto = match scoping.get_reference(object.reference_id()).symbol_id() {
                Some(symbol) => matches!(
                    self.project.resolve(self.file, symbol),
                    Resolved::Package(package, _) if matches!(&*package, "crypto" | "node:crypto")
                ),
                None => object.name == "crypto",
            };
            return is_crypto.then(|| member.property.name.to_string());
        }
        self.package_function(callee)
    }

    pub fn web_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let first = call.arguments.first().and_then(Argument::as_expression);
        if let Some(Part::Static(callee)) = part(&call.callee)
            && let Some(term) = self.hash(callee.property.name.as_str(), &callee.object, first)?
        {
            return Ok(Some(term));
        }
        if self.is_global(&call.callee) {
            return match (self.snippet(&call.callee).as_str(), first) {
                ("`fetch`", Some(address)) => {
                    let options = call.arguments.get(1).and_then(Argument::as_expression);
                    self.fetch(address, options).map(Some)
                }
                _ => Ok(None),
            };
        }
        if let (Some("randomBytes"), Some(length)) =
            (self.crypto_function(&call.callee).as_deref(), first)
        {
            let length = self.value(length)?;
            let Some(length) = length.constant.as_u64() else {
                return stop("computes a number of random bytes");
            };
            return Ok(Some(Term::new(
                format!("random_bytes({length})"),
                Kind::Raw,
            )));
        }
        if self.crypto_function(&call.callee).as_deref() == Some("randomInt") {
            let Some(limits) = only_expressions(&call.arguments) else {
                return stop("spreads a list");
            };
            let (start, end) = match limits.as_slice() {
                [end] => ("0.0".into(), self.value(end)?),
                [start, end] => {
                    let start = self.value(start)?;
                    (self.number(&start)?, self.value(end)?)
                }
                _ => return stop("calls `randomInt` in an unusual way"),
            };
            let code = format!("random_int({start}, {})", self.number(&end)?);
            return Ok(Some(Term::new(code, Kind::Number)));
        }
        let Some(name) = self.package_function(&call.callee) else {
            return Ok(None);
        };
        let Some(first) = first else {
            return Ok(None);
        };
        match name.as_str() {
            "commitTransaction" | "initTransaction" | "killTransaction" => {
                let req = self.value(first)?;
                if req.kind != Kind::Request || !matches!(&*req.code, "args.req" | "req") {
                    return stop("starts a transaction for a computed request");
                }
                self.changes = true;
                let kind = match name.as_str() {
                    "initTransaction" => Kind::Bool,
                    _ => Kind::Undefined,
                };
                let code = format!("{}(&mut {})", snake(&name), req.code);
                self.wait(&code, kind).map(Some)
            }
            "createAuthToken"
            | "extractJWT"
            | "generateExpiredPayloadCookie"
            | "generatePayloadCookie"
            | "getFieldsToSign"
            | "jwtSign" => self.login_function(&name, first).map(Some),
            "generateCookie" => {
                let options = self.value(first)?;
                let options = self.by_reference(&options)?;
                let code = format!("generate_cookie({options})");
                Ok(Some(Term::new(code, Kind::Text)))
            }
            "getCookieExpiration" => {
                let options = self.value(first)?;
                let seconds = match self.member(&options, "seconds")? {
                    seconds if seconds.kind == Kind::Undefined => Term::constant(7200.into()),
                    seconds => seconds,
                };
                let seconds = self.number(&seconds)?;
                let code = format!("(now_ms() + {seconds} * 1000.0)");
                Ok(Some(Term::new(code, Kind::Date)))
            }
            "headersWithCors" => {
                let Expression::ObjectExpression(options) = first.get_inner_expression() else {
                    return stop("computes the headers of a response");
                };
                for property in self.properties(options)? {
                    if let Property::Value(key, value) = property
                        && key == "headers"
                    {
                        return self.value(value).map(Some);
                    }
                }
                stop("computes the headers of a response")
            }
            "parseCookies" => {
                let headers = self.value(first)?;
                match headers.kind == Kind::Headers && headers.is_place {
                    true => Ok(Some(Term::place(headers.code, Kind::Cookies))),
                    false => stop("reads the cookies of computed headers"),
                }
            }
            _ => Ok(None),
        }
    }

    fn hash(
        &mut self,
        method: &str,
        object: &Expression<'a>,
        encoding: Option<&Expression<'a>>,
    ) -> Result<Option<Term>> {
        if !matches!(method, "digest" | "toString") {
            return Ok(None);
        }
        let Some(Part::Call(call)) = part(object) else {
            return Ok(None);
        };
        let first = call.arguments.first().and_then(Argument::as_expression);
        let is_hex = match encoding {
            Some(encoding) => self.value(encoding)?.constant == "hex",
            None => false,
        };
        if method == "toString" {
            let is_random = self.crypto_function(&call.callee).as_deref() == Some("randomBytes");
            let length = match first {
                Some(length) if is_random && is_hex => self.value(length)?.constant.as_u64(),
                _ => None,
            };
            return Ok(length.map(|length| Term::new(format!("random_hex({length})"), Kind::Text)));
        }
        let (Some(Part::Static(update)), Some(content)) = (part(&call.callee), first) else {
            return Ok(None);
        };
        let Some(Part::Call(create)) = part(&update.object) else {
            return Ok(None);
        };
        let name = self.crypto_function(&create.callee);
        let mut arguments = create.arguments.iter().filter_map(Argument::as_expression);
        let (Some(name @ ("createHash" | "createHmac")), Some(algorithm)) =
            (name.as_deref(), arguments.next())
        else {
            return Ok(None);
        };
        let algorithm = self.value(algorithm)?.constant;
        let Some(algorithm @ ("md5" | "sha1" | "sha256" | "sha512")) = algorithm.as_str() else {
            return stop(format!("calls `{name}` in an unusual way"));
        };
        let content = self.content(content)?;
        let (function, content) = match (name, arguments.next()) {
            ("createHmac", Some(_)) if algorithm == "md5" => {
                return stop("signs with `md5`");
            }
            ("createHmac", Some(key)) => {
                let key = self.content(key)?;
                (format!("hmac_{algorithm}"), format!("{key}, {content}"))
            }
            _ => (algorithm.into(), content),
        };
        if is_hex && algorithm == "sha256" {
            let code = format!("{function}_hex({content})");
            return Ok(Some(Term::new(code, Kind::Text)));
        }
        let bytes = Term::new(format!("{function}({content})"), Kind::Raw);
        match encoding {
            Some(encoding) => self.bytes_as_text(&bytes, Some(encoding)).map(Some),
            None => Ok(Some(bytes)),
        }
    }

    pub fn content(&mut self, value: &Expression<'a>) -> Result<String> {
        let term = self.value(value)?;
        match term.kind {
            Kind::Raw if term.is_place => Ok(format!("&{}", term.code)),
            Kind::Raw => Ok(term.code),
            Kind::Bytes if term.constant == "utf8" => Ok(term.code),
            Kind::Bytes => self.bytes(&term),
            _ => self.by_reference(&term),
        }
    }

    pub fn is_same_secret(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        if self.crypto_function(&call.callee).as_deref() != Some("timingSafeEqual") {
            return Ok(None);
        }
        let Some([one, two]) = only_expressions(&call.arguments)
            .as_deref()
            .and_then(<[_]>::as_array)
            .copied()
        else {
            return Ok(None);
        };
        let (one, two) = (self.content(one)?, self.content(two)?);
        Ok(Some(format!("is_same_secret({one}, {two})")))
    }

    pub fn web_value(
        &mut self,
        object: &Term,
        method: &str,
        name: &Expression<'a>,
    ) -> Result<Option<Term>> {
        let (own, kind) = match (object.kind, method) {
            (Kind::Headers, "get") => ("header", Kind::Header),
            (Kind::Cookies, "get") => ("cookie", Kind::Scalar),
            (Kind::LinkParams | Kind::Params | Kind::Query, "get") => ("query_param", Kind::Scalar),
            _ => return Ok(None),
        };
        let name = self.value(name)?;
        let name = match (&name.constant, own) {
            (Value::String(name), "header") => quote(&name.to_ascii_lowercase()),
            (Value::String(name), _) => quote(name),
            (_, "header") => return stop("reads a header by a computed name"),
            _ => self.name_text(&name)?,
        };
        Ok(Some(Term::new(
            format!("{}.{own}({name})", object.code),
            kind,
        )))
    }

    pub fn new_web_value(&mut self, new: &NewExpression<'a>) -> Result<Option<Term>> {
        let first = new.arguments.first().and_then(Argument::as_expression);
        match (self.snippet(&new.callee).as_str(), first) {
            ("`Headers`", None) => Ok(Some(Term::new("HeaderMap::new()", Kind::Headers))),
            ("`Headers`", Some(values)) => {
                self.must_throw()?;
                let values = self.value(values)?;
                if values.kind == Kind::Headers {
                    return Ok(Some(Term::new(
                        format!("{}.clone()", values.code),
                        Kind::Headers,
                    )));
                }
                let values = self.by_reference(&values)?;
                Ok(Some(Term::new(
                    format!("headers({values})?"),
                    Kind::Headers,
                )))
            }
            ("`URL`", Some(address)) => match self.value(address) {
                Ok(term) if matches!(term.kind, Kind::Address | Kind::Link) => Ok(Some(term)),
                Err(stop @ Stop::Throws) => Err(stop),
                Err(_) => Ok(None),
                Ok(term) => {
                    self.must_throw()?;
                    let address = self.by_reference(&term)?;
                    let base = new.arguments.get(1).and_then(Argument::as_expression);
                    let code = match base {
                        Some(base) => {
                            let base = self.value(base)?;
                            format!("Url::based({address}, {})?", self.by_reference(&base)?)
                        }
                        None => format!("Url::new({address})?"),
                    };
                    Ok(Some(Term::new(code, Kind::Link)))
                }
            },
            _ => Ok(None),
        }
    }

    fn fetch(
        &mut self,
        address: &Expression<'a>,
        options: Option<&Expression<'a>>,
    ) -> Result<Term> {
        let address = self.value(address)?;
        let mut code = format!("Fetch::new({})", self.by_reference(&address)?);
        let options = match options.map(Expression::get_inner_expression) {
            None => Vec::new(),
            Some(Expression::ObjectExpression(options)) => self.properties(options)?,
            Some(_) => return stop("computes the options of `fetch`"),
        };
        for option in options {
            let Property::Value(key, value) = option else {
                return stop("computes the options of `fetch`");
            };
            match key.as_str() {
                "body" => {
                    let term = self.value(value)?;
                    code.push_str(&match term.kind {
                        Kind::Params => format!(".form(&{})", term.code),
                        _ => format!(".body({})", self.by_reference(&term)?),
                    });
                }
                "headers" => {
                    let Expression::ObjectExpression(headers) = value.get_inner_expression() else {
                        return stop("computes the headers of `fetch`");
                    };
                    for header in self.properties(headers)? {
                        let Property::Value(name, value) = header else {
                            return stop("computes the headers of `fetch`");
                        };
                        let value = self.value(value)?;
                        let value = self.by_reference(&value)?;
                        code.push_str(&format!(".set({}, {value})", quote(&name)));
                    }
                }
                "method" => {
                    let term = self.value(value)?;
                    code.push_str(&format!(".method({})", self.by_reference(&term)?));
                }
                "signal" => match part(value) {
                    Some(Part::Call(call))
                        if self.snippet(&call.callee) == "`AbortSignal.timeout`"
                            && call.arguments.len() == 1 =>
                    {
                        let Some(time) = call.arguments[0].as_expression() else {
                            return stop("passes `signal` to `fetch`");
                        };
                        let time = self.value(time)?;
                        code.push_str(&format!(".timeout({})", self.by_reference(&time)?));
                    }
                    _ => return stop("passes `signal` to `fetch`"),
                },
                "cache" | "next" => {}
                _ => return stop(format!("passes `{key}` to `fetch`")),
            }
        }
        self.wait(&format!("fetch({code})"), Kind::Fetched)
    }

    pub fn fetched(&mut self, object: &Term, method: &str) -> Result<Term> {
        if matches!(method, "arrayBuffer" | "bytes") {
            return Ok(Term::new(format!("{}.bytes()", object.code), Kind::Raw));
        }
        if method == "text" {
            return Ok(Term::new(format!("{}.text()", object.code), Kind::Text));
        }
        self.must_throw()?;
        Ok(Term::new(format!("{}.json()?", object.code), Kind::Item))
    }

    pub fn send_email(&mut self, object: &Term, message: &Expression<'a>) -> Result<Term> {
        let Expression::ObjectExpression(message) = message.get_inner_expression() else {
            return stop("computes an email");
        };
        let mut code = String::from("EmailMessage::default()");
        let mut parts = Vec::new();
        for option in self.properties(message)? {
            let Property::Value(key, value) = option else {
                return stop("computes an email");
            };
            let term = self.value(value)?;
            if term.kind == Kind::Undefined {
                continue;
            }
            let value = match key.as_str() {
                "bcc" | "cc" | "to" => match &term.constant {
                    Value::String(address) => format!("[{}]", quote(address)),
                    Value::Array(items) if items.iter().all(Value::is_string) => {
                        let items: Vec<String> = items.iter().map(constant_code).collect();
                        format!("[{}]", items.join(", "))
                    }
                    _ => format!("addresses({})", self.by_reference(&term)?),
                },
                "from" | "html" | "replyTo" | "subject" | "text"
                    if matches!(term.kind, Kind::Constant | Kind::Text) =>
                {
                    self.slug(&term)?
                }
                "from" | "html" | "replyTo" | "subject" | "text" => {
                    let value = self.reference(&term)?;
                    parts.push(format!("{}: {value}.string()", snake(&key)));
                    continue;
                }
                _ => return stop(format!("sends an email with `{key}`")),
            };
            code.push_str(&format!(".{}({value})", snake(&key)));
        }
        if !parts.is_empty() {
            code = format!("EmailMessage {{ {}, ..{code} }}", parts.join(", "));
        }
        self.wait(&format!("{}.send_email({code})", object.code), Kind::Item)
    }

    pub fn response_headers(&mut self, req: &Term, value: &Expression<'a>) -> Result<String> {
        if let Expression::ConditionalExpression(conditional) = value.get_inner_expression()
            && let Some(true) = self.condition(&conditional.test)?.as_constant()
        {
            return self.response_headers(req, &conditional.consequent);
        }
        if let Some(Part::Call(call)) = part(value)
            && self.package_function(&call.callee).as_deref() == Some("mergeHeaders")
        {
            let mut lines = Vec::new();
            for headers in &call.arguments {
                let Some(headers) = headers.as_expression() else {
                    return stop("computes the headers of a response");
                };
                let headers = self.value(headers)?;
                match headers.kind {
                    Kind::Headers => lines.push(format!(
                        "add_response_headers(&{}, &{});",
                        req.code, headers.code
                    )),
                    Kind::ResponseHeaders => {}
                    _ => return stop("computes the headers of a response"),
                }
            }
            return Ok(lines.join("\n"));
        }
        let headers = self.value(value)?;
        match headers.kind {
            Kind::Headers if headers.code == "HeaderMap::new()" => Ok(String::new()),
            Kind::Headers => Ok(format!(
                "add_response_headers(&{}, &{});",
                req.code, headers.code
            )),
            Kind::ResponseHeaders => Ok(String::new()),
            _ => stop("computes the headers of a response"),
        }
    }

    pub fn response_header_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Ok(None);
        };
        let [name, value] = call.arguments.as_slice() else {
            return Ok(None);
        };
        let (Some(name), Some(value)) = (name.as_expression(), value.as_expression()) else {
            return Ok(None);
        };
        let verb = match callee.property.name.as_str() {
            "append" => "add",
            "set" => "set",
            _ => return Ok(None),
        };
        let object = match self.value(&callee.object) {
            Ok(term) if term.kind == Kind::ResponseHeaders => term,
            Ok(term) if term.kind == Kind::Headers && !term.code.contains(['.', '(']) => term,
            _ => return Ok(None),
        };
        if object.code == self.root {
            return Ok(None);
        }
        self.must_throw()?;
        let (name, value) = (self.value(name)?, self.value(value)?);
        let (name, value) = (self.by_reference(&name)?, self.by_reference(&value)?);
        if object.kind == Kind::Headers {
            self.changed.insert(object.code.clone());
            return Ok(Some(format!(
                "{}.{verb}_header({name}, {value})?;",
                object.code
            )));
        }
        let req = object.code.trim_end_matches(".response_headers");
        Ok(Some(format!(
            "{verb}_response_header(&{req}, {name}, {value})?;"
        )))
    }

    pub fn response(&mut self, expression: &Expression<'a>) -> Result<String> {
        let inner = expression.get_inner_expression();
        if let Expression::AwaitExpression(awaited) = inner {
            return self.response(&awaited.argument);
        }
        if !self.mode.throws {
            return Err(Stop::Throws);
        }
        let (name, arguments) = match (inner, part(expression)) {
            (Expression::NewExpression(new), _) => (self.snippet(&new.callee), &new.arguments),
            (_, Some(Part::Call(call))) => (self.snippet(&call.callee), &call.arguments),
            _ => return stop(format!("returns {}", self.snippet(expression))),
        };
        let first = arguments.first().and_then(Argument::as_expression);
        let second = arguments.get(1).and_then(Argument::as_expression);
        match (name.as_str(), first) {
            ("`Response.json`" | "`NextResponse.json`", Some(body)) => {
                let body = self.value(body)?;
                let body = match body.kind {
                    Kind::Constant => format!("&{}", constant_json(&body.constant)),
                    Kind::Fields(_) if self.reference(&body).is_ok() => format!("&{}", body.code),
                    Kind::Json if !body.is_place => body.code,
                    _ => format!("&{}", self.reference(&body)?),
                };
                let (status, headers) = self.response_options(second)?;
                Ok(format!("json_response({status}, {body}){headers}"))
            }
            ("`Response.redirect`" | "`NextResponse.redirect`", Some(address)) => {
                let address = self.value(address)?;
                let address = self.by_reference(&address)?;
                let status = match second {
                    Some(status) => self.status(status)?,
                    None if name.starts_with("`Next") => "StatusCode::TEMPORARY_REDIRECT".into(),
                    None => "StatusCode::FOUND".into(),
                };
                Ok(format!(
                    "empty_response({status}).with_header(\"Location\", {address})"
                ))
            }
            ("`Response`" | "`NextResponse`", _) => {
                let (status, headers) = self.response_options(second)?;
                let body = match first {
                    Some(body) => self.value(body)?,
                    None => Term::undefined(),
                };
                let is_empty = body.kind == Kind::Undefined
                    || body.kind == Kind::Constant && body.constant.is_null();
                Ok(match (is_empty, body.kind) {
                    (true, _) => format!("empty_response({status}){headers}"),
                    (_, Kind::Raw) => {
                        let clone = if body.is_place { ".clone()" } else { "" };
                        format!("bytes_response({status}, {}{clone}){headers}", body.code)
                    }
                    (_, Kind::Scalar | Kind::Text) | (_, Kind::Constant) => {
                        let body = self.by_reference(&body)?;
                        format!("text_response({status}, {body}){headers}")
                    }
                    _ => return stop("returns a response with an unusual body"),
                })
            }
            _ => stop(format!("returns {}", self.snippet(expression))),
        }
    }

    fn response_options(&mut self, options: Option<&Expression<'a>>) -> Result<(String, String)> {
        let mut status = "StatusCode::OK".to_string();
        let mut headers = String::new();
        let options = match options.map(Expression::get_inner_expression) {
            None => return Ok(("StatusCode::OK".into(), headers)),
            Some(Expression::ObjectExpression(options)) => self.properties(options)?,
            Some(_) => return stop("computes the options of a response"),
        };
        for option in options {
            match option {
                Property::Value(key, value) if key == "status" => {
                    status = self.status(value)?;
                }
                Property::Value(key, value) if key == "headers" => {
                    headers = self.own_headers(value)?;
                }
                Property::Value(key, _) if key == "statusText" => {}
                _ => return stop("computes the options of a response"),
            }
        }
        Ok((status, headers))
    }

    pub fn status(&mut self, status: &Expression<'a>) -> Result<String> {
        if let Expression::ConditionalExpression(choice) = status.get_inner_expression() {
            let test = self.condition(&choice.test)?;
            if test.as_constant().is_none() {
                let yes = self.status(&choice.consequent)?;
                let no = self.status(&choice.alternate)?;
                return Ok(format!(
                    "if {} {{ {yes} }} else {{ {no} }}",
                    test.into_code()
                ));
            }
        }
        let status = self.value(status)?;
        match (status.kind, status.constant.as_u64()) {
            (Kind::Undefined, _) => Ok("StatusCode::OK".into()),
            (_, Some(status)) => Ok(format!("StatusCode::{}", status_name(status)?)),
            _ => Ok(format!("status_code({})?", self.by_reference(&status)?)),
        }
    }

    fn own_headers(&mut self, value: &Expression<'a>) -> Result<String> {
        if let Some(Part::Call(call)) = part(value)
            && self.package_function(&call.callee).as_deref() == Some("headersWithCors")
            && let Some(Expression::ObjectExpression(options)) = call
                .arguments
                .first()
                .and_then(Argument::as_expression)
                .map(Expression::get_inner_expression)
        {
            let options = self.properties(options)?;
            let headers = options.iter().find_map(|option| match option {
                Property::Value(key, value) if key == "headers" => Some(*value),
                _ => None,
            });
            return match headers {
                Some(headers) => self.own_headers(headers),
                None => stop("computes the headers of a response"),
            };
        }
        let list = match value.get_inner_expression() {
            Expression::ObjectExpression(list) => Some(list),
            Expression::NewExpression(new) if self.snippet(&new.callee) == "`Headers`" => {
                match new.arguments.first().and_then(Argument::as_expression) {
                    None => return Ok(String::new()),
                    Some(first) => match first.get_inner_expression() {
                        Expression::ObjectExpression(list) => Some(list),
                        _ => None,
                    },
                }
            }
            _ => None,
        };
        let Some(list) = list else {
            let term = self.value(value)?;
            return match term.kind {
                Kind::Headers => Ok(format!(".with_headers(&{})", term.code)),
                Kind::Undefined => Ok(String::new()),
                _ => stop("computes the headers of a response"),
            };
        };
        let mut code = String::new();
        for header in self.properties(list)? {
            let Property::Value(name, value) = header else {
                return stop("computes the headers of a response");
            };
            let value = self.value(value)?;
            let value = self.by_reference(&value)?;
            code.push_str(&format!(".with_header({}, {value})", quote(&name)));
        }
        Ok(code)
    }
}
