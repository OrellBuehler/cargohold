use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use oxc::{ast::ast::Expression, semantic::SymbolId};
use serde_json::Value;

use super::{
    Helper, Kind, Result, Term, Translator,
    locks::{self, Access, Shared},
    mentions, stop,
};
use crate::{
    graph::Item,
    json,
    project::FileId,
    rust::{snake, value_code},
};

const STATE: &str = "state_of_the_app_";
const LOCK: &str = "lock_of_the_app_";

#[derive(Clone, Debug)]
pub struct State {
    pub file: FileId,
    pub symbol: SymbolId,
    pub lock: String,
    pub kind: &'static str,
    pub start: String,
}

pub type States = Rc<RefCell<BTreeMap<String, State>>>;

pub fn is_state(code: &str) -> bool {
    code.starts_with(STATE)
}

pub fn has_state(code: &str) -> bool {
    code.contains(STATE)
}

impl<'a> Translator<'_, 'a> {
    pub fn state(&mut self, file: FileId, symbol: SymbolId, name: &str) -> Result<Option<Term>> {
        let place = format!("{file}_{}", symbol.index());
        let token = format!("{STATE}{place}");
        if !self.states.borrow().contains_key(&token) {
            let Some((kind, start)) = self.start_of(file, symbol, name)? else {
                return Ok(None);
            };
            let state = State {
                file,
                symbol,
                lock: format!("{LOCK}{place}"),
                kind,
                start,
            };
            self.states.borrow_mut().insert(token.clone(), state);
        }
        let kind = match self.states.borrow()[&token].kind {
            "Map" => Kind::Map,
            "Set" => Kind::Set,
            _ => Kind::Owned,
        };
        if kind == Kind::Owned {
            self.variables.insert(token.clone());
        }
        self.reassigned.insert(token.clone());
        Ok(Some(Term::place(token, kind)))
    }

    fn start_of(
        &self,
        file: FileId,
        symbol: SymbolId,
        name: &str,
    ) -> Result<Option<(&'static str, String)>> {
        let own = &self.project.files[file];
        let is_variable = own.semantic.scoping().symbol_is_mutated(symbol);
        let value = |value: &Value| match value {
            Value::Null => "Some(Value::Null)".into(),
            value => format!("Some({})", value_code(value)),
        };
        let collection = |kind: &str, items: &Value| {
            let kind = if kind == "Map" { "Map" } else { "Set" };
            let is_empty = items.as_array().is_none_or(Vec::is_empty);
            let start = match is_empty {
                true => format!("{kind}::default"),
                false => format!("|| {kind}::new({})", value_code(items)),
            };
            (kind, start)
        };
        let known = match self.known(name) {
            Some(known) if self.graph.holds_environment(known) => {
                return stop("reads the environment");
            }
            Some(known) => match (self.graph.item(known), self.graph.collection(known)) {
                (Item::Undefined, _) => Some(("Option<Value>", "None".into())),
                (_, Some((kind @ ("Map" | "Set"), items))) => Some(collection(kind, &items)),
                _ => {
                    let known = self.graph.plain(known, 0);
                    known.map(|known| ("Option<Value>", value(&known)))
                }
            },
            None => match own
                .initializer(symbol)
                .map(Expression::get_inner_expression)
            {
                Some(Expression::NewExpression(new)) if new.arguments.is_empty() => {
                    match &new.callee {
                        Expression::Identifier(name) if name.name == "Map" => {
                            Some(collection("Map", &Value::Null))
                        }
                        Expression::Identifier(name) if name.name == "Set" => {
                            Some(collection("Set", &Value::Null))
                        }
                        _ => None,
                    }
                }
                Some(start) => json::literal(start).map(|start| ("Option<Value>", value(&start))),
                None if is_variable => Some(("Option<Value>", "None".into())),
                None => None,
            },
        };
        match known {
            Some((kind @ "Option<Value>", start)) => Ok(Some((kind, format!("|| {start}")))),
            Some(known) => Ok(Some(known)),
            None if is_variable => stop(format!("uses the variable `{name}`, which changes")),
            None => Ok(None),
        }
    }

    pub fn shared_in(&self, code: &str, is_given: bool) -> Vec<Shared> {
        let states = self.states.borrow();
        let used = states.iter().filter(|(token, _)| mentions(code, token));
        let mut names: Vec<String> = Vec::new();
        used.map(|(token, state)| {
            let scoping = self.project.files[state.file].semantic.scoping();
            let original = scoping.symbol_name(state.symbol).to_string();
            let name = snake(&original);
            let name = locks::name_for(code, &name, |name| {
                self.mode.reserved.contains(name) || names.iter().any(|own| own == name)
            });
            names.push(name.clone());
            Shared {
                token: token.clone(),
                name,
                original,
                lock: state.lock.clone(),
                access: match (is_given, locks::is_changed_in(code, token)) {
                    (false, _) => Access::Guard,
                    (true, true) => Access::Write,
                    (true, false) => Access::Read,
                },
            }
        })
        .collect()
    }

    pub fn states_of(&self, body: &str, helpers: &[Helper]) -> Vec<State> {
        let states = self.states.borrow();
        let is_used = |state: &&State| {
            mentions(body, &state.lock)
                || helpers
                    .iter()
                    .any(|helper| mentions(&helper.body, &state.lock))
        };
        states.values().filter(is_used).cloned().collect()
    }

    pub fn with_locks(&self, code: String) -> Result<String> {
        match has_state(&code) {
            true => locks::locked(&code, &self.shared_in(&code, false)),
            false => Ok(code),
        }
    }
}
