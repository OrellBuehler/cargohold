use std::path::Path;

use oxc::{
    ast::ast::{CallExpression, Expression},
    semantic::SymbolId,
};

use super::{
    Kind, Part, Result, Term, Translator,
    callbacks::only_expressions,
    conditions::{Condition, existence},
    part, stop,
};
use crate::{project::FileId, rust::quote};

const OTHER_KEY: &str = "keeps values for something else than a request";

impl<'a> Translator<'_, 'a> {
    pub fn marks(&self, file: FileId, symbol: SymbolId) -> Option<Term> {
        let own = &self.project.files[file];
        let scoping = own.semantic.scoping();
        if scoping.symbol_scope_id(symbol) != scoping.root_scope_id() {
            return None;
        }
        let Expression::NewExpression(new) = own.initializer(symbol)?.get_inner_expression() else {
            return None;
        };
        let Expression::Identifier(class) = &new.callee else {
            return None;
        };
        let is_empty = new.arguments.is_empty();
        if !is_empty || !matches!(&*class.name, "WeakMap" | "WeakSet") {
            return None;
        }
        let module = Path::new(&own.name).with_extension("");
        let key = format!("{}#{}", module.display(), scoping.symbol_name(symbol));
        Some(Term::place(quote(&key), Kind::Marks))
    }

    fn marked(&mut self, req: &Expression<'a>) -> Result<String> {
        let req = self.value(req)?;
        match req.kind {
            Kind::Request => Ok(format!("{}.marks", req.code)),
            _ => stop(OTHER_KEY),
        }
    }

    pub fn is_marked(
        &mut self,
        marks: &Term,
        method: &str,
        req: &Expression<'a>,
    ) -> Result<Option<Condition>> {
        let method = match method {
            "delete" => "remove",
            "has" => "get",
            _ => return Ok(None),
        };
        let own = self.marked(req)?;
        Ok(Some(existence(
            &format!("{own}.{method}({})", marks.code),
            true,
        )))
    }

    pub fn mark(
        &mut self,
        marks: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let ("get", [req]) = (method, arguments) else {
            return Ok(None);
        };
        let own = self.marked(req)?;
        let code = format!("{own}.get({})", marks.code);
        Ok(Some(Term::new(code, Kind::Owned)))
    }

    pub fn mark_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let (Some(Part::Static(callee)), Some(arguments)) =
            (part(&call.callee), only_expressions(&call.arguments))
        else {
            return Ok(None);
        };
        let method = callee.property.name.as_str();
        if !matches!(method, "add" | "delete" | "set") {
            return Ok(None);
        }
        let marks = match self.value(&callee.object) {
            Ok(term) if term.kind == Kind::Marks => term.code,
            _ => return Ok(None),
        };
        Ok(Some(match (method, arguments.as_slice()) {
            ("add", [req]) => format!("{}.set({marks}, true);", self.marked(req)?),
            ("delete", [req]) => format!("{}.remove({marks});", self.marked(req)?),
            ("set", [req, value]) => {
                let own = self.marked(req)?;
                let value = self.value(value)?;
                let value = self.json(&value, false)?;
                format!("{own}.set({marks}, {value});")
            }
            _ => return Ok(None),
        }))
    }
}
