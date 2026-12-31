use oxc::ast::ast::{CallExpression, Expression};

use super::{
    Kind, Part, Result, Term, Translator,
    callbacks::only_expressions,
    changes::Target,
    conditions::Condition,
    part, stop,
    values::{Property, bare},
};
use crate::rust::quote;

pub fn has_pairs(term: &Term) -> bool {
    use Kind::{Form, LinkParams, Map, Params, Query};
    matches!(term.kind, Form | LinkParams | Map | Params | Query)
}

impl<'a> Translator<'_, 'a> {
    pub fn listed(&self, term: &Term) -> Term {
        let method = match term.kind {
            Kind::LinkParams | Kind::Query => "params().entries",
            Kind::Raw => {
                let code = format!("byte_list(&{})", bare(&term.code));
                return Term::new(code, Kind::Item);
            }
            Kind::Set => "values",
            Kind::MaybeMap | Kind::MaybeSet => {
                let method = match term.kind {
                    Kind::MaybeMap => "entries",
                    _ => "values",
                };
                let code = format!("{}.as_ref().map(|own| own.{method}())", term.code);
                return Term::new(code, Kind::Owned);
            }
            _ if has_pairs(term) => "entries",
            _ => return term.clone(),
        };
        Term::new(format!("{}.{method}()", term.code), Kind::Item)
    }

    pub fn other_properties(&mut self, term: &Term, names: Vec<String>) -> Result<Term> {
        if !matches!(
            term.kind,
            Kind::Constant
                | Kind::Dated
                | Kind::Document
                | Kind::Item
                | Kind::Json
                | Kind::Object
                | Kind::Optional
                | Kind::Owned
        ) {
            return stop("collects the other properties");
        }
        let names: Vec<String> = names.iter().map(|name| quote(name)).collect();
        let object = match term.kind {
            _ if self.is_checked(term) => self.reference(term)?,
            _ => self.by_reference(term)?,
        };
        let others = Term::new(
            format!("without({object}, &[{}])", names.join(", ")),
            Kind::Document,
        );
        Ok(match term.kind {
            Kind::Dated => self.with_dates(others, &term.constant),
            _ => others,
        })
    }

    pub fn other_items(&mut self, term: &Term, start: usize) -> Result<Term> {
        let term = self.listed(term);
        let list = self.reference(&term)?;
        Ok(Term::new(
            format!("{list}.slice({start}, None::<Value>)"),
            Kind::Owned,
        ))
    }

    pub fn new_collection(
        &mut self,
        name: &str,
        items: Option<&Expression<'a>>,
    ) -> Result<Option<Term>> {
        let kind = match name {
            "`Map`" => Kind::Map,
            "`Set`" => Kind::Set,
            _ => return Ok(None),
        };
        let name = name.trim_matches('`');
        let code = match items {
            None => format!("{name}::default()"),
            Some(items) => {
                if kind == Kind::Map {
                    self.mark_pairs(items);
                }
                let items = self.value(items)?;
                match items.kind == kind {
                    true => format!("{}.clone()", items.code),
                    false => {
                        let items = self.listed(&items);
                        format!("{name}::new({})", self.by_reference(&items)?)
                    }
                }
            }
        };
        Ok(Some(Term::new(code, kind)))
    }

    pub fn is_in_collection(
        &mut self,
        collection: &Term,
        method: &str,
        item: &Expression<'a>,
    ) -> Result<Option<Condition>> {
        if matches!(collection.kind, Kind::MaybeMap | Kind::MaybeSet) && method == "has" {
            let item = self.value(item)?;
            let item = self.by_reference(&item)?;
            return Ok(Some(Condition::new(format!(
                "{}.as_ref().is_some_and(|own| own.contains({item}))",
                collection.code
            ))));
        }
        if collection.kind == Kind::Marks {
            return self.is_marked(collection, method, item);
        }
        let method = match (collection.kind, method) {
            (Kind::Map | Kind::Set, "delete") if collection.is_place => {
                self.change_collection(&collection.code);
                "delete"
            }
            (Kind::Form | Kind::Map | Kind::Set, "has") => "contains",
            (Kind::Json | Kind::Owned, "has") => "has_item",
            _ => return Ok(None),
        };
        let item = self.value(item)?;
        let item = self.by_reference(&item)?;
        Ok(Some(Condition::new(format!(
            "{}.{method}({item})",
            collection.code
        ))))
    }

    pub fn collection_method(
        &mut self,
        object: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let own = &object.code;
        if object.kind == Kind::Marks {
            return self.mark(object, method, arguments);
        }
        Ok(Some(match (object.kind, method, arguments) {
            (Kind::Map, "get", [key]) => {
                let key = self.value(key)?;
                let key = self.by_reference(&key)?;
                Term::new(format!("{own}.get({key})"), Kind::Json)
            }
            (Kind::MaybeMap, "get", [key]) => {
                let key = self.value(key)?;
                let key = self.by_reference(&key)?;
                let code = format!("{own}.as_ref().and_then(|own| own.get({key}))");
                Term::new(code, Kind::Json)
            }
            (Kind::Form, "get" | "getAll", [name]) => {
                let name = self.value(name)?;
                let name = self.by_reference(&name)?;
                match method {
                    "get" => Term::new(format!("{own}.entry({name})"), Kind::Entry),
                    _ => Term::new(format!("{own}.all({name})"), Kind::Item),
                }
            }
            (_, "entries", []) if has_pairs(object) => self.listed(object),
            (Kind::LinkParams | Kind::Params | Kind::Query, "getAll", [name]) => {
                let name = self.value(name)?;
                let name = self.by_reference(&name)?;
                let params = if object.kind == Kind::Params {
                    ""
                } else {
                    ".params()"
                };
                Term::new(format!("{own}{params}.all({name})"), Kind::Item)
            }
            (Kind::MaybeMap, "entries" | "keys" | "values", [])
            | (Kind::MaybeSet, "values", []) => Term::new(
                format!("{own}.as_ref().map(|own| own.{method}())"),
                Kind::Owned,
            ),
            (Kind::Map, "entries" | "keys" | "values", []) | (Kind::Set, "values", []) => {
                Term::new(format!("{own}.{method}()"), Kind::Item)
            }
            (Kind::Set, "keys", []) => Term::new(format!("{own}.values()"), Kind::Item),
            (
                Kind::Documents | Kind::Item | Kind::Json | Kind::Owned,
                "entries" | "keys" | "values",
                [],
            ) => {
                let list = self.reference(object)?;
                let method = match method {
                    "entries" => "numbered",
                    "keys" => "indexes",
                    _ => return Ok(Some(Term::new(object.code.clone(), object.kind))),
                };
                Term::new(format!("{list}.{method}()"), Kind::Item)
            }
            _ => return Ok(None),
        }))
    }

    pub fn collection_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let (Some(Part::Static(callee)), Some(arguments)) =
            (part(&call.callee), only_expressions(&call.arguments))
        else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if !matches!(method, "add" | "clear" | "delete" | "set") {
            return Ok(None);
        }
        let object = match self.value(&callee.object) {
            Ok(term) if matches!(term.kind, Kind::Map | Kind::Set) && term.is_place => term,
            Ok(term) if matches!(term.kind, Kind::Json | Kind::Owned) => {
                return self.change_kept(&callee.object, method, &arguments);
            }
            _ => return Ok(None),
        };
        let own = object.code.clone();
        let mut first = String::new();
        let mut given = Vec::new();
        for argument in arguments {
            let term = self.value(argument)?;
            let (line, code) = self.apart(&term, &own)?;
            if !line.is_empty() && !first.is_empty() {
                return stop("changes a map with two of its own values");
            }
            first.push_str(&line);
            given.push(code);
        }
        self.change_collection(&own);
        Ok(Some(format!(
            "{first}{own}.{method}({});",
            given.join(", ")
        )))
    }

    fn change_kept(
        &mut self,
        set: &Expression<'a>,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<String>> {
        let method = match (method, arguments) {
            ("add", [_]) => "add_item",
            ("clear", []) => "clear_items",
            ("delete", [_]) => "delete_item",
            _ => return Ok(None),
        };
        let target = self.target(set, Vec::new())?;
        let item = match arguments.first() {
            Some(item) => self.value(item)?,
            None => Term::undefined(),
        };
        let (first, item) = match (&target, arguments.is_empty()) {
            (_, true) => (String::new(), String::new()),
            (Target::Entry(entry, _), _) => self.apart(&item, entry.map())?,
            _ => (String::new(), self.by_reference(&item)?),
        };
        self.changed_target(&target)?;
        self.forget_inside(&target);
        match target.call(method, &item) {
            Some(code) => Ok(Some(format!("{first}{code};"))),
            None => stop("changes a set that cannot change in its place"),
        }
    }

    pub fn object_function(
        &mut self,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        Ok(Some(match (name, arguments) {
            ("Array", [length]) => match self.value(length)? {
                length
                    if matches!(length.kind, Kind::Integer | Kind::Number)
                        || length.constant.is_number()
                        || length.code.ends_with(".length()") =>
                {
                    let length = self.by_reference(&length)?;
                    Term::new(format!("empty_list({length})"), Kind::Item)
                }
                _ => return Ok(None),
            },
            ("Array.from", [list, rest @ ..]) if rest.len() < 2 => {
                let list = match list.get_inner_expression() {
                    Expression::ObjectExpression(object) => {
                        let properties = self.properties(object)?;
                        let [Property::Value(name, length)] = properties.as_slice() else {
                            return Ok(None);
                        };
                        if name != "length" {
                            return Ok(None);
                        }
                        let length = self.value(length)?;
                        let length = self.by_reference(&length)?;
                        Term::new(format!("empty_list({length})"), Kind::Item)
                    }
                    _ => self.value(list)?,
                };
                let list = match list.kind {
                    Kind::Documents | Kind::Item => list,
                    Kind::Map | Kind::MaybeMap | Kind::MaybeSet | Kind::Raw | Kind::Set => {
                        self.listed(&list)
                    }
                    _ => {
                        let list = self.json_option(&list, false)?;
                        Term::new(format!("join_lists([{list}])"), Kind::Item)
                    }
                };
                match rest.first() {
                    Some(callback) => self.list(&list, "map", callback)?,
                    None => list,
                }
            }
            ("Array.of", items) => {
                let mut code = Vec::new();
                for item in items {
                    let item = self.value(item)?;
                    code.push(self.json(&item, false)?);
                }
                Term::new(format!("json!([{}])", code.join(", ")), Kind::Item)
            }
            ("Object.assign", [first, rest @ ..]) => {
                let first = self.value(first)?;
                if first.is_place {
                    return stop("changes a value and uses it");
                }
                let mut code = self.document(&first)?;
                for own in rest {
                    let other = self.value(own)?;
                    let names = match code == "Document::new()" {
                        true => Vec::new(),
                        false => self.missing_names(own),
                    };
                    code.push_str(&self.with_all(&other, &names)?);
                }
                Term::new(code, Kind::Document)
            }
            ("Object.freeze", [object]) => self.value(object)?,
            ("Object.getPrototypeOf", [value]) => {
                let value = self.value(value)?;
                match self.class_of(&value)? {
                    Some(class) => class,
                    None => return Ok(None),
                }
            }
            ("Object.fromEntries", [pairs]) => {
                self.mark_pairs(pairs);
                let pairs = self.value(pairs)?;
                let pairs = self.listed(&pairs);
                Term::new(
                    format!("from_entries({})", self.by_reference(&pairs)?),
                    Kind::Document,
                )
            }
            ("structuredClone", [value]) => {
                let value = self.value(value)?;
                match value.kind {
                    Kind::Document => Term::new(self.document(&value)?, Kind::Document),
                    _ => Term::new(self.json_option(&value, false)?, Kind::Owned),
                }
            }
            _ => return Ok(None),
        }))
    }

    pub fn recoded(&mut self, text: &Expression<'a>, from: &str, to: &str) -> Result<Term> {
        let text = self.value(text)?;
        let text = self.by_reference(&text)?;
        Ok(Term::new(
            format!("recode({text}, {}, {})", quote(from), quote(to)),
            Kind::Text,
        ))
    }

    pub fn buffer(&mut self, arguments: &[&Expression<'a>]) -> Result<Option<Term>> {
        let (text, encoding) = match arguments {
            [text] => (text, None),
            [text, encoding] => (text, Some(encoding)),
            _ => return Ok(None),
        };
        let encoding = match encoding {
            Some(encoding) => self.value(encoding)?.constant,
            None => "utf8".into(),
        };
        let Some(encoding) = encoding.as_str().and_then(encoding_name) else {
            return stop("reads bytes with an unusual encoding");
        };
        let text = self.value(text)?;
        if text.kind == Kind::Raw {
            return Ok(Some(text));
        }
        let code = self.by_reference(&text)?;
        Ok(Some(Term {
            constant: encoding.into(),
            ..Term::new(code, Kind::Bytes)
        }))
    }

    pub fn bytes_as_text(
        &mut self,
        bytes: &Term,
        encoding: Option<&Expression<'a>>,
    ) -> Result<Term> {
        let encoding = match encoding {
            Some(encoding) => self.value(encoding)?.constant,
            None => "utf8".into(),
        };
        let encoding = encoding.as_str().and_then(encoding_name);
        if let (Kind::Raw, Some(to)) = (bytes.kind, encoding) {
            let code = format!("text_of(&{}, {})", bytes.code, quote(to));
            return Ok(Term::new(code, Kind::Text));
        }
        let (Some(from), Some(to)) = (bytes.constant.as_str(), encoding) else {
            return stop("writes bytes with an unusual encoding");
        };
        Ok(Term::new(
            format!("recode({}, {}, {})", bytes.code, quote(from), quote(to)),
            Kind::Text,
        ))
    }

    pub fn bytes(&mut self, term: &Term) -> Result<String> {
        match (term.kind, term.constant.as_str()) {
            (Kind::Raw, _) if term.is_place => Ok(format!("{}.clone()", term.code)),
            (Kind::Raw, _) => Ok(term.code.clone()),
            (Kind::Bytes, Some(encoding)) => {
                Ok(format!("bytes_of({}, {})", term.code, quote(encoding)))
            }
            _ => stop("computes the content of a file"),
        }
    }

    pub fn file_part(&mut self, key: &str, value: &Expression<'a>) -> Result<String> {
        let term = self.value(value)?;
        match key {
            "data" => self.bytes(&term),
            "mimetype" | "name" => self.text(&term),
            "size" if term.kind == Kind::Integer => Ok(format!("{} as u64", term.code)),
            "size" => Ok(format!("{} as u64", self.number(&term)?)),
            _ => stop(format!("sets `{key}` of a file")),
        }
    }

    pub fn file(&mut self, file: &Expression<'a>) -> Result<String> {
        let Expression::ObjectExpression(object) = file.get_inner_expression() else {
            return stop("computes a file");
        };
        let mut fields = Vec::new();
        for property in self.properties(object)? {
            let Property::Value(key, value) = property else {
                return stop("computes a file");
            };
            fields.push(format!("{key}: {}", self.file_part(&key, value)?));
        }
        Ok(format!(
            "File {{ {}, ..File::default() }}",
            fields.join(", ")
        ))
    }
}

pub fn encoding_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "utf8" | "utf-8" => "utf8",
        "ascii" => "ascii",
        "base64" => "base64",
        "base64url" => "base64url",
        "binary" | "latin1" => "latin1",
        "hex" => "hex",
        _ => return None,
    })
}
