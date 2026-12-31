use oxc::ast::ast::{BindingPattern, ObjectExpression};
use serde_json::{Value, json};

use super::{
    Kind, Local, Result, Term, Translator,
    maybe::{optional, owned},
    mentions, stop,
    values::{Property, bare},
};
use crate::json::key;

const TYPES: &[(Kind, &str)] = &[
    (Kind::Map, "Map"),
    (Kind::MaybeMap, "Option<Map>"),
    (Kind::MaybeSql, "Option<Sql>"),
    (Kind::Owned, "Option<Value>"),
    (Kind::Sql, "Sql"),
];

pub type Several = Vec<(String, Kind)>;

fn type_of(kind: Kind) -> &'static str {
    let own = TYPES.iter().find(|(own, _)| *own == kind);
    own.map_or("Option<Value>", |(_, name)| name)
}

fn together(one: Kind, two: Kind) -> Option<Kind> {
    Some(match (one, two) {
        (one, two) if one == two => one,
        (Kind::Undefined, own) | (own, Kind::Undefined) => match own {
            Kind::Map => Kind::MaybeMap,
            Kind::Sql => Kind::MaybeSql,
            own => own,
        },
        (Kind::Map | Kind::MaybeMap, Kind::Map | Kind::MaybeMap) => Kind::MaybeMap,
        (Kind::Sql | Kind::MaybeSql, Kind::Sql | Kind::MaybeSql) => Kind::MaybeSql,
        _ => return None,
    })
}

pub fn type_of_all(parts: &Several) -> String {
    let types: Vec<_> = parts.iter().map(|(_, kind)| type_of(*kind)).collect();
    tuple(&types)
}

fn tuple(parts: &[impl AsRef<str>]) -> String {
    let parts: Vec<_> = parts.iter().map(AsRef::as_ref).collect();
    match parts.as_slice() {
        [only] => (*only).into(),
        parts => format!("({})", parts.join(", ")),
    }
}

pub fn with_parts(term: Term, parts: &Several) -> Term {
    let known = parts.iter().map(|(key, kind)| json!([key, type_of(*kind)]));
    Term {
        kind: Kind::Several,
        constant: known.collect(),
        ..term
    }
}

fn parts_of(term: &Term) -> Several {
    let parts = term.constant.as_array().into_iter().flatten();
    parts
        .filter_map(|part| {
            let own = TYPES.iter().find(|(_, name)| part[1] == **name)?;
            Some((part[0].as_str()?.to_string(), own.0))
        })
        .collect()
}

impl<'a> Translator<'_, 'a> {
    pub fn several(&mut self, object: &ObjectExpression<'a>) -> Result<String> {
        let mut parts = Several::new();
        let mut terms = Vec::new();
        for property in self.properties(object)? {
            let Property::Value(key, value) = property else {
                return stop("returns an object with other properties");
            };
            if self.function_at(value).is_some() {
                return stop("returns a function");
            }
            let term = self.any_value(value)?;
            let kind = match term.kind {
                Kind::Map | Kind::MaybeMap | Kind::MaybeSql | Kind::Sql => term.kind,
                Kind::Constant if term.constant == Value::Null => Kind::Undefined,
                Kind::Undefined => Kind::Undefined,
                _ => Kind::Owned,
            };
            parts.push((key, kind));
            terms.push(term);
        }
        let parts = self.known_parts(parts)?;
        let mut codes: Vec<String> = Vec::new();
        for (term, (_, kind)) in terms.iter().zip(&parts) {
            let code = match kind {
                Kind::Map | Kind::Sql if codes.iter().any(|own| mentions(own, &term.code)) => {
                    owned(term)
                }
                Kind::Map | Kind::Sql => bare(&term.code).into(),
                Kind::MaybeMap | Kind::MaybeSql => optional(term).unwrap_or_default(),
                _ => self.json_option(term, false)?,
            };
            codes.push(code);
        }
        Ok(self.leaf(tuple(&codes)))
    }

    pub fn returned_several(&mut self, term: &Term) -> Result<String> {
        let own = parts_of(term);
        let parts = self.known_parts(own.clone())?;
        match term.kind == Kind::Several && own == parts {
            true => Ok(self.leaf(term.code.clone())),
            false => stop("returns an object in two ways"),
        }
    }

    fn known_parts(&mut self, mut parts: Several) -> Result<Several> {
        let known = &self.answers.parts;
        let is_same = known
            .iter()
            .map(|(key, _)| key)
            .eq(parts.iter().map(|(key, _)| key));
        if !known.is_empty() && !is_same || parts.is_empty() {
            return stop("returns objects with different properties");
        }
        for ((_, kind), (_, known)) in parts.iter_mut().zip(known) {
            *kind = match together(*kind, *known) {
                Some(kind) => kind,
                None => return stop("returns objects with different properties"),
            };
        }
        self.answers.parts.clone_from(&parts);
        Ok(parts)
    }

    pub fn part_of_several(&self, term: &Term, key: &str) -> Term {
        let parts = parts_of(term);
        let Some(at) = parts.iter().position(|(own, _)| own == key) else {
            return Term::undefined();
        };
        let code = match parts.len() {
            1 => term.code.clone(),
            _ => format!("{}.{at}", term.code),
        };
        Term {
            is_place: term.is_place,
            ..Term::new(code, parts[at].1)
        }
    }

    pub fn declare_several(
        &mut self,
        pattern: &BindingPattern<'a>,
        term: &Term,
        lines: &mut Vec<String>,
    ) -> Result<()> {
        let name = match pattern {
            BindingPattern::BindingIdentifier(name) => name.name.as_str(),
            _ => "parts",
        };
        let mut own = term.clone();
        if parts_of(term).len() > 1 {
            own.code = self.name(name);
            lines.push(format!("let {} = {};", own.code, term.code));
        }
        match pattern {
            BindingPattern::BindingIdentifier(identifier) => {
                let symbol = identifier.symbol_id();
                self.check_bound(symbol)?;
                let mut parts = Vec::new();
                for (key, _) in parts_of(term) {
                    if !self.project.part_uses(self.file, symbol, &key).is_empty() {
                        let part = self.part_of_several(&own, &key);
                        let part = self.declare_as(&format!("{name}_{key}"), part, lines);
                        parts.push((key, Local::Term(part)));
                    }
                }
                self.bind_parts(symbol, parts);
            }
            BindingPattern::ObjectPattern(pattern) if pattern.rest.is_none() => {
                for property in &pattern.properties {
                    let Some(key) = key(&property.key) else {
                        return stop("has a computed key");
                    };
                    let part = self.part_of_several(&own, &key);
                    if let BindingPattern::BindingIdentifier(name) = &property.value
                        && part.kind != Kind::Owned
                    {
                        self.check_bound(name.symbol_id())?;
                        let part = self.declare_as(name.name.as_str(), part, lines);
                        self.locals.insert(name.symbol_id(), Local::Term(part));
                        continue;
                    }
                    let part = self.declare(&property.value, Ok(part), lines);
                    self.bind_here(&property.value, part, lines);
                }
            }
            _ => return stop("takes an object apart in an unusual way"),
        }
        Ok(())
    }
}
