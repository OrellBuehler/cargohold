use std::collections::HashMap;

use oxc::ast::ast::Expression;

use super::{
    Kind, Result, Term, Translator,
    members::{AUTH_IN, COLLECTION_CONFIG, COLLECTION_IN},
    stop,
    values::Property,
};
use crate::rust::quote;

type Given<'e, 'a> = HashMap<String, &'e Expression<'a>>;

impl<'a> Translator<'_, 'a> {
    pub fn login_function(&mut self, name: &str, options: &Expression<'a>) -> Result<Term> {
        if name == "extractJWT" {
            return self.extracted_token(options);
        }
        let Expression::ObjectExpression(object) = options.get_inner_expression() else {
            return stop(format!("computes the options of `{name}`"));
        };
        let mut given = Given::new();
        for property in self.properties(object)? {
            let Property::Value(key, value) = property else {
                return stop(format!("computes the options of `{name}`"));
            };
            given.insert(key, value);
        }
        match name {
            "createAuthToken" => {
                let req = match given.remove("req") {
                    Some(req) => self.value(req)?,
                    None => return stop("creates a token without a request"),
                };
                if req.kind != Kind::Request {
                    return stop("creates a token for a computed request");
                }
                let collection = self.collection_of(&mut given, "collectionConfig")?;
                let options = self.other_options(given)?;
                let code = format!("create_auth_token(&{}, {collection}, {options})", req.code);
                self.wait(&code, Kind::Item)
            }
            "getAccessResults" => {
                let req = match given.remove("req") {
                    Some(req) => self.value(req)?,
                    None => return stop("reads permissions without a request"),
                };
                if req.kind != Kind::Request {
                    return stop("reads the permissions of a computed request");
                }
                self.wait(&format!("access_results(&{})", req.code), Kind::Item)
            }
            "getFieldsToSign" => {
                self.must_throw()?;
                let collection = self.collection_of(&mut given, "collectionConfig")?;
                let options = self.other_options(given)?;
                let code = format!("fields_to_sign({collection}, {options})?");
                Ok(Term::new(code, Kind::Document))
            }
            "jwtSign" => {
                let mut arguments = Vec::new();
                for key in ["fieldsToSign", "secret", "tokenExpiration"] {
                    let Some(value) = given.get(key) else {
                        return stop(format!("signs a token without `{key}`"));
                    };
                    let value = self.value(value)?;
                    arguments.push(self.by_reference(&value)?);
                }
                let code = format!("jwt_sign({})", arguments.join(", "));
                Ok(Term::new(code, Kind::Item))
            }
            _ => self.login_cookie(name, given),
        }
    }

    fn login_cookie(&mut self, name: &str, mut given: Given<'_, 'a>) -> Result<Term> {
        self.must_throw()?;
        let collection = self.collection_of(&mut given, "collectionAuthConfig")?;
        let prefix = match given.remove("cookiePrefix") {
            Some(prefix) => self.value(prefix)?.code,
            None => return stop("creates a cookie without a prefix"),
        };
        let Some(cms) = prefix.strip_suffix(".config.cookie_prefix") else {
            return stop("creates a cookie with a prefix of its own");
        };
        if given.contains_key("returnCookieAsObject") {
            return stop("creates a cookie as an object");
        }
        let code = match (name, given.get("token")) {
            ("generatePayloadCookie", Some(token)) => {
                let token = self.value(token)?;
                let token = self.by_reference(&token)?;
                format!("payload_cookie(&{cms}, {collection}, {token})?")
            }
            ("generatePayloadCookie", None) => return stop("creates a cookie without a token"),
            _ => format!("expired_payload_cookie(&{cms}, {collection})?"),
        };
        Ok(Term::new(code, Kind::Text))
    }

    fn collection_of(&mut self, given: &mut Given<'_, 'a>, key: &str) -> Result<String> {
        let term = match given.remove(key) {
            Some(value) => self.value(value)?,
            None => return stop(format!("creates a login without `{key}`")),
        };
        match term.kind {
            Kind::Fields(AUTH_IN | COLLECTION_CONFIG | COLLECTION_IN) => Ok(term.code),
            _ => stop("creates a login for a computed collection"),
        }
    }

    fn other_options(&mut self, given: Given<'_, 'a>) -> Result<String> {
        let mut given: Vec<_> = given.into_iter().collect();
        given.sort_by(|(one, _), (two, _)| one.cmp(two));
        let mut code = String::from("Document::new()");
        for (key, value) in given {
            let value = self.value(value)?;
            if value.kind != Kind::Undefined {
                let value = self.by_reference(&value)?;
                code.push_str(&format!(".with({}, {value})", quote(&key)));
            }
        }
        Ok(code)
    }

    fn extracted_token(&mut self, given: &Expression<'a>) -> Result<Term> {
        let req = match given.get_inner_expression() {
            Expression::ObjectExpression(object) => {
                let mut code = None;
                for property in self.properties(object)? {
                    if let Property::Value(key, value) = property
                        && key == "headers"
                    {
                        let headers = self.value(value)?;
                        code = headers.code.strip_suffix(".headers").map(str::to_string);
                    }
                }
                code
            }
            _ => {
                let req = self.value(given)?;
                (req.kind == Kind::Request).then_some(req.code)
            }
        };
        match req {
            Some(req) => Ok(Term::new(format!("extract_jwt(&{req})"), Kind::Scalar)),
            None => stop("reads the token of computed headers"),
        }
    }
}
