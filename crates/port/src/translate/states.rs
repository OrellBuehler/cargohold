use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use oxc::{
    ast::ast::{BindingIdentifier, Expression},
    semantic::SymbolId,
};
use serde_json::Value;

use super::{
    Helper, Kind, Local, Result, Stop, Term, Translator,
    locks::{self, Access, Shared},
    mentions, stop,
};
use crate::{
    graph::Item,
    json,
    project::{FileId, Resolved},
    rust::{snake, value_code},
};

const STATE: &str = "state_of_the_app_";
const LOCK: &str = "lock_of_the_app_";
pub const SHARED: &str = "changes a value in a function that is given to another one";

#[derive(Clone, Debug)]
pub struct State {
    pub file: FileId,
    pub symbol: SymbolId,
    pub lock: String,
    pub kind: &'static str,
    pub start: String,
    pub is_local: bool,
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
                is_local: false,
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

    pub fn share(
        &mut self,
        identifier: &BindingIdentifier<'a>,
        lines: &mut [String],
    ) -> Result<()> {
        let symbol = identifier.symbol_id();
        if !self.mode.shared.contains(&(self.file, symbol)) {
            return Ok(());
        }
        let Some(Local::Term(term)) = self.locals.get(&symbol).cloned() else {
            return stop(SHARED);
        };
        let line = lines.last().and_then(|line| {
            let line = line.strip_prefix("let ")?.strip_suffix(';')?;
            let (place, start) = line.split_once(" = ")?;
            let name = place.split(':').next()?;
            (name == term.code && !self.aliases.contains_key(&symbol)).then_some(start)
        });
        let (kind, own, start) = match (line, term.kind) {
            (Some(start), Kind::Map) => ("Map", Kind::Map, start.to_string()),
            (Some(start), Kind::Set) => ("Set", Kind::Set, start.to_string()),
            (Some(start), Kind::Owned) => ("Option<Value>", Kind::Owned, start.to_string()),
            (Some(start), Kind::Document) => {
                let start = self.json_option(&Term::new(start, Kind::Document), true)?;
                ("Option<Value>", Kind::Owned, start)
            }
            _ => return stop(SHARED),
        };
        let lock = self.name(&format!("{}_lock", term.code));
        if let Some(line) = lines.last_mut() {
            *line = format!("let {lock}: Common<{kind}> = Common::new({start});");
        }
        let token = format!("{STATE}{}_{}", self.file, symbol.index());
        self.variables.remove(&term.code);
        self.reassigned.remove(&term.code);
        self.reassigned.insert(token.clone());
        if own == Kind::Owned {
            self.variables.insert(token.clone());
        }
        let state = State {
            file: self.file,
            symbol,
            lock,
            kind,
            start,
            is_local: true,
        };
        self.states.borrow_mut().insert(token.clone(), state);
        self.locals
            .insert(symbol, Local::Term(Term::place(token, own)));
        Ok(())
    }

    pub fn shares(&self, code: &str) -> Stop {
        let mut locals = self.locals.iter();
        let own = locals.find_map(|(symbol, local)| match local {
            Local::Term(term) if term.code == code => Some((*symbol, term.kind)),
            _ => None,
        });
        match own {
            Some((symbol, Kind::Document | Kind::Map | Kind::Owned | Kind::Set)) => {
                Stop::Shares((self.file, symbol), SHARED)
            }
            _ => Stop::Reason(SHARED.into()),
        }
    }

    fn is_own(&self, state: &State) -> bool {
        state.is_local && state.file == self.file && self.locals.contains_key(&state.symbol)
    }

    pub fn locks_in(&self, code: &str) -> Vec<String> {
        let states = self.states.borrow();
        let locks = states.values().filter(|state| self.is_own(state));
        let locks = locks.map(|state| state.lock.clone());
        locks.filter(|lock| mentions(code, lock)).collect()
    }

    pub fn has_locks(&self, code: &str) -> bool {
        let states = self.states.borrow();
        states.values().any(|state| mentions(code, &state.lock))
    }

    pub fn kind_of(&self, lock: &str) -> &'static str {
        let states = self.states.borrow();
        let mut locals = states.values().filter(|state| self.is_own(state));
        locals
            .find(|state| state.lock == lock)
            .map_or("Option<Value>", |state| state.kind)
    }

    pub fn is_shared_in(&self, code: &str) -> bool {
        let states = self.states.borrow();
        let mut locals = states.iter().filter(|(_, state)| state.is_local);
        locals.any(|(token, state)| mentions(code, token) || mentions(code, &state.lock))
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
            Some(known)
                if self.graph.holds_environment(known)
                    && !self.is_written(&Resolved::Local(file, symbol)) =>
            {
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
            let own = locks::outside_of_blocks(code, &state.lock);
            let name = locks::name_for(&own, &name, |name| {
                self.mode.reserved.contains(name) || names.iter().any(|own| own == name)
            });
            names.push(name.clone());
            Shared {
                token: token.clone(),
                name,
                original,
                lock: match state.is_local {
                    true => format!("{}.lock()", state.lock),
                    false => format!("{}()", state.lock),
                },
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
        let states = states.values().filter(|state| !state.is_local);
        states.filter(is_used).cloned().collect()
    }

    pub fn with_own_locks(&self, code: String) -> Result<String> {
        let mut states = self.shared_in(&code, false);
        states.retain(|own| locks::is_changed_in(&code, &own.token));
        locks::locked(&code, &states)
    }

    pub fn with_locks(&self, code: String) -> Result<String> {
        match has_state(&code) {
            true => locks::locked(&code, &self.shared_in(&code, false)),
            false => Ok(code),
        }
    }
}
