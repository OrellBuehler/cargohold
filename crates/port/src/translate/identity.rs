use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrayExpressionElement, BinaryOperator, CallExpression, Expression, LogicalOperator,
            ObjectPropertyKind,
        },
    },
    semantic::{NodeId, SymbolId},
};

use super::{
    Kind, Local, Part, Result, Translator,
    copies::{
        COPYING, Copies, FINDING, PAIRS, SORTING, Search, VISITING, argument, before, path_in,
        starts_like,
    },
    part,
    shares::{Step, literal_key, step},
    source_of, stop,
};

const MAX_STEPS: usize = 12;
pub const SEARCHING: &[&str] = &["includes", "indexOf", "lastIndexOf"];

type Origin = (SymbolId, Vec<Step>);

fn choices<'e, 'a>(value: &'e Expression<'a>) -> Vec<&'e Expression<'a>> {
    match value.get_inner_expression() {
        Expression::ConditionalExpression(own) => {
            [choices(&own.consequent), choices(&own.alternate)].concat()
        }
        Expression::LogicalExpression(own) => [choices(&own.left), choices(&own.right)].concat(),
        _ => vec![value],
    }
}

impl<'a> Copies<'_, '_, 'a> {
    fn origin(&self, value: &Expression<'a>, steps: usize) -> Option<Origin> {
        if steps > MAX_STEPS {
            return None;
        }
        let steps = steps + 1;
        let deeper = |object: &Expression<'a>, key: Step| {
            let (root, path) = self.origin(object, steps)?;
            Some((root, before(&path, key)))
        };
        match part(value) {
            Some(Part::Static(member)) if member.property.name == "length" => return None,
            Some(Part::Static(member)) => {
                return deeper(&member.object, step(Some(member.property.name.to_string())));
            }
            Some(Part::Computed(member)) => {
                return deeper(&member.object, step(literal_key(&member.expression)));
            }
            Some(Part::Call(call)) => {
                if let Some((other, source)) = self.called(&call.callee) {
                    let returned = other.returned(&source);
                    return returned
                        .iter()
                        .flat_map(|own| choices(own))
                        .find_map(|value| {
                            let (root, path) = other.origin(value, steps)?;
                            let (at, own) = other.parameter_of(&source, root)?;
                            let (root, start) = self.origin(argument(call, at)?, steps)?;
                            Some((root, [start, own, path].concat()))
                        });
                }
                let Some(Part::Static(callee)) = part(&call.callee) else {
                    return None;
                };
                let method = callee.property.name.as_str();
                if FINDING.contains(&method) {
                    return deeper(&callee.object, Step::Any);
                }
                if COPYING.contains(&method) || SORTING.contains(&method) {
                    return self.origin(&callee.object, steps);
                }
                let is_global = matches!(callee.object.get_inner_expression(),
                    Expression::Identifier(_) if self.symbol(&callee.object).is_none());
                return match method {
                    "entries" if is_global => {
                        let (root, path) = self.origin(argument(call, 0)?, steps)?;
                        Some((root, before(&path, Step::Key(PAIRS.into()))))
                    }
                    "from" | "values" if is_global => self.origin(argument(call, 0)?, steps),
                    _ => None,
                };
            }
            None => {}
        }
        match value.get_inner_expression() {
            Expression::Identifier(_) => self.origin_of(self.symbol(value)?, steps),
            Expression::LogicalExpression(own) if own.operator != LogicalOperator::And => {
                let left = self.origin(&own.left, steps);
                left.or_else(|| self.origin(&own.right, steps))
            }
            Expression::ConditionalExpression(own) => {
                let first = self.origin(&own.consequent, steps);
                first.or_else(|| self.origin(&own.alternate, steps))
            }
            Expression::ArrayExpression(array) => match array.elements.as_slice() {
                [ArrayExpressionElement::SpreadElement(own)] => self.origin(&own.argument, steps),
                _ => None,
            },
            _ => None,
        }
    }

    fn origin_of(&self, symbol: SymbolId, steps: usize) -> Option<Origin> {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.scoping().symbol_declaration(symbol);
        let found = match nodes.kind(declared) {
            AstKind::VariableDeclarator(own) => {
                let outer = nodes.parent_kind(nodes.parent_id(declared));
                let source = match (&own.init, outer) {
                    (Some(init), _) => self.origin(init, steps),
                    (None, AstKind::ForOfStatement(outer)) => {
                        let list = self.origin(&outer.right, steps);
                        list.map(|(root, path)| (root, before(&path, Step::Any)))
                    }
                    _ => None,
                };
                source.zip(path_in(&own.id, symbol))
            }
            AstKind::FormalParameter(own) => {
                let list = self.visited_by(declared);
                let list = list.and_then(|list| self.origin(list, steps));
                let item = list.map(|(root, path)| (root, before(&path, Step::Any)));
                item.zip(path_in(&own.pattern, symbol))
            }
            _ => None,
        };
        let found = found.map(|((root, path), (own, _))| {
            let steps = own.into_iter();
            (root, steps.fold(path, |path, own| before(&path, own)))
        });
        let mut writes = semantic.symbol_references(symbol).filter_map(|reference| {
            match nodes.parent_kind(reference.node_id()) {
                AstKind::AssignmentExpression(own) if reference.is_write() => {
                    self.origin(&own.right, steps)
                }
                _ => None,
            }
        });
        found
            .or_else(|| writes.next())
            .or_else(|| Some((symbol, Vec::new())))
    }

    fn visited_by(&self, parameter: NodeId) -> Option<&Expression<'a>> {
        let nodes = self.semantic().nodes();
        let function = self.function_around(parameter)?;
        let AstKind::CallExpression(call) = nodes.parent_kind(self.unwrapped(function)) else {
            return None;
        };
        let first = source_of(nodes.kind(function))?.parameters.items.first()?;
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return None;
        };
        let is_first = first.node_id() == parameter;
        (is_first && VISITING.contains(&callee.property.name.as_str())).then_some(&callee.object)
    }

    fn returns_object(&self, value: &Expression<'a>, steps: usize) -> bool {
        if steps > MAX_STEPS {
            return false;
        }
        if let Some(Part::Call(call)) = part(value) {
            return self.called(&call.callee).is_some_and(|(other, source)| {
                let returned = other.returned(&source);
                returned.iter().flat_map(|own| choices(own)).any(|value| {
                    let origin = other.origin(value, 0);
                    origin.is_some_and(|own| {
                        other.parameter_of(&source, own.0).is_some() && other.is_object(&own)
                    })
                })
            });
        }
        let Some(symbol) = self.symbol(value) else {
            return false;
        };
        let semantic = self.semantic();
        match semantic.symbol_declaration(symbol).kind() {
            AstKind::VariableDeclarator(own) => {
                let init = own.init.as_ref();
                init.is_some_and(|own| self.returns_object(own, steps + 1))
            }
            _ => false,
        }
    }

    fn is_object(&self, (root, path): &Origin) -> bool {
        let uses = self.uses(*root);
        let changes = uses.changes.iter().map(|own| &own.path);
        changes
            .chain(&uses.reads)
            .any(|own| own.len() > path.len() && starts_like(own, path))
    }
}

impl<'a> Translator<'_, 'a> {
    fn memory(&self, copies: &Copies<'_, '_, 'a>, value: &Expression<'a>) -> Option<SymbolId> {
        match part(value) {
            Some(Part::Static(member)) => return self.memory(copies, &member.object),
            Some(Part::Computed(member)) => return self.memory(copies, &member.object),
            Some(Part::Call(_)) => return None,
            None => {}
        }
        let symbol = copies.symbol(value)?;
        let semantic = copies.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.scoping().symbol_declaration(symbol);
        let is_copy = matches!(self.locals.get(&symbol), Some(Local::Term(term))
            if term.kind != Kind::Json && term.code.chars().all(|own| own.is_alphanumeric() || own == '_'));
        let source = match nodes.kind(declared) {
            AstKind::VariableDeclarator(own) => {
                match (&own.init, nodes.parent_kind(nodes.parent_id(declared))) {
                    (Some(init), _) if !is_copy => Some(init),
                    (None, AstKind::ForOfStatement(outer)) => Some(&outer.right),
                    _ => None,
                }
            }
            AstKind::FormalParameter(_) => copies.visited_by(declared),
            _ => None,
        };
        match source {
            Some(source) => self.memory(copies, source),
            None => Some(symbol),
        }
    }

    pub fn check_identity(&self, one: &Expression<'a>, two: &Expression<'a>) -> Result<()> {
        if self.is_set_again(one, two) || self.is_set_again(two, one) {
            return Ok(());
        }
        self.check_same((one, two), |copies, own| copies.origin(own, 0))
    }

    fn is_set_again(&self, value: &Expression<'a>, place: &Expression<'a>) -> bool {
        let Some(Part::Computed(member)) = part(place) else {
            return false;
        };
        let nodes = self.project.files[self.file].semantic.nodes();
        let test = nodes.parent_id(value.get_inner_expression().node_id());
        let AstKind::ConditionalExpression(choice) = nodes.parent_kind(test) else {
            return false;
        };
        let Expression::ObjectExpression(object) = choice.alternate.get_inner_expression() else {
            return false;
        };
        let [
            ObjectPropertyKind::SpreadProperty(all),
            ObjectPropertyKind::ObjectProperty(own),
        ] = object.properties.as_slice()
        else {
            return false;
        };
        let is_equal = matches!(choice.test.get_inner_expression(), Expression::BinaryExpression(own)
            if own.operator == BinaryOperator::StrictEquality && own.node_id() == test);
        let key = own.key.as_expression();
        let object = self.snippet(&member.object);
        is_equal
            && self.snippet(&choice.consequent) == object
            && self.snippet(&all.argument) == object
            && self.snippet(&own.value) == self.snippet(value)
            && key.is_some_and(|key| self.snippet(key) == self.snippet(&member.expression))
    }

    pub fn check_search(&self, call: &CallExpression<'a>) -> Result<()> {
        let (Some(Part::Static(callee)), Some(item)) = (part(&call.callee), argument(call, 0))
        else {
            return Ok(());
        };
        if !SEARCHING.contains(&callee.property.name.as_str()) {
            return Ok(());
        }
        if self.is_global(item) && self.snippet(item) == "`NaN`" {
            return stop("looks for `NaN`");
        }
        let list = &callee.object;
        self.check_same((list, item), |copies, own| {
            let (root, path) = copies.origin(own, 0)?;
            let path = match std::ptr::eq(own, list) {
                true => before(&path, Step::Any),
                false => path,
            };
            Some((root, path))
        })
    }

    fn check_same(
        &self,
        (one, two): (&Expression<'a>, &Expression<'a>),
        origin: impl Fn(&Copies<'_, '_, 'a>, &Expression<'a>) -> Option<Origin>,
    ) -> Result<()> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let (Some(first), Some(second)) = (origin(&copies, one), origin(&copies, two)) else {
            return Ok(());
        };
        let is_alike = first.0 == second.0
            && first.1.len() == second.1.len()
            && starts_like(&first.1, &second.1);
        let is_object = || {
            copies.is_object(&first)
                || copies.is_object(&second)
                || copies.returns_object(one, 0)
                || copies.returns_object(two, 0)
        };
        if !is_alike || !is_object() {
            return Ok(());
        }
        let memory = self.memory(&copies, one);
        match memory.is_some() && memory == self.memory(&copies, two) {
            true => Ok(()),
            false => stop("compares two copies of an object"),
        }
    }
}
