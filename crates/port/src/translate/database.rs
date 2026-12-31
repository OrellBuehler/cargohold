use oxc::ast::ast::{CallExpression, Expression};

use super::{
    Kind, Result, Term, Translator,
    callbacks::only_expressions,
    local_api::{Method, method},
    members::{COUNT, PAGE},
    options::Given,
    stop,
    values::Property,
};
use crate::rust::json;

fn known(name: &str) -> Option<Method> {
    use Kind::{Document, Fields, Optional, Undefined};
    const COLLECTION: &[&str] = &["collection"];
    const DATA: &[&str] = &["collection", "data"];
    const GLOBAL: &[&str] = &["slug"];
    const GLOBAL_DATA: &[&str] = &["slug", "data"];
    Some(match name {
        "count" => method("count", "Count", COLLECTION, Fields(COUNT)),
        "create" => method("create", "Create", DATA, Document),
        "createGlobal" => method("create_global", "CreateGlobal", GLOBAL_DATA, Document),
        "deleteMany" => method("delete_many", "DeleteMany", COLLECTION, Undefined),
        "deleteOne" => method("delete_one", "DeleteOne", COLLECTION, Optional),
        "find" => method("find", "Find", COLLECTION, Fields(PAGE)),
        "findGlobal" => method("find_global", "FindGlobal", GLOBAL, Optional),
        "findOne" => method("find_one", "FindOne", COLLECTION, Optional),
        "updateGlobal" => method("update_global", "UpdateGlobal", GLOBAL_DATA, Document),
        "updateOne" => method("update_one", "UpdateOne", DATA, Optional),
        "upsert" => method("upsert", "Upsert", DATA, Document),
        _ => return None,
    })
}

impl<'a> Translator<'_, 'a> {
    pub fn database_call(
        &mut self,
        object: &Term,
        name: &str,
        call: &CallExpression<'a>,
    ) -> Result<Option<Term>> {
        let (Kind::Database, Some(method)) = (object.kind, known(name)) else {
            return Ok(None);
        };
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let [options] = arguments.as_slice() else {
            return stop(format!("calls `{name}` of the database in an unusual way"));
        };
        let Expression::ObjectExpression(options) = options.get_inner_expression() else {
            return stop(format!("computes the options of `{name}`"));
        };
        let mut values = Vec::new();
        for option in self.properties(options)? {
            match option {
                Property::Value(key, value) => values.push((key, value)),
                _ => return stop(format!("computes the options of `{name}`")),
            }
        }
        let mut given = Vec::new();
        for wanted in method.takes {
            let Some((_, value)) = values.iter().find(|(key, _)| key == wanted) else {
                return stop(format!("calls `{name}` without `{wanted}`"));
            };
            let term = self.value(value)?;
            given.push(match *wanted {
                "data" => self.document(&term)?,
                _ => self.slug(&term)?,
            });
        }
        let mut code = format!("cargohold::db::{}::new({})", method.args, given.join(", "));
        let mut context = String::from("&db_context(None)");
        for (key, value) in values {
            match key.as_str() {
                key if method.takes.contains(&key) => {}
                "id" | "locale" | "req" => {
                    let term = self.value(value)?;
                    match (key.as_str(), term.kind) {
                        (_, Kind::Undefined) => {}
                        ("req", Kind::Request) => {
                            context = format!("&db_context(Some(&{}))", term.code);
                        }
                        ("req", _) => return stop("computes the request"),
                        ("id", _) => code.push_str(&format!(".id({})", self.id(&term)?)),
                        (_, Kind::Constant | Kind::Text) => {
                            code.push_str(&format!(".locale({})", self.slug(&term)?));
                        }
                        _ => code.push_str(&format!(
                            ".when_some({}.string(), |query, own| query.locale(own))",
                            self.reference(&term)?
                        )),
                    }
                }
                "returning" => {
                    let term = self.value(value)?;
                    let value = self.truthy(&term)?;
                    if value.as_constant() != Some(true) {
                        code.push_str(&format!(".returning({})", value.into_code()));
                    }
                }
                "joins" | "limit" | "page" | "pagination" | "select" | "sort" | "where" => {
                    code.push_str(&self.option(&key, &Given::Own(value), false)?);
                }
                _ => return stop(format!("passes `{key}` to the database")),
            }
        }
        let code = format!("{}.db.{}({context}, {code})", object.code, method.name);
        self.wait(&code, method.result).map(Some)
    }

    pub fn key_value_call(
        &mut self,
        object: &Term,
        name: &str,
        call: &CallExpression<'a>,
    ) -> Result<Option<Term>> {
        let own = &object.code;
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let mut given = arguments.into_iter();
        let key = match given.next() {
            Some(key) => {
                let key = self.value(key)?;
                match key.constant.is_string() {
                    true => self.slug(&key)?,
                    false => format!("&{}", self.text(&key)?),
                }
            }
            None => String::new(),
        };
        let value = match given.next() {
            Some(value) => {
                let value = self.value(value)?;
                match value.kind {
                    Kind::Constant => format!("json!({})", json(&value.constant)),
                    Kind::Document => format!("Value::from({})", self.document(&value)?),
                    _ => format!("{}.unwrap_or_default()", self.json_option(&value, false)?),
                }
            }
            None => String::new(),
        };
        let kind = match (name, key.is_empty(), value.is_empty()) {
            ("clear" | "delete", ..) | ("set", _, false) => Kind::Undefined,
            ("get", false, _) => Kind::Owned,
            ("has", false, _) => Kind::Bool,
            ("keys", true, _) => Kind::Item,
            _ => return Ok(None),
        };
        let code = match name {
            "set" => format!("{own}.set({key}, {value})"),
            _ => format!("{own}.{name}({key})"),
        };
        let term = self.wait(&code, kind)?;
        Ok(Some(match name {
            "get" => Term::new(format!("{}.defined_or(Value::Null)", term.code), kind),
            "keys" => Term::new(format!("json!({})", term.code), kind),
            _ => term,
        }))
    }
}
