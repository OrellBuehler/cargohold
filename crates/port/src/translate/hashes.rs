use oxc::ast::ast::{Argument, CallExpression, Expression};

use super::{Kind, Local, Part, Result, Term, Translator, part, stop};

impl<'a> Translator<'_, 'a> {
    pub fn hash(
        &mut self,
        method: &str,
        object: &Expression<'a>,
        call: &CallExpression<'a>,
    ) -> Result<Option<Term>> {
        let first = call.arguments.first().and_then(Argument::as_expression);
        if let Some(term) = self.short_hash(method, object, first)? {
            return Ok(Some(term));
        }
        if !matches!(method, "digest" | "update") || !self.is_hash(object) {
            return Ok(None);
        }
        let hash = self.hash_at(object)?;
        if method == "update" {
            let content = self.hashed(call)?;
            return Ok(Some(Term::new(
                format!("{}.update({content})", hash.code),
                Kind::Hash,
            )));
        }
        let bytes = Term::new(format!("{}.digest()", hash.code), Kind::Raw);
        match first {
            Some(encoding) => self.bytes_as_text(&bytes, Some(encoding)).map(Some),
            None => Ok(Some(bytes)),
        }
    }

    pub fn new_hash(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let Some((function, key)) = self.hash_function(call)? else {
            return Ok(None);
        };
        let code = format!("Hash::{function}({})", key.unwrap_or_default());
        Ok(Some(Term::new(code, Kind::Hash)))
    }

    pub fn hash_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let mut calls = vec![call];
        let object = loop {
            let Some(Part::Static(callee)) = part(&calls[calls.len() - 1].callee) else {
                return Ok(None);
            };
            if callee.property.name != "update" {
                return Ok(None);
            }
            match part(&callee.object) {
                Some(Part::Call(inner)) => calls.push(inner),
                _ => break &callee.object,
            }
        };
        if !self.is_hash(object) {
            return Ok(None);
        }
        let own = self.hash_at(object)?.code;
        let mut lines = Vec::new();
        for call in calls.into_iter().rev() {
            lines.push(format!("{own}.add({});", self.hashed(call)?));
        }
        self.changed.insert(own);
        Ok(Some(lines.join("\n")))
    }

    fn hash_at(&mut self, object: &Expression<'a>) -> Result<Term> {
        let hash = self.value(object)?;
        match hash.kind {
            Kind::Hash => Ok(hash),
            _ => stop("makes a hash in an unusual way"),
        }
    }

    fn is_hash(&self, object: &Expression<'a>) -> bool {
        if let Some(Local::Term(term)) = self.local_of(object) {
            return term.kind == Kind::Hash;
        }
        let Some(Part::Call(call)) = part(object) else {
            return false;
        };
        match part(&call.callee) {
            Some(Part::Static(callee)) if callee.property.name == "update" => {
                self.is_hash(&callee.object)
            }
            _ => matches!(
                self.crypto_function(&call.callee).as_deref(),
                Some("createHash" | "createHmac")
            ),
        }
    }

    fn hashed(&mut self, call: &CallExpression<'a>) -> Result<String> {
        let mut arguments = call.arguments.iter().filter_map(Argument::as_expression);
        let Some(content) = arguments.next() else {
            return stop("makes a hash in an unusual way");
        };
        if let Some(encoding) = arguments.next()
            && !matches!(
                self.value(encoding)?.constant.as_str(),
                Some("utf8" | "utf-8")
            )
        {
            return stop("hashes a text with another encoding than `utf8`");
        }
        self.content(content)
    }

    fn hash_function(
        &mut self,
        call: &CallExpression<'a>,
    ) -> Result<Option<(String, Option<String>)>> {
        let name = self.crypto_function(&call.callee);
        let mut arguments = call.arguments.iter().filter_map(Argument::as_expression);
        let (Some(name @ ("createHash" | "createHmac")), Some(algorithm)) =
            (name.as_deref(), arguments.next())
        else {
            return Ok(None);
        };
        let algorithm = self.value(algorithm)?.constant;
        let Some(algorithm @ ("md5" | "sha1" | "sha256" | "sha512")) = algorithm.as_str() else {
            return stop(format!("calls `{name}` in an unusual way"));
        };
        Ok(Some(match (name, arguments.next()) {
            ("createHmac", Some(_)) if algorithm == "md5" => return stop("signs with `md5`"),
            ("createHmac", Some(key)) => (format!("hmac_{algorithm}"), Some(self.content(key)?)),
            _ => (algorithm.into(), None),
        }))
    }

    fn short_hash(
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
        let is_hex = match encoding {
            Some(encoding) => self.value(encoding)?.constant == "hex",
            None => false,
        };
        if method == "toString" {
            let is_random = self.crypto_function(&call.callee).as_deref() == Some("randomBytes");
            let length = match call.arguments.first().and_then(Argument::as_expression) {
                Some(length) if is_random && is_hex => self.value(length)?.constant.as_u64(),
                _ => None,
            };
            return Ok(length.map(|length| Term::new(format!("random_hex({length})"), Kind::Text)));
        }
        let Some(Part::Static(update)) = part(&call.callee) else {
            return Ok(None);
        };
        let Some(Part::Call(create)) = part(&update.object) else {
            return Ok(None);
        };
        let Some((function, key)) = self.hash_function(create)? else {
            return Ok(None);
        };
        let content = self.hashed(call)?;
        let content = match key {
            Some(key) => format!("{key}, {content}"),
            None => content,
        };
        if is_hex && function.ends_with("sha256") {
            let code = format!("{function}_hex({content})");
            return Ok(Some(Term::new(code, Kind::Text)));
        }
        let bytes = Term::new(format!("{function}({content})"), Kind::Raw);
        match encoding {
            Some(encoding) => self.bytes_as_text(&bytes, Some(encoding)).map(Some),
            None => Ok(Some(bytes)),
        }
    }
}
