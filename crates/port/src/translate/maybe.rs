use oxc::ast::{
    AstKind,
    ast::{
        AssignmentOperator, AssignmentTarget, BindingPattern, CatchClause, Expression, IfStatement,
        Statement, VariableDeclaration,
    },
};
use oxc::semantic::SymbolId;
use oxc::syntax::operator::UnaryOperator;

use super::{
    Kind, Local, Nothing, Part, Result, Stop, Term, Translator,
    blocks::always_leaves,
    can_fail, ends,
    outputs::{Output, as_result},
    part,
    statements::branch,
    stop,
    values::{bare, is_only_for_need},
    waits,
};

pub const LINK_OUTPUTS: [Output; 2] = [Output::Link, Output::MaybeLink];
pub const SQL_OUTPUTS: [Output; 4] = [
    Output::Drizzle,
    Output::MaybeDrizzle,
    Output::Sql,
    Output::MaybeSql,
];

struct Tried<'a> {
    name: &'a str,
    symbol: SymbolId,
    first: &'a [Statement<'a>],
    value: &'a Expression<'a>,
    last: &'a [Statement<'a>],
    handler: &'a CatchClause<'a>,
}

pub fn whole(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::Date | Kind::MaybeDate(_) => Some(Kind::Date),
        Kind::Link | Kind::MaybeLink => Some(Kind::Link),
        Kind::Drizzle | Kind::MaybeDrizzle => Some(Kind::Drizzle),
        Kind::Map | Kind::MaybeMap => Some(Kind::Map),
        Kind::MaybeSet | Kind::Set => Some(Kind::Set),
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
        Kind::Map => Kind::MaybeMap,
        Kind::Set => Kind::MaybeSet,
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
        | Kind::MaybeMap
        | Kind::MaybeSet
        | Kind::MaybeSql
        | Kind::MaybeTransaction => Some(owned(term)),
        Kind::Date
        | Kind::Drizzle
        | Kind::Link
        | Kind::Map
        | Kind::Set
        | Kind::Sql
        | Kind::Transaction => Some(format!("Some({})", owned(term))),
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
    let left = match owned(left) {
        own if own.starts_with("if ") || own.starts_with("match ") => left.code.clone(),
        own => own,
    };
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

    fn tried_step(
        &self,
        declaration: &'a VariableDeclaration<'a>,
        next: Option<&'a Statement<'a>>,
    ) -> Option<Tried<'a>> {
        let ([declarator], Statement::TryStatement(tried)) =
            (declaration.declarations.as_slice(), next?)
        else {
            return None;
        };
        let (BindingPattern::BindingIdentifier(name), None) = (&declarator.id, &tried.finalizer)
        else {
            return None;
        };
        let init = declarator
            .init
            .as_ref()
            .map(Expression::get_inner_expression);
        let is_empty = match init {
            None | Some(Expression::NullLiteral(_)) => true,
            Some(init) => self.snippet(init) == "`undefined`",
        };
        let handler = tried.handler.as_ref()?;
        let symbol = name.symbol_id();
        let steps = &tried.block.body;
        let (at, assignment) = steps.iter().enumerate().find_map(|(at, step)| match step {
            Statement::ExpressionStatement(step) => match &step.expression {
                Expression::AssignmentExpression(own) => match &own.left {
                    AssignmentTarget::AssignmentTargetIdentifier(name)
                        if self.symbol(name) == Some(symbol) =>
                    {
                        Some((at, own))
                    }
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })?;
        let semantic = &self.project.files[self.file].semantic;
        let mut uses = semantic.symbol_references(symbol);
        let writes = semantic.symbol_references(symbol);
        let is_early = |at: u32| {
            (tried.span.start..assignment.span.end).contains(&at)
                || (handler.span.start..handler.span.end).contains(&at)
        };
        let is_whole = is_empty
            && assignment.operator == AssignmentOperator::Assign
            && writes.filter(|own| own.is_write()).count() == 1
            && uses.all(|own| own.is_write() || !is_early(semantic.reference_span(own).start))
            && ends(&handler.body.body);
        is_whole.then_some(Tried {
            name: name.name.as_str(),
            symbol,
            first: &steps[..at],
            value: &assignment.right,
            last: &steps[at + 1..],
            handler,
        })
    }

    pub fn tried_value(
        &mut self,
        declaration: &'a VariableDeclaration<'a>,
        next: Option<&'a Statement<'a>>,
        output: Option<Output>,
        lines: &mut Vec<String>,
    ) -> Result<bool> {
        let Some(tried) = self.tried_step(declaration, next) else {
            return Ok(false);
        };
        let before = self.clone();
        let throws = std::mem::replace(&mut self.mode.throws, true);
        let jumps = std::mem::take(&mut self.jumps);
        let work = self.work_to_try(&tried);
        self.mode.throws = throws;
        self.jumps = jumps;
        let (work, term) = match work {
            Ok(Some(work)) => work,
            Ok(None) | Err(Stop::Reason(_)) => {
                *self = before;
                return Ok(false);
            }
            Err(stop) => return Err(stop),
        };
        let (error, steps) = self.handled(tried.handler, output)?;
        if !always_leaves(&steps) {
            *self = before;
            return Ok(false);
        }
        let own = self.name(tried.name);
        self.names.remove(&own);
        if term.kind == Kind::Link {
            self.names.insert(own.clone());
            lines.push(match error.as_str() {
                "_" => format!("let Ok({own}) = {work} else {{\n{steps}\n}};"),
                _ => format!(
                    "let {own} = match {work} {{\nOk({own}) => {own},\nErr({error}) => {{\n{steps}\n}}\n}};"
                ),
            });
            let link = Local::Term(Term::place(own, Kind::Link));
            self.locals.insert(tried.symbol, link);
            return Ok(true);
        }
        let code =
            format!("match {work} {{\nOk({own}) => {own},\nErr({error}) => {{\n{steps}\n}}\n}}");
        let term = self.declare_as(tried.name, Term { code, ..term }, lines);
        self.locals.insert(tried.symbol, Local::Term(term));
        Ok(true)
    }

    fn work_to_try(&mut self, tried: &Tried<'a>) -> Result<Option<(String, Term)>> {
        let first = self.statements(tried.first, None, None)?;
        let term = self.any_value(tried.value)?;
        let is_known = matches!(
            term.kind,
            Kind::Document
                | Kind::Documents
                | Kind::Fetched
                | Kind::Fields(_)
                | Kind::Item
                | Kind::Link
                | Kind::Optional
                | Kind::Owned
                | Kind::Text
        );
        if !is_known || term.is_place {
            return Ok(None);
        }
        let mut lines = vec![first];
        let result = match tried.last {
            [] => as_result(&term.code),
            last => {
                let own = self.declare_as(tried.name, term.clone(), &mut lines);
                let name = own.code.clone();
                self.locals.insert(tried.symbol, Local::Term(own));
                lines.push(self.statements(last, None, None)?);
                self.names.remove(&name);
                format!("Ok({name})")
            }
        };
        let first = lines.join("\n");
        if !can_fail(&term.code) && !can_fail(&first) {
            return Ok(None);
        }
        let work = match (first.is_empty() && !can_fail(&result), waits(&first)) {
            (true, _) if !result.starts_with("Ok(") => result,
            (_, false) if !waits(&result) => {
                format!("run(|| -> Result<_> {{\n{first}\n{result}\n}})")
            }
            _ => format!("run_async(async {{\n{first}\n{result}\n}}).await"),
        };
        Ok(Some((work, term)))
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
