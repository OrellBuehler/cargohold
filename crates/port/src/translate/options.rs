use oxc::{
    ast::{
        AstKind,
        ast::{BindingIdentifier, CallExpression, Expression},
    },
    span::GetSpan,
    syntax::operator::LogicalOperator,
};

use super::{
    Kind, Local, Part, Result, Term, Translator,
    callbacks::can_fail,
    closures::outer_of,
    local_api::is_method,
    parts::{PARTS, is_part},
    stop,
    values::Property,
};

pub enum Given<'e, 'a> {
    Known(Box<Term>),
    Own(&'e Expression<'a>),
}

pub enum Options<'e, 'a> {
    One(String, Given<'e, 'a>),
    Sometimes(&'e Expression<'a>, bool, Vec<(String, &'e Expression<'a>)>),
}

impl<'a> Translator<'_, 'a> {
    pub fn declare_options(
        &mut self,
        identifier: &BindingIdentifier<'a>,
        init: &Expression<'a>,
        lines: &mut Vec<String>,
    ) -> Result<bool> {
        let Expression::ObjectExpression(object) = init.get_inner_expression() else {
            return Ok(false);
        };
        let symbol = identifier.symbol_id();
        if !self.are_options(identifier) {
            return Ok(false);
        }
        let mut parts = Vec::new();
        for property in self.properties(object)? {
            let Property::Value(key, value) = property else {
                return Ok(false);
            };
            if self.function_at(value).is_some() {
                return Ok(false);
            }
            let term = self.value(value)?;
            let name = format!("{}_{key}", identifier.name);
            parts.push((key, Local::Term(self.declare_as(&name, term, lines))));
        }
        self.bind_parts(symbol, parts);
        Ok(true)
    }

    fn are_options(&self, identifier: &BindingIdentifier<'a>) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let is_api = |call: &CallExpression<'a>, at| {
            matches!(super::part(&call.callee), Some(Part::Static(callee))
                if is_method(callee.property.name.as_str()))
                && call
                    .arguments
                    .first()
                    .is_some_and(|options| options.span() == at)
        };
        let mut is_given = false;
        for reference in semantic.symbol_references(identifier.symbol_id()) {
            let node = reference.node_id();
            let outer = outer_of(nodes, node);
            match nodes.kind(outer) {
                AstKind::StaticMemberExpression(_) => {}
                AstKind::CallExpression(call) if is_api(call, nodes.kind(node).span()) => {
                    is_given = true;
                }
                AstKind::SpreadElement(_) => {
                    let object = nodes.parent_id(outer);
                    let call = nodes.parent_kind(object);
                    let is_spread = matches!(call, AstKind::CallExpression(call)
                        if is_api(call, nodes.kind(object).span()));
                    if !is_spread {
                        return false;
                    }
                    is_given = true;
                }
                _ => return false,
            }
        }
        is_given
    }

    pub fn options_of<'e>(
        &mut self,
        name: &str,
        options: &'e Expression<'a>,
    ) -> Result<Vec<Options<'e, 'a>>> {
        let Expression::ObjectExpression(object) = options.get_inner_expression() else {
            return match self.known_options(options) {
                Some(known) => Ok(known),
                None => stop(format!("computes the options of `{name}`")),
            };
        };
        let mut all: Vec<Options<'e, 'a>> = Vec::new();
        for property in self.properties(object)? {
            let new = match property {
                Property::Value(key, value) => vec![Options::One(key, Given::Own(value))],
                Property::Spread(value) => match self.known_options(value) {
                    Some(known) => known,
                    None => match self.options_sometimes(value)? {
                        Some(some) => some,
                        None => return stop(format!("spreads the options of `{name}`")),
                    },
                },
                Property::Computed(..) => return stop("has a computed key"),
            };
            for one in &new {
                if let Options::One(key, _) = one {
                    all.retain(|own| !matches!(own, Options::One(own, _) if own == key));
                }
            }
            all.extend(new);
        }
        Ok(all)
    }

    fn known_options<'e>(&self, value: &Expression<'a>) -> Option<Vec<Options<'e, 'a>>> {
        let Some(Local::Term(object)) = self.local_of(value) else {
            return None;
        };
        if object.kind != Kind::Parts || !object.code.starts_with(PARTS) {
            return None;
        }
        let start = format!("{}.", object.code);
        let mut known: Vec<_> = self
            .parts
            .iter()
            .filter_map(|(place, symbol)| Some((*symbol, place.strip_prefix(&start)?)))
            .collect();
        known.sort();
        known
            .into_iter()
            .map(|(symbol, key)| match self.locals.get(&symbol) {
                Some(Local::Term(term)) if is_part(symbol) => {
                    Some(Options::One(key.into(), Given::Known(term.clone().into())))
                }
                _ => None,
            })
            .collect()
    }

    fn options_sometimes<'e>(
        &mut self,
        value: &'e Expression<'a>,
    ) -> Result<Option<Vec<Options<'e, 'a>>>> {
        let choices = match value.get_inner_expression() {
            Expression::ConditionalExpression(choice) => vec![
                (&choice.test, true, &choice.consequent),
                (&choice.test, false, &choice.alternate),
            ],
            Expression::LogicalExpression(choice) if choice.operator == LogicalOperator::And => {
                vec![(&choice.left, true, &choice.right)]
            }
            _ => return Ok(None),
        };
        let mut all = Vec::new();
        for (test, is_met, given) in choices {
            let Expression::ObjectExpression(object) = given.get_inner_expression() else {
                match given.get_inner_expression() {
                    Expression::NullLiteral(_) => continue,
                    Expression::Identifier(name) if name.name == "undefined" => continue,
                    _ => return Ok(None),
                }
            };
            let mut own = Vec::new();
            for property in self.properties(object)? {
                let Property::Value(key, value) = property else {
                    return Ok(None);
                };
                own.push((key, value));
            }
            if !own.is_empty() {
                all.push(Options::Sometimes(test, is_met, own));
            }
        }
        Ok(Some(all))
    }

    pub fn option_sometimes(
        &mut self,
        (test, is_met): (&Expression<'a>, bool),
        given: &[(String, &Expression<'a>)],
        has_request: bool,
    ) -> Result<String> {
        let test = match is_met {
            true => self.condition(test)?,
            false => self.condition(test)?.negate(),
        };
        let mut code = String::from("query");
        for (key, value) in given {
            let given = Given::Own(value);
            let option = self.inside_callback(|own| own.option(key, &given, has_request))?;
            code.push_str(&option);
        }
        match (test.as_constant(), can_fail(&code)) {
            (_, true) => stop("computes an option that is only given sometimes"),
            (Some(true), _) => Ok(code["query".len()..].into()),
            (Some(false), _) => Ok(String::new()),
            _ => Ok(format!(".when({}, |query| {code})", test.into_code())),
        }
    }
}
