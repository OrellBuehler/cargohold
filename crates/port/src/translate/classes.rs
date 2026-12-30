use oxc::ast::ast::Expression;

use super::{Kind, Part, Result, Term, Translator, conditions::Condition, part, stop};
use crate::rust::quote;

const CLASSES: [&str; 5] = ["`Array`", "`Boolean`", "`Number`", "`Object`", "`String`"];

impl<'a> Translator<'_, 'a> {
    pub fn class_of(&self, term: &Term) -> Result<Option<Term>> {
        Ok(match term.kind {
            Kind::Error | Kind::Failure => {
                let code = format!("{}.class_name()", term.code);
                Some(Term::new(code, Kind::Class))
            }
            Kind::Constant
            | Kind::Document
            | Kind::Item
            | Kind::Json
            | Kind::Object
            | Kind::Optional
            | Kind::Owned
            | Kind::Scalar
            | Kind::Text => {
                let code = format!("{}.constructor_name()", self.reference(term)?);
                Some(Term::new(code, Kind::Class))
            }
            _ => None,
        })
    }

    pub fn class_test(
        &mut self,
        left: &Expression<'a>,
        right: &Expression<'a>,
    ) -> Result<Option<Condition>> {
        let (value, name) = match (self.class_named(left), self.class_named(right)) {
            (None, Some(name)) => (left, name),
            (Some(name), None) => (right, name),
            _ => return Ok(None),
        };
        let value = self.value(value)?;
        match value.kind {
            Kind::Class => {
                let code = format!("{}.is({})", value.code, quote(&name));
                Ok(Some(Condition::new(code)))
            }
            _ => stop(format!("compares with the class `{name}`")),
        }
    }

    fn class_named(&self, expression: &Expression<'a>) -> Option<String> {
        let own = match part(expression) {
            Some(Part::Static(member)) if member.property.name == "prototype" => &member.object,
            _ => expression,
        };
        let name = self.snippet(own);
        let is_class = CLASSES.contains(&name.as_str()) && self.is_global(own);
        is_class.then(|| name.trim_matches('`').to_string())
    }
}
