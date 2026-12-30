use super::{
    LATER_WAIT, Result, WAIT,
    blocks::{always_leaves, arms, end_of, head_and_block, is_value, leaves, statements},
    loops, mentions, places, replaced, stop,
};
use crate::rust::{Before, is_keyword, names};

const BLOCK: char = '\u{2}';
const COPIES: &[&str] = &[".clone()", ".entries()", ".keys()", ".values()"];

pub struct Shared {
    pub token: String,
    pub name: String,
    pub original: String,
    pub lock: String,
    pub access: Access,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Access {
    Guard,
    Read,
    Write,
}

enum Piece {
    Code(String),
    Lock(usize),
}

struct Lock {
    at: usize,
    is_changed: bool,
}

struct Placer<'t> {
    values: &'t [Shared],
    blocks: Vec<String>,
    locks: Vec<Lock>,
    pieces: Vec<Piece>,
}

pub fn is_changed_in(code: &str, token: &str) -> bool {
    loops::is_changed_in(code, token)
        || code.contains(&format!("&mut {token}"))
        || ["add", "clear", "delete", "get_mut", "set"]
            .iter()
            .any(|method| code.contains(&format!("{token}.{method}(")))
}

pub fn name_for(code: &str, name: &str, is_reserved: impl Fn(&str) -> bool) -> String {
    let base = match is_keyword(name) {
        true => format!("{name}_"),
        false => name.into(),
    };
    let mut name = base.clone();
    let mut number = 2;
    let used = names(code);
    let is_used = |name: &str| {
        used.iter()
            .any(|own| own.text == name && own.before != Before::Dot)
    };
    while is_used(&name) || is_reserved(&name) {
        name = format!("{base}_{number}");
        number += 1;
    }
    name
}

fn named(code: &str, token: &str, name: &str, access: Access) -> String {
    let mut text = String::new();
    let mut end = 0;
    for at in places(code, token) {
        let after = at + token.len();
        let is_whole = !code[after..].starts_with(['.', '?', '[', '(']);
        let before = &code[end..at];
        let (before, start) = match (access, is_whole) {
            (Access::Guard, true) if before.ends_with('&') => (before, "*"),
            (Access::Write, true) if before.ends_with("&mut ") => {
                (before.trim_end_matches("&mut "), "")
            }
            (Access::Write, true) if before.ends_with('&') => (before, "*"),
            (Access::Read, true) if before.ends_with('&') => (before.trim_end_matches('&'), ""),
            _ => (before, ""),
        };
        text.push_str(before);
        text.push_str(start);
        text.push_str(name);
        end = after;
    }
    text + &code[end..]
}

pub fn locked(code: &str, values: &[Shared]) -> Result<String> {
    if !values.iter().any(|own| mentions(code, &own.token)) {
        return Ok(code.into());
    }
    let mut placer = Placer::new(values);
    let code = placer.apart(code)?;
    placer.block(&code, &[], true)?;
    let code = placer.written();
    Ok(placer.together(code, |_| Access::Guard))
}

pub fn given(code: &str, values: &[Shared]) -> Result<String> {
    let mut placer = Placer::new(values);
    let code = placer.apart(code)?;
    Ok(placer.together(code, |own| own.access))
}

fn async_block(code: &str) -> Option<(usize, usize)> {
    let starts = ["async {", "async move {"].iter();
    let at = starts
        .filter_map(|start| Some(code.find(start)? + start.len() - 1))
        .min()?;
    Some((at, end_of(code, at)))
}

pub fn outside_of_blocks(code: &str, lock: &str) -> String {
    let mut text = String::new();
    let mut rest = code;
    while let Some((at, end)) = async_block(rest) {
        let is_own = mentions(&rest[at..end], lock);
        text.push_str(&rest[..if is_own { at } else { end }]);
        rest = &rest[end..];
    }
    text + rest
}

fn wait_in(code: &str) -> Option<usize> {
    let places = [WAIT, LATER_WAIT];
    places.iter().filter_map(|wait| code.find(wait)).min()
}

fn waits(code: &str) -> bool {
    wait_in(code).is_some()
}

impl<'t> Placer<'t> {
    fn new(values: &'t [Shared]) -> Self {
        Self {
            values,
            blocks: Vec::new(),
            locks: Vec::new(),
            pieces: Vec::new(),
        }
    }

    fn apart(&mut self, code: &str) -> Result<String> {
        let mut text = String::new();
        let mut rest = code;
        while let Some((at, end)) = async_block(rest) {
            let inner = &rest[at + 1..end - 1];
            text.push_str(&rest[..=at]);
            text.push_str(&format!("{BLOCK}{}{BLOCK}}}", self.blocks.len()));
            self.blocks
                .push(format!("\n{}\n", locked(inner.trim(), self.values)?));
            rest = &rest[end..];
        }
        Ok(text + rest)
    }

    fn together(&self, mut code: String, access: impl Fn(&Shared) -> Access) -> String {
        for own in self.values {
            code = named(&code, &own.token, &own.name, access(own));
        }
        for (at, block) in self.blocks.iter().enumerate() {
            code = code.replace(&format!("{BLOCK}{at}{BLOCK}"), block);
        }
        code
    }

    fn copied_once(&self, at: usize) -> Option<String> {
        let [Piece::Lock(id), Piece::Code(copy), Piece::Code(end)] = self.pieces.get(at..at + 3)?
        else {
            return None;
        };
        let own = &self.values[self.locks[*id].at];
        let (place, value) = copy.split_once(" = ")?;
        let rest = value.strip_prefix(&own.token)?;
        let is_copy = *end == format!("drop({});", own.token) && !mentions(rest, &own.token);
        is_copy.then(|| format!("{place} = {}{rest}", own.lock))
    }

    fn written(&self) -> String {
        let mut skipped = 0;
        let lines = self.pieces.iter().enumerate().filter_map(|(at, piece)| {
            if at < skipped {
                return None;
            }
            if let Some(copy) = self.copied_once(at) {
                skipped = at + 3;
                return Some(copy);
            }
            Some(self.line(piece))
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    fn line(&self, piece: &Piece) -> String {
        match piece {
            Piece::Code(code) => code.clone(),
            Piece::Lock(id) => {
                let lock = &self.locks[*id];
                let own = &self.values[lock.at];
                let place = if lock.is_changed { "let mut" } else { "let" };
                format!("{place} {} = {};", own.token, own.lock)
            }
        }
    }

    fn waits(&self, code: &str) -> bool {
        waits(code) || self.values.iter().any(|own| code.contains(&own.lock))
    }

    fn used(&self, code: &str) -> Vec<usize> {
        let values = self.values.iter().enumerate();
        values
            .filter(|(_, own)| mentions(code, &own.token))
            .map(|(at, _)| at)
            .collect()
    }

    fn code(&mut self, code: impl Into<String>) {
        self.pieces.push(Piece::Code(code.into()));
    }

    fn plain(&mut self, code: impl Into<String>, held: &[usize]) {
        let code = code.into();
        for id in held {
            let lock = &mut self.locks[*id];
            lock.is_changed |= is_changed_in(&code, &self.values[lock.at].token);
        }
        self.code(code);
    }

    fn lock(&mut self, needed: Vec<usize>) -> Vec<usize> {
        needed
            .into_iter()
            .map(|at| {
                let id = self.locks.len();
                self.locks.push(Lock {
                    at,
                    is_changed: false,
                });
                self.pieces.push(Piece::Lock(id));
                id
            })
            .collect()
    }

    fn release(&mut self, held: &mut Vec<usize>) {
        for id in std::mem::take(held) {
            let token = &self.values[self.locks[id].at].token;
            let line = format!("drop({token});");
            self.code(line);
        }
    }

    fn needed(&self, statements: &[&str]) -> Vec<usize> {
        let mut needed = Vec::new();
        for statement in statements {
            needed.extend(self.used(statement));
            if self.waits(statement) {
                break;
            }
        }
        needed.sort_unstable();
        needed.dedup();
        needed
    }

    fn block(&mut self, code: &str, given: &[usize], is_done: bool) -> Result<()> {
        let statements = statements(code);
        let mut held = given.to_vec();
        let mut is_kept = is_done || given.is_empty();
        for (at, statement) in statements.iter().enumerate() {
            let is_last = at + 1 == statements.len();
            let is_used = !self.used(statement).is_empty();
            if self.waits(statement) && is_used {
                let mut rest = statements[at + 1..].iter();
                let is_done =
                    is_kept && !rest.any(|own| self.waits(own) || !self.used(own).is_empty());
                held = self.waiting(statement, std::mem::take(&mut held), is_done)?;
                is_kept |= held.is_empty();
                continue;
            }
            if is_used && held.is_empty() {
                held = self.lock(self.needed(&statements[at..]));
                is_kept = true;
            }
            let is_end = is_last && !is_kept && !leaves(statement);
            if !is_used && (self.waits(statement) || is_end) {
                self.release(&mut held);
            }
            if is_end && is_used && is_value(statement) {
                self.plain(format!("let value = {statement};"), &held);
                self.release(&mut held);
                self.code("value");
            } else {
                self.plain(*statement, &held);
                if is_end {
                    self.release(&mut held);
                }
            }
        }
        if statements.is_empty() && !is_kept {
            self.release(&mut held);
        }
        Ok(())
    }

    fn waiting(
        &mut self,
        statement: &str,
        mut held: Vec<usize>,
        is_done: bool,
    ) -> Result<Vec<usize>> {
        let (before, own) = match statement.strip_prefix("return ") {
            Some(own) => ("return ", own),
            None if statement.starts_with("let ") => match statement.find(" = ") {
                Some(at) => statement.split_at(at + 3),
                None => ("", statement),
            },
            None => ("", statement),
        };
        let word = own.trim_start_matches(|letter| letter != ' ' && letter != '{');
        let label = match own.starts_with('\'') {
            true => &own[..own.len() - word.len() + 1],
            false => "",
        };
        let own = &own[label.len()..];
        if own.starts_with('{') {
            let (_, block, after) = head_and_block(own).unwrap_or_default();
            self.code(format!("{before}{{"));
            self.block(block, &held, is_done)?;
            self.code(format!("}}{after}"));
            return Ok(Vec::new());
        }
        if own.starts_with("if ") {
            return self.branches(before, own, held, is_done);
        }
        if own.starts_with("match ") {
            let Some((head, body, after)) = head_and_block(own) else {
                return self.mixed(statement);
            };
            let head = match self.used(head).is_empty() {
                true => head.to_string(),
                false if self.waits(head) => return self.mixed(head),
                false => self.copied(head, &mut held)?,
            };
            self.release(&mut held);
            self.code(format!("{before}{head}{{"));
            for (pattern, code) in arms(body) {
                self.code(format!("{pattern} => {{"));
                self.block(code, &[], true)?;
                self.code("}");
            }
            self.code(format!("}}{after}"));
            return Ok(Vec::new());
        }
        if ["for ", "loop ", "while "]
            .iter()
            .any(|start| own.starts_with(start))
        {
            let Some((head, body, after)) = head_and_block(own) else {
                return self.mixed(statement);
            };
            let head = match (self.used(head).is_empty(), own.starts_with("for ")) {
                (true, _) => head.to_string(),
                (false, true) if !self.waits(head) => self.copied(head, &mut held)?,
                _ => return self.mixed(head),
            };
            self.release(&mut held);
            self.code(format!("{label}{head}{{"));
            self.block(body, &[], true)?;
            self.code(format!("}}{after}"));
            return Ok(Vec::new());
        }
        let wait = wait_in(statement).unwrap_or(statement.len());
        let is_apart = self.used(&statement[wait..]).is_empty();
        if !is_apart || wait_in(statement).is_none() && !self.used(statement).is_empty() {
            return self.mixed(statement);
        }
        let statement = self.copied(statement, &mut held)?;
        self.release(&mut held);
        self.code(statement);
        Ok(held)
    }

    fn hold(&mut self, code: &str, held: &mut Vec<usize>) {
        if held.is_empty() {
            *held = self.lock(self.used(code));
        }
    }

    fn branches(
        &mut self,
        before: &str,
        code: &str,
        mut held: Vec<usize>,
        is_done: bool,
    ) -> Result<Vec<usize>> {
        let mut parts = Vec::new();
        let mut rest = code;
        let after = loop {
            let Some((head, block, after)) = head_and_block(rest) else {
                return self.mixed(code);
            };
            parts.push((head, block));
            match after.strip_prefix("else") {
                Some(next) => rest = next.trim_start(),
                None => break after,
            }
        };
        if self.waits(parts[0].0) {
            self.release(&mut held);
        }
        let is_used = |own: &Self| {
            let mut heads = parts.iter().map(|(head, _)| *head);
            heads.any(|head| !own.used(head).is_empty())
        };
        if is_used(self) {
            if let Some((head, _)) = parts.iter().find(|(head, _)| self.waits(head)) {
                return self.mixed(match self.used(head).is_empty() {
                    true => code,
                    false => head,
                });
            }
            self.hold(code, &mut held);
        } else if parts[1..].iter().any(|(head, _)| self.waits(head)) {
            self.release(&mut held);
        }
        let mut start = before.to_string();
        for (head, block) in &parts {
            self.plain(format!("{start}{head}{{"), &held);
            self.block(block, &held, is_done)?;
            start = "} else ".into();
        }
        let has_last = parts.last().is_some_and(|(head, _)| head.is_empty());
        let can_go_on = has_last || !parts.iter().all(|(_, block)| always_leaves(block));
        if can_go_on && !has_last && !is_done && !held.is_empty() {
            self.code("} else {");
            self.release(&mut held);
        }
        self.code(format!("}}{after}"));
        Ok(match can_go_on {
            true => Vec::new(),
            false => held,
        })
    }

    fn copied(&mut self, code: &str, held: &mut Vec<usize>) -> Result<String> {
        self.hold(code, held);
        let mut code = code.to_string();
        for at in self.used(&code) {
            let own = &self.values[at];
            if is_changed_in(&code, &own.token) {
                return self.mixed(&code);
            }
            let entry = code.find(&format!("{}.get(", own.token)).map(|at| {
                let start = at + own.token.len() + ".get".len();
                code[at..end_of(&code, start)].to_string()
            });
            let calls = COPIES.iter().map(|call| format!("{}{call}", own.token));
            let uses = places(&code, &own.token).count();
            let value = calls
                .chain(entry)
                .find(|call| code.matches(call.as_str()).count() == uses);
            let name = name_for(&code, &format!("{}_now", own.name), |_| false);
            let copy = match &value {
                Some(value) if value.contains(".get(") => format!("{value}.cloned()"),
                Some(value) => value.clone(),
                None => format!("{}.clone()", own.token),
            };
            code = match value {
                Some(value) => code
                    .replace(&format!("{value}.cloned()"), &value)
                    .replace(&value, &name),
                None => replaced(&code, &own.token, &name),
            };
            self.plain(format!("let {name} = {copy};"), held);
        }
        Ok(code)
    }

    fn mixed<T>(&self, code: &str) -> Result<T> {
        let used = self.used(code);
        let name = used.first().map_or("", |at| &self.values[*at].original);
        stop(format!("waits while it uses `{name}`, which changes"))
    }
}
