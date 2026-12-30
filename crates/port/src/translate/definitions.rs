use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, hash_map::DefaultHasher},
    fmt::{self, Write},
    hash::Hasher,
    rc::Rc,
};

use super::{
    Result,
    functions::{Function, Key},
};

pub type Functions = BTreeMap<Key, Rc<Function>>;

#[derive(Default)]
struct Digest(DefaultHasher);

impl fmt::Write for Digest {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.write(text.as_bytes());
        Ok(())
    }
}

pub fn digest(value: impl fmt::Debug) -> u64 {
    let mut digest = Digest::default();
    let _ = write!(digest, "{value:?}");
    digest.0.finish()
}

const SAME_FAILURES: usize = 4;

type Found = Option<Rc<Function>>;

#[derive(Default)]
pub struct Definitions {
    known: RefCell<HashMap<u64, Vec<Rc<Definition>>>>,
    used: RefCell<Vec<(Key, Found)>>,
    open: Cell<usize>,
}

struct Definition {
    given: Vec<(Key, Rc<Function>)>,
    looked_up: Vec<(Key, Found)>,
    made: Functions,
    result: Result<bool>,
}

impl Definition {
    fn fits(&self, functions: &Functions) -> bool {
        let is_given = |(key, own): &(Key, Rc<Function>)| functions.get(key) == Some(own);
        let is_free = |(key, own): &(Key, Found)| match functions.get(key) {
            Some(other) => own.as_ref() == Some(other),
            None => true,
        };
        self.given.iter().all(is_given) && self.looked_up.iter().all(is_free)
    }
}

fn failed_again(all: &[Rc<Definition>]) -> Option<Result<bool>> {
    let last = all.last()?.result.as_ref().err()?;
    let is_same = |own: &Rc<Definition>| {
        own.result
            .as_ref()
            .err()
            .is_some_and(|own| own.is_like(last))
    };
    let count = all.iter().rev().take_while(|own| is_same(own)).count();
    (count >= SAME_FAILURES).then(|| Err(last.clone()))
}

impl Definitions {
    pub fn forget(&self) {
        self.known.borrow_mut().clear();
    }

    pub fn uses(&self, key: Key, function: &Rc<Function>) {
        if self.open.get() > 0 {
            self.used.borrow_mut().push((key, Some(function.clone())));
        }
    }

    pub fn known(&self, place: u64, functions: &mut Functions) -> Option<Result<bool>> {
        let all = self.known.borrow();
        let all = all.get(&place)?;
        let Some(known) = all.iter().find(|own| own.fits(functions)) else {
            return failed_again(all);
        };
        for (key, function) in &known.made {
            functions.insert(*key, function.clone());
        }
        if self.open.get() > 0 {
            let mut used = self.used.borrow_mut();
            let given = known.given.iter().cloned();
            used.extend(given.map(|(key, own)| (key, Some(own))));
            used.extend(known.looked_up.iter().cloned());
        }
        Some(known.result.clone())
    }

    pub fn start(&self) -> usize {
        self.open.set(self.open.get() + 1);
        self.used.borrow().len()
    }

    pub fn finish(
        &self,
        start: usize,
        place: u64,
        key: Option<Key>,
        (before, after): (&Functions, &Functions),
        result: Option<Result<bool>>,
    ) {
        let mut used = self.used.borrow_mut();
        let mut found: BTreeMap<Key, Vec<Found>> = BTreeMap::new();
        for (at, own) in used.drain(start..).filter(|(own, _)| Some(*own) != key) {
            let all = found.entry(at).or_default();
            if !all.contains(&own) {
                all.push(own);
            }
        }
        if let Some(key) = key {
            found.insert(key, vec![after.get(&key).cloned()]);
        }
        let mut given = Vec::new();
        let mut looked_up = Vec::new();
        for (key, all) in found {
            match before.get(&key) {
                Some(own) => given.push((key, own.clone())),
                None => looked_up.extend(all.into_iter().map(|own| (key, own))),
            }
        }
        self.open.set(self.open.get() - 1);
        if self.open.get() > 0 {
            used.extend(given.iter().map(|(key, own)| (*key, Some(own.clone()))));
            used.extend(looked_up.iter().cloned());
        }
        let Some(result) = result else {
            return;
        };
        let is_new = |(key, own): &(&Key, &Rc<Function>)| before.get(key) != Some(own);
        let made = after.iter().filter(is_new);
        let made = made.map(|(key, own)| (*key, own.clone())).collect();
        let definition = Rc::new(Definition {
            given,
            looked_up,
            made,
            result,
        });
        let mut known = self.known.borrow_mut();
        known.entry(place).or_default().push(definition);
    }
}
