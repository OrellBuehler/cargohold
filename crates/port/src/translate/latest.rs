use oxc::{
    ast::{
        AstKind,
        ast::{AssignmentOperator, Expression, Statement},
    },
    semantic::SymbolId,
    span::GetSpan,
};

use super::{
    Kind, Local, Part, Result, Term, Translator,
    changes::Target,
    dates::is_nothing,
    mentions, part, stop,
    stores::{STORED, changes_order},
};

pub struct Latest<'a> {
    list: &'a Expression<'a>,
    is_new: bool,
    pushes: Vec<u32>,
}

impl<'a> Translator<'_, 'a> {
    pub fn latest_of(&self, symbol: SymbolId, init: Option<&Expression<'a>>) -> Option<Latest<'a>> {
        let file = &self.project.files[self.file];
        let nodes = file.semantic.nodes();
        let text = |own: &dyn GetSpan| own.span().source_text(file.source).replace("?.", ".");
        let is_new = init.is_some_and(|init| !is_nothing(init));
        if is_new && !self.is_new(init?) {
            return None;
        }
        let declaration = nodes.parent_id(file.semantic.scoping().symbol_declaration(symbol));
        let mut starts = Vec::new();
        if is_new {
            starts.push(declaration);
        }
        for reference in file.semantic.symbol_references(symbol) {
            if !reference.is_write() {
                continue;
            }
            let node = nodes.parent_id(reference.node_id());
            let statement = nodes.parent_id(node);
            let (AstKind::AssignmentExpression(own), AstKind::ExpressionStatement(_)) =
                (nodes.kind(node), nodes.kind(statement))
            else {
                return None;
            };
            if own.operator != AssignmentOperator::Assign {
                return None;
            }
            if is_nothing(&own.right) {
                continue;
            }
            if !self.is_new(&own.right) {
                return None;
            }
            starts.push(statement);
        }
        let mut list: Option<&'a Expression<'a>> = None;
        let mut pushes = Vec::new();
        for start in starts {
            let steps = match nodes.parent_kind(start) {
                AstKind::BlockStatement(block) => &block.body,
                AstKind::FunctionBody(body) => &body.statements,
                _ => return None,
            };
            let span = nodes.kind(start).span();
            let at = steps.iter().position(|own| own.span() == span)?;
            let Statement::ExpressionStatement(next) = steps.get(at + 1)? else {
                return None;
            };
            let Expression::CallExpression(call) = next.expression.get_inner_expression() else {
                return None;
            };
            let Some(Part::Static(callee)) = part(&call.callee) else {
                return None;
            };
            let [value] = call.arguments.as_slice() else {
                return None;
            };
            let Expression::Identifier(value) = value.as_expression()?.get_inner_expression()
            else {
                return None;
            };
            let is_same = list.is_none_or(|list| text(list) == text(&callee.object));
            if callee.property.name != "push" || self.symbol(value) != Some(symbol) || !is_same {
                return None;
            }
            list = Some(&callee.object);
            pushes.push(next.span.start);
        }
        let list = list?;
        let block = nodes.parent_kind(declaration).span();
        let from = nodes.kind(declaration).span().end;
        let rest = &file.source[from as usize..block.end as usize];
        (!changes_order(rest, &text(list))).then_some(Latest {
            list,
            is_new,
            pushes,
        })
    }

    pub fn declare_latest(
        &mut self,
        (symbol, name): (SymbolId, &str),
        init: Option<&Expression<'a>>,
        latest: Latest<'a>,
        lines: &mut Vec<String>,
    ) -> Result<()> {
        let list = self.target_of(latest.list, Vec::new())?;
        let at = self.name(&format!("{name}At"));
        self.variables.insert(at.clone());
        self.changed.insert(at.clone());
        let target = list.deeper(vec![format!("&{at}")]);
        let place = Term::place(self.place_of(&target), Kind::Json);
        self.locals.insert(symbol, Local::Term(place));
        self.aliases.insert(symbol, target.clone());
        self.stored.extend(latest.pushes);
        lines.push(match init.filter(|_| latest.is_new) {
            Some(init) => {
                let first = self.set_latest(&target, init)?;
                first.replace(&format!("\n{at} = "), &format!("\nlet {at} = "))
            }
            None => format!("let {at} = String::new();"),
        });
        Ok(())
    }

    fn uses_end(&self, symbol: SymbolId) -> u32 {
        let semantic = &self.project.files[self.file].semantic;
        let uses = semantic.symbol_references(symbol);
        let ends = uses.map(|own| semantic.reference_span(own).end);
        ends.max().unwrap_or_default()
    }

    pub fn keeps_order(&self, symbol: SymbolId, init: &Expression<'a>, list: &str) -> bool {
        let from = init.span().end;
        let until = self.uses_end(symbol).max(from);
        let source = self.project.files[self.file].source;
        !changes_order(&source[from as usize..until as usize], list)
    }

    pub fn with_steady_key(
        &mut self,
        target: Target,
        (at, name): (usize, &str),
        lines: &mut Vec<String>,
    ) -> Option<Target> {
        let mut keys = target.keys().to_vec();
        let is_lasting = |key: &String| !self.variables.iter().any(|own| mentions(key, own));
        if !keys[..at].iter().all(is_lasting) {
            return None;
        }
        let own = self.name(&format!("{name}At"));
        let key = keys[at].trim_start_matches('&');
        lines.push(match key.ends_with(')') {
            true => format!("let {own} = {key};"),
            false => format!("let {own} = {key}.to_string();"),
        });
        keys[at] = format!("&{own}");
        Some(target.with_keys(keys))
    }

    pub fn last_of(&mut self, init: &Expression<'a>) -> Option<Target> {
        let Some(Part::Call(call)) = part(init) else {
            return None;
        };
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return None;
        };
        let [at] = call.arguments.as_slice() else {
            return None;
        };
        let at = self.value(at.as_expression()?).ok()?;
        if callee.property.name != "at" || at.constant.as_f64() != Some(-1.0) {
            return None;
        }
        let list = self.target_of(&callee.object, Vec::new()).ok()?;
        let place = self.place_of(&list);
        let key = format!("&({place}.length().to_number() - 1.0).to_string()");
        Some(list.deeper(vec![key]))
    }

    pub fn is_latest(&self, target: &Target) -> bool {
        let last = target.keys().last();
        last.is_some_and(|own| self.variables.contains(own.trim_start_matches('&')))
    }

    pub fn set_latest(&mut self, target: &Target, value: &Expression<'a>) -> Result<String> {
        let Some((list, at)) = target.outer() else {
            return stop(STORED);
        };
        let at = at.trim_start_matches('&').to_string();
        if is_nothing(value) {
            return Ok(format!("{at}.clear();"));
        }
        let push = self.append(&list, value, false)?;
        let place = self.place_of(&list);
        Ok(format!(
            "{push}\n{at} = ({place}.length().to_number() - 1.0).to_text();"
        ))
    }
}
