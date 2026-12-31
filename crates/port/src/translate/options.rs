use oxc::{
    ast::ast::{BindingIdentifier, CallExpression, Expression},
    syntax::operator::LogicalOperator,
};

use super::{
    Kind, Local, Part, Result, Stop, Term, Translator,
    callbacks::can_fail,
    calls::single,
    conditions::Condition,
    part,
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
    Sometimes(&'e Expression<'a>, [Vec<(String, &'e Expression<'a>)>; 2]),
}

fn is_choice(value: &Expression<'_>) -> bool {
    match value.get_inner_expression() {
        Expression::ConditionalExpression(_) => true,
        Expression::LogicalExpression(own) => own.operator == LogicalOperator::And,
        _ => false,
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn declare_options(
        &mut self,
        identifier: &BindingIdentifier<'a>,
        init: &Expression<'a>,
        lines: &mut Vec<String>,
    ) -> Result<bool> {
        let symbol = identifier.symbol_id();
        let is_object = matches!(init.get_inner_expression(), Expression::ObjectExpression(_));
        if !is_choice(init) && !is_object || !self.project.are_options(self.file, symbol, None, 0) {
            return Ok(false);
        }
        let options = match is_object {
            true => match self.options_of("a function", init) {
                Err(Stop::Reason(_)) => return Ok(false),
                options => options?,
            },
            false => match self.options_sometimes(init)? {
                Some(options) => options,
                None => return Ok(false),
            },
        };
        let mut parts = Vec::new();
        let mut own_lines = Vec::new();
        for option in options {
            let new = match option {
                Options::One(key, Given::Known(term)) => vec![(key, *term)],
                Options::One(_, Given::Own(value)) if self.function_at(value).is_some() => {
                    return Ok(false);
                }
                Options::One(key, Given::Own(value)) => {
                    let term = self.value(value)?;
                    let name = format!("{}_{key}", identifier.name);
                    vec![(key, self.declare_as(&name, term, &mut own_lines))]
                }
                Options::Sometimes(test, given) => {
                    let name = identifier.name.as_str();
                    self.chosen_options(name, test, given, &parts, &mut own_lines)?
                }
            };
            parts.retain(|(own, _)| new.iter().all(|(key, _)| key != own));
            parts.extend(new);
        }
        lines.append(&mut own_lines);
        let parts = parts.into_iter();
        self.bind_parts(
            symbol,
            parts.map(|(key, term)| (key, Local::Term(term))).collect(),
        );
        Ok(true)
    }

    pub fn chosen_options(
        &mut self,
        name: &str,
        test: &Expression<'a>,
        [yes, no]: [Vec<(String, &Expression<'a>)>; 2],
        former: &[(String, Term)],
        lines: &mut Vec<String>,
    ) -> Result<Vec<(String, Term)>> {
        let test = self.condition(test)?;
        let known = test.as_constant();
        let mut keys: Vec<&String> = Vec::new();
        for (key, _) in yes.iter().chain(&no) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        let test = match (known, keys.len()) {
            (None, 2..) => {
                let test = Term::new(test.into_code(), Kind::Bool);
                self.declare_as("is_first", test, lines).code
            }
            _ => test.into_code(),
        };
        let mut parts = Vec::new();
        for key in keys {
            let mut term = |given: &[(String, &Expression<'a>)]| {
                let own = given.iter().rfind(|(own, _)| own == key);
                let former = former.iter().find(|(own, _)| own == key);
                match (own, former) {
                    (Some((_, value)), _) => self.known_option(key, value),
                    (_, Some((_, former))) => Ok(former.clone()),
                    _ => Ok(Term::undefined()),
                }
            };
            let term = match known {
                Some(true) => term(&yes)?,
                Some(false) => term(&no)?,
                None => {
                    let (yes, no) = (term(&yes)?, term(&no)?);
                    match (yes.constant.as_bool(), no.constant.as_bool()) {
                        (Some(true), Some(false)) => Term::new(test.clone(), Kind::Bool),
                        (Some(false), Some(true)) => {
                            let test = Condition::new(test.clone()).negate();
                            Term::new(test.into_code(), Kind::Bool)
                        }
                        _ => self.choose(&test, yes, no)?,
                    }
                }
            };
            let term = self.declare_as(&format!("{name}_{key}"), term, lines);
            parts.push((key.clone(), term));
        }
        Ok(parts)
    }

    pub fn options_of<'e>(
        &mut self,
        name: &str,
        options: &'e Expression<'a>,
    ) -> Result<Vec<Options<'e, 'a>>> {
        let Expression::ObjectExpression(object) = options.get_inner_expression() else {
            return match self.known_options(options)? {
                Some(known) => Ok(known),
                None => stop(format!("computes the options of `{name}`")),
            };
        };
        let mut all: Vec<Options<'e, 'a>> = Vec::new();
        for property in self.properties(object)? {
            let new = match property {
                Property::Value(key, value) => vec![Options::One(key, Given::Own(value))],
                Property::Spread(value) => match self.known_options(value)? {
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

    pub fn are_given_options(&mut self, value: &Expression<'a>) -> bool {
        match (value.get_inner_expression(), part(value)) {
            (Expression::ObjectExpression(_), _) => true,
            (_, Some(Part::Call(call))) => self.function_called(&call.callee).is_some(),
            _ => matches!(self.local_of(value), Some(Local::Term(own))
                if own.kind == Kind::Parts && own.code.starts_with(PARTS)),
        }
    }

    fn known_options<'e>(
        &mut self,
        value: &Expression<'a>,
    ) -> Result<Option<Vec<Options<'e, 'a>>>> {
        if let Some(Part::Call(call)) = part(value) {
            return self.options_made_by(call);
        }
        let Some(Local::Term(object)) = self.local_of(value) else {
            return Ok(None);
        };
        if object.kind != Kind::Parts || !object.code.starts_with(PARTS) {
            return Ok(None);
        }
        let start = format!("{}.", object.code);
        let mut known: Vec<_> = self
            .parts
            .iter()
            .filter_map(|(place, symbol)| Some((*symbol, place.strip_prefix(&start)?)))
            .collect();
        known.sort();
        let known = known
            .into_iter()
            .map(|(symbol, key)| match self.locals.get(&symbol) {
                Some(Local::Term(term)) if is_part(symbol) => {
                    Some(Options::One(key.into(), Given::Known(term.clone().into())))
                }
                _ => None,
            });
        Ok(known.collect())
    }

    fn options_made_by<'e>(
        &mut self,
        call: &CallExpression<'a>,
    ) -> Result<Option<Vec<Options<'e, 'a>>>> {
        let Some((_, source)) = self.function_called(&call.callee) else {
            return Ok(None);
        };
        let Some(body) = single(source.body).filter(|_| !source.is_async) else {
            return Ok(None);
        };
        let (mut inner, _) = self.prepared_for(call, true)?;
        let mut all = Vec::new();
        for option in inner.options_of("a function", body)? {
            all.push(match option {
                Options::One(key, Given::Known(term)) => Options::One(key, Given::Known(term)),
                Options::One(key, Given::Own(value)) => {
                    let term = inner.known_option(&key, value)?;
                    Options::One(key, Given::Known(term.into()))
                }
                Options::Sometimes(..) => return Ok(None),
            });
        }
        if !inner.first.is_empty() {
            return Ok(None);
        }
        self.absorb(inner);
        Ok(Some(all))
    }

    fn options_sometimes<'e>(
        &mut self,
        value: &'e Expression<'a>,
    ) -> Result<Option<Vec<Options<'e, 'a>>>> {
        let (test, choices) = match value.get_inner_expression() {
            Expression::ConditionalExpression(choice) => (
                &choice.test,
                [Some(&choice.consequent), Some(&choice.alternate)],
            ),
            Expression::LogicalExpression(choice) if choice.operator == LogicalOperator::And => {
                (&choice.left, [Some(&choice.right), None])
            }
            _ => return Ok(None),
        };
        let mut all = [Vec::new(), Vec::new()];
        for (own, given) in all.iter_mut().zip(choices) {
            let Some(given) = given.map(Expression::get_inner_expression) else {
                continue;
            };
            let object = match given {
                Expression::ObjectExpression(object) => object,
                Expression::NullLiteral(_) => continue,
                Expression::Identifier(name) if name.name == "undefined" => continue,
                _ => return Ok(None),
            };
            for property in self.properties(object)? {
                let Property::Value(key, value) = property else {
                    return Ok(None);
                };
                own.push((key, value));
            }
        }
        Ok(Some(vec![Options::Sometimes(test, all)]))
    }

    pub fn option_sometimes(
        &mut self,
        test: &Expression<'a>,
        [yes, no]: &[Vec<(String, &Expression<'a>)>; 2],
        has_request: bool,
    ) -> Result<String> {
        let mut all = String::new();
        for (is_met, given) in [(true, yes), (false, no)] {
            if given.is_empty() {
                continue;
            }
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
                (_, true) => return stop("computes an option that is only given sometimes"),
                (Some(true), _) => all.push_str(&code["query".len()..]),
                (Some(false), _) => {}
                _ => all.push_str(&format!(".when({}, |query| {code})", test.into_code())),
            }
        }
        Ok(all)
    }
}
