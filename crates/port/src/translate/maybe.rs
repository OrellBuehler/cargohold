use oxc::ast::{
    AstKind,
    ast::{
        AssignmentOperator, AssignmentTarget, BindingPattern, Expression, IfStatement, Statement,
        VariableDeclaration,
    },
};
use oxc::semantic::SymbolId;
use oxc::syntax::operator::UnaryOperator;

use super::{
    Kind, Local, Nothing, Part, Result, Term, Translator,
    blocks::always_leaves,
    can_fail, ends,
    outputs::Output,
    part,
    statements::branch,
    stop,
    values::{bare, is_only_for_need},
};

pub const LINK_OUTPUTS: [Output; 2] = [Output::Link, Output::MaybeLink];
pub const SQL_OUTPUTS: [Output; 4] = [
    Output::Drizzle,
    Output::MaybeDrizzle,
    Output::Sql,
    Output::MaybeSql,
];

pub fn whole(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::Date | Kind::MaybeDate(_) => Some(Kind::Date),
        Kind::Link | Kind::MaybeLink => Some(Kind::Link),
        Kind::Drizzle | Kind::MaybeDrizzle => Some(Kind::Drizzle),
        Kind::Sql | Kind::MaybeSql => Some(Kind::Sql),
        Kind::MaybeTransaction | Kind::Transaction => Some(Kind::Transaction),
        _ => None,
    }
}

fn maybe(kind: Kind, terms: &[&Term]) -> Kind {
    match kind {
        Kind::Date => {
            let mut all = terms.iter().filter_map(|term| nothing_of(term));
            let first = all.next().unwrap_or(Nothing::Either);
            match all.all(|other| other == first) {
                true => Kind::MaybeDate(first),
                false => Kind::MaybeDate(Nothing::Either),
            }
        }
        Kind::Link => Kind::MaybeLink,
        Kind::Sql => Kind::MaybeSql,
        Kind::Transaction => Kind::MaybeTransaction,
        _ => Kind::MaybeDrizzle,
    }
}

fn nothing_of(term: &Term) -> Option<Nothing> {
    match term.kind {
        Kind::MaybeDate(nothing) => Some(nothing),
        Kind::Constant => Some(Nothing::Null),
        Kind::Undefined => Some(Nothing::Undefined),
        _ => None,
    }
}

pub fn owned(term: &Term) -> String {
    let is_date = matches!(term.kind, Kind::Date | Kind::MaybeDate(_));
    match term.is_place && !is_date {
        true => format!("{}.clone()", term.code),
        false => bare(&term.code).into(),
    }
}

pub fn optional(term: &Term) -> Option<String> {
    match term.kind {
        Kind::Constant if term.constant.is_null() => Some("None".into()),
        Kind::Undefined if term.code == "None" => Some("None".into()),
        Kind::MaybeDate(_)
        | Kind::MaybeDrizzle
        | Kind::MaybeLink
        | Kind::MaybeSql
        | Kind::MaybeTransaction => Some(owned(term)),
        Kind::Date | Kind::Drizzle | Kind::Link | Kind::Sql | Kind::Transaction => {
            Some(format!("Some({})", owned(term)))
        }
        _ => None,
    }
}

fn lazy(code: &str) -> String {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    match code.strip_suffix("()") {
        Some(name) if name.chars().all(is_part) => name.into(),
        _ => format!("|| {code}"),
    }
}

pub fn either(yes: &Term, no: &Term) -> Option<(String, String, Kind)> {
    let kind = whole(yes.kind).or(whole(no.kind))?;
    if yes.kind == kind && no.kind == kind {
        return Some((owned(yes), owned(no), kind));
    }
    Some((optional(yes)?, optional(no)?, maybe(kind, &[yes, no])))
}

pub fn first_of(left: &Term, right: &Term) -> Option<Term> {
    let kind = whole(left.kind)?;
    if left.kind == kind {
        return Some(left.clone());
    }
    let left = owned(left);
    let is_nothing = optional(right).is_some_and(|code| code == "None");
    let needed = |some: &str, other: String| {
        format!("match {left} {{\nSome(own) => {some},\nNone => {other},\n}}")
    };
    Some(match right.kind == kind {
        _ if is_nothing => Term::new(left, maybe(kind, &[right])),
        true if is_only_for_need(&right.code) => Term::new(needed("own", owned(right)), kind),
        false if is_only_for_need(&right.code) => {
            Term::new(needed("Some(own)", optional(right)?), maybe(kind, &[right]))
        }
        true => Term::new(
            format!("{left}.unwrap_or_else({})", lazy(&owned(right))),
            kind,
        ),
        false => Term::new(
            format!("{left}.or_else({})", lazy(&optional(right)?)),
            maybe(kind, &[right]),
        ),
    })
}

impl<'a> Translator<'_, 'a> {
    fn makes_link(&self, value: &Expression<'a>) -> Option<Kind> {
        match value.get_inner_expression() {
            Expression::NewExpression(new) if self.snippet(&new.callee) == "`URL`" => {
                Some(Kind::Link)
            }
            Expression::NullLiteral(_) => Some(Kind::Undefined),
            inner if self.snippet(inner) == "`undefined`" => Some(Kind::Undefined),
            inner => match part(inner) {
                Some(Part::Call(call)) if self.snippet(&call.callee) == "`URL.parse`" => {
                    Some(Kind::MaybeLink)
                }
                _ => None,
            },
        }
    }

    pub fn holds_link(&self, symbol: SymbolId, first: &Term) -> Option<Kind> {
        let semantic = &self.project.files[self.file].semantic;
        let mut kinds = vec![match first.kind {
            Kind::Constant if first.constant.is_null() => Kind::Undefined,
            kind => kind,
        }];
        for reference in semantic.symbol_references(symbol) {
            if !reference.is_write() {
                continue;
            }
            let AstKind::AssignmentExpression(assignment) =
                semantic.nodes().parent_kind(reference.node_id())
            else {
                return None;
            };
            kinds.push(self.makes_link(&assignment.right)?);
        }
        let is_link = kinds
            .iter()
            .all(|kind| matches!(kind, Kind::Link | Kind::MaybeLink | Kind::Undefined));
        if !is_link || kinds.iter().all(|kind| *kind == Kind::Undefined) {
            return None;
        }
        Some(match kinds.iter().all(|kind| *kind == Kind::Link) {
            true => Kind::Link,
            false => Kind::MaybeLink,
        })
    }

    pub fn kept_link(&self, place: &Term, value: &Term) -> Result<String> {
        match (place.kind, value.kind, optional(value)) {
            (Kind::Link, Kind::Link, _) => Ok(owned(value)),
            (Kind::MaybeLink, _, Some(value)) => Ok(value),
            _ => stop("keeps a value in place of an address"),
        }
    }

    pub fn tried_link(
        &mut self,
        declaration: &'a VariableDeclaration<'a>,
        next: Option<&'a Statement<'a>>,
        output: Option<Output>,
    ) -> Result<Option<String>> {
        let ([declarator], Some(Statement::TryStatement(tried))) =
            (declaration.declarations.as_slice(), next)
        else {
            return Ok(None);
        };
        let (BindingPattern::BindingIdentifier(name), None, None, Some(handler)) = (
            &declarator.id,
            &declarator.init,
            &tried.finalizer,
            &tried.handler,
        ) else {
            return Ok(None);
        };
        let [Statement::ExpressionStatement(step)] = tried.block.body.as_slice() else {
            return Ok(None);
        };
        let Expression::AssignmentExpression(assignment) = &step.expression else {
            return Ok(None);
        };
        let symbol = name.symbol_id();
        let is_own = matches!(&assignment.left, AssignmentTarget::AssignmentTargetIdentifier(own)
            if self.symbol(own) == Some(symbol));
        let semantic = &self.project.files[self.file].semantic;
        let writes = semantic.symbol_references(symbol);
        if !is_own
            || assignment.operator != AssignmentOperator::Assign
            || self.makes_link(&assignment.right) != Some(Kind::Link)
            || writes.filter(|reference| reference.is_write()).count() != 1
            || !ends(&handler.body.body)
        {
            return Ok(None);
        }
        let throws = std::mem::replace(&mut self.mode.throws, true);
        let link = self.value(&assignment.right);
        self.mode.throws = throws;
        let link = link?;
        let Some(link) = link.code.strip_suffix('?').filter(|code| !can_fail(code)) else {
            return Ok(None);
        };
        let link = link.to_string();
        let (error, steps) = self.handled(handler, output)?;
        if !always_leaves(&steps) {
            return Ok(None);
        }
        let name = self.name(name.name.as_str());
        self.locals
            .insert(symbol, Local::Term(Term::place(&*name, Kind::Link)));
        Ok(Some(match error.as_str() {
            "_" => format!("let Ok({name}) = {link} else {{\n{steps}\n}};"),
            _ => format!(
                "let {name} = match {link} {{\nOk({name}) => {name},\nErr({error}) => {{\n{steps}\n}}\n}};"
            ),
        }))
    }

    pub fn without_nothing(
        &mut self,
        own: &'a IfStatement<'a>,
        output: Option<Output>,
    ) -> Result<Option<String>> {
        let Expression::UnaryExpression(test) = own.test.get_inner_expression() else {
            return Ok(None);
        };
        let Expression::Identifier(name) = test.argument.get_inner_expression() else {
            return Ok(None);
        };
        let steps: &'a [Statement<'a>] = branch(&own.consequent);
        if test.operator != UnaryOperator::LogicalNot || own.alternate.is_some() || !ends(steps) {
            return Ok(None);
        }
        let Some(symbol) = self.symbol(name) else {
            return Ok(None);
        };
        let place = match self.locals.get(&symbol) {
            Some(Local::Term(term)) if term.is_place => term.clone(),
            _ => return Ok(None),
        };
        let kind = match place.kind {
            Kind::MaybeDate(_) | Kind::MaybeDrizzle | Kind::MaybeLink | Kind::MaybeTransaction => {
                whole(place.kind).unwrap_or(place.kind)
            }
            _ => return Ok(None),
        };
        let place = place.code;
        let locals = self.locals.clone();
        let steps = self.statements(steps, output, None)?;
        self.locals = locals;
        let known = Local::Term(Term::place(&*place, kind));
        self.locals.insert(symbol, known);
        Ok(Some(format!(
            "let Some({place}) = {place} else {{\n{steps}\n}};"
        )))
    }
}
