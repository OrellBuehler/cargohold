mod check;
mod errors;
mod formats;
mod forms;
mod issue;

use std::{process, sync::Arc};

use cargohold_contracts::{Error, Result, Value};

use crate::{Js, Pattern};
use check::{Check, Rule};
pub use errors::ZodError;
use forms::{Form, Others};
use issue::{Issue, Message, Outcome};

type Test = Arc<dyn Fn(Option<&Value>) -> bool + Send + Sync>;
type Change = Arc<dyn Fn(&mut Refinement) -> Option<Value> + Send + Sync>;
type Refine = Arc<dyn Fn(&mut Refinement) + Send + Sync>;

pub struct Refinement<'a> {
    pub value: Option<&'a Value>,
    can_go_on: bool,
    issues: Vec<Issue>,
}

impl Refinement<'_> {
    pub fn add_issue(&mut self, issue: impl Into<Value>) {
        let goes_on = self.can_go_on.then_some(true);
        self.issues.push(Issue::given(issue.into(), goes_on));
    }

    pub fn push_issue(&mut self, issue: impl Into<Value>) {
        self.issues.push(Issue::given(issue.into(), None));
    }
}

#[derive(Clone)]
pub struct Schema {
    form: Form,
    message: Option<Message>,
    checks: Vec<Check>,
}

#[derive(Debug)]
pub struct Parsed {
    pub success: bool,
    pub data: Option<Value>,
    pub error: Option<Error>,
}

pub enum Limit {
    Length(usize),
    Number(f64),
}

impl From<i32> for Limit {
    fn from(limit: i32) -> Self {
        Self::Number(limit.into())
    }
}

impl From<f64> for Limit {
    fn from(limit: f64) -> Self {
        Self::Number(limit)
    }
}

pub fn known_format(name: &str, pattern: &str) -> Option<&'static str> {
    formats::known(name, pattern)
}

pub fn any() -> Schema {
    Schema::new(Form::Any)
}

pub fn array(item: Schema) -> Schema {
    Schema::new(Form::List(Box::new(item)))
}

pub fn boolean() -> Schema {
    Schema::new(Form::Bool { is_coerced: false })
}

pub fn date() -> Schema {
    Schema::new(Form::Date { is_coerced: false })
}

pub fn discriminated_union<const N: usize>(key: &str, options: [Schema; N]) -> Schema {
    Schema::new(Form::Tagged(key.into(), options.into()))
}

pub fn intersection(left: Schema, right: Schema) -> Schema {
    Schema::new(Form::Both(Box::new(left), Box::new(right)))
}

pub fn lazy(schema: fn() -> &'static Schema) -> Schema {
    Schema::new(Form::Lazy(schema))
}

pub fn literal(value: impl Into<Value>) -> Schema {
    one_of([value])
}

pub fn never() -> Schema {
    Schema::new(Form::Never)
}

pub fn null() -> Schema {
    Schema::new(Form::Null)
}

pub fn number() -> Schema {
    Schema::new(Form::Number { is_coerced: false })
}

pub fn object<const N: usize>(parts: [(&str, Schema); N]) -> Schema {
    let parts = parts.map(|(key, part)| (key.to_string(), part));
    Schema::new(Form::Object(parts.into(), Others::Dropped))
}

pub fn one_of<T: Into<Value>>(values: impl IntoIterator<Item = T>) -> Schema {
    Schema::new(Form::Choice(values.into_iter().map(Into::into).collect()))
}

pub fn preprocess(
    change: impl Fn(Option<&Value>) -> Option<Value> + Send + Sync + 'static,
    schema: Schema,
) -> Schema {
    preprocess_with(move |args| change(args.value), schema)
}

pub fn preprocess_with(
    change: impl Fn(&mut Refinement) -> Option<Value> + Send + Sync + 'static,
    schema: Schema,
) -> Schema {
    Schema::new(Form::Transform(Arc::new(change))).pipe(schema)
}

pub fn record(key: Schema, value: Schema) -> Schema {
    Schema::new(Form::Record {
        key: Box::new(key),
        value: Box::new(value),
        is_partial: false,
    })
}

pub fn partial_record(key: Schema, value: Schema) -> Schema {
    Schema::new(Form::Record {
        key: Box::new(key),
        value: Box::new(value),
        is_partial: true,
    })
}

pub fn string() -> Schema {
    Schema::new(Form::Text { is_coerced: false })
}

pub fn tuple<const N: usize>(items: [Schema; N]) -> Schema {
    Schema::new(Form::Tuple(items.into(), None))
}

pub fn undefined() -> Schema {
    Schema::new(Form::Undefined)
}

pub fn union<const N: usize>(options: [Schema; N]) -> Schema {
    Schema::new(Form::Union(options.into()))
}

macro_rules! formats {
    ($($name:ident)+) => {
        $(pub fn $name(self) -> Self {
            let (name, pattern) = formats::$name();
            self.format(name, pattern)
        })+
    };
}

impl Schema {
    fn new(form: Form) -> Self {
        Self {
            form,
            message: None,
            checks: Vec::new(),
        }
    }

    fn with(mut self, rule: Rule) -> Self {
        self.checks.push(Check::new(rule));
        self
    }

    fn wrapped(self, wrap: impl FnOnce(Box<Self>) -> Form) -> Self {
        Self::new(wrap(Box::new(self)))
    }

    pub fn safe_parse(&self, value: impl Js) -> Parsed {
        let outcome = self.run(value.to_json());
        match outcome.issues.is_empty() {
            true => Parsed {
                success: true,
                data: outcome.value,
                error: None,
            },
            false => Parsed {
                success: false,
                data: None,
                error: Some(errors::error(outcome.issues)),
            },
        }
    }

    pub fn parse(&self, value: impl Js) -> Result<Option<Value>> {
        let parsed = self.safe_parse(value);
        parsed.error.map_or(Ok(parsed.data), Err)
    }

    pub fn message(self, message: &str) -> Self {
        self.with_message(Message::Text(message.into()))
    }

    pub fn message_by(
        self,
        message: impl Fn(&Value) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.with_message(Message::Chosen(Arc::new(message)))
    }

    fn with_message(mut self, message: Message) -> Self {
        match self.checks.last_mut() {
            Some(check) => check.message = Some(message),
            None => self.message = Some(message),
        }
        self
    }

    pub fn abort(mut self) -> Self {
        if let Some(check) = self.checks.last_mut() {
            check.aborts = true;
        }
        self
    }

    pub fn path<const N: usize>(mut self, own: [&str; N]) -> Self {
        if let Some(Rule::Custom { path, .. }) = self.checks.last_mut().map(|own| &mut own.rule) {
            *path = own.map(Value::from).into();
        }
        self
    }

    pub fn coerced(mut self) -> Self {
        if let Form::Bool { is_coerced }
        | Form::Date { is_coerced }
        | Form::Number { is_coerced }
        | Form::Text { is_coerced } = &mut self.form
        {
            *is_coerced = true;
        }
        self
    }

    pub fn strict(self) -> Self {
        self.with_others(Others::Refused)
    }

    pub fn loose(self) -> Self {
        self.with_others(Others::Kept)
    }

    pub fn catchall(self, schema: Self) -> Self {
        self.with_others(Others::Checked(Box::new(schema)))
    }

    fn with_others(mut self, own: Others) -> Self {
        if let Form::Object(_, others) = &mut self.form {
            *others = own;
        }
        self
    }

    pub fn rest(mut self, schema: Self) -> Self {
        if let Form::Tuple(_, rest) = &mut self.form {
            *rest = Some(Box::new(schema));
        }
        self
    }

    pub fn optional(self) -> Self {
        self.wrapped(Form::Optional)
    }

    pub fn nullable(self) -> Self {
        self.wrapped(Form::Nullable)
    }

    pub fn nullish(self) -> Self {
        self.nullable().optional()
    }

    pub fn nonoptional(self) -> Self {
        self.wrapped(Form::Defined)
    }

    pub fn default(self, value: impl Into<Value>) -> Self {
        self.wrapped(|inner| Form::Default(inner, value.into()))
    }

    pub fn prefault(self, value: impl Into<Value>) -> Self {
        self.wrapped(|inner| Form::Prefault(inner, value.into()))
    }

    pub fn catch(self, value: impl Into<Value>) -> Self {
        self.wrapped(|inner| Form::Catch(inner, Some(value.into())))
    }

    pub fn catch_missing(self) -> Self {
        self.wrapped(|inner| Form::Catch(inner, None))
    }

    pub fn pipe(self, next: Self) -> Self {
        self.wrapped(|inner| Form::Pipe(inner, Box::new(next)))
    }

    pub fn transform(
        self,
        change: impl Fn(Option<&Value>) -> Option<Value> + Send + Sync + 'static,
    ) -> Self {
        self.transform_with(move |args| change(args.value))
    }

    pub fn transform_with(
        self,
        change: impl Fn(&mut Refinement) -> Option<Value> + Send + Sync + 'static,
    ) -> Self {
        self.pipe(Self::new(Form::Transform(Arc::new(change))))
    }

    pub fn refine(self, test: impl Fn(Option<&Value>) -> bool + Send + Sync + 'static) -> Self {
        self.with(Rule::Custom {
            test: Arc::new(test),
            path: Vec::new(),
        })
    }

    pub fn refine_with(self, refine: impl Fn(&mut Refinement) + Send + Sync + 'static) -> Self {
        self.with(Rule::Refine(Arc::new(refine)))
    }

    pub fn min(self, limit: impl Into<Limit>) -> Self {
        match self.limit(limit.into()) {
            Limit::Length(limit) => self.with(Rule::MinLength(limit)),
            Limit::Number(limit) => self.gte(limit),
        }
    }

    pub fn max(self, limit: impl Into<Limit>) -> Self {
        match self.limit(limit.into()) {
            Limit::Length(limit) => self.with(Rule::MaxLength(limit)),
            Limit::Number(limit) => self.lte(limit),
        }
    }

    fn limit(&self, limit: Limit) -> Limit {
        match (&self.form, limit) {
            (Form::List(_) | Form::Text { .. }, Limit::Number(limit)) => {
                Limit::Length(limit as usize)
            }
            (_, limit) => limit,
        }
    }

    pub fn of_length(self, length: usize) -> Self {
        self.with(Rule::Length(length))
    }

    pub fn gt(self, limit: impl Into<f64>) -> Self {
        self.with(Rule::Above(limit.into(), false))
    }

    pub fn gte(self, limit: impl Into<f64>) -> Self {
        self.with(Rule::Above(limit.into(), true))
    }

    pub fn lt(self, limit: impl Into<f64>) -> Self {
        self.with(Rule::Below(limit.into(), false))
    }

    pub fn lte(self, limit: impl Into<f64>) -> Self {
        self.with(Rule::Below(limit.into(), true))
    }

    pub fn multiple_of(self, step: impl Into<f64>) -> Self {
        self.with(Rule::MultipleOf(step.into()))
    }

    pub fn int(self) -> Self {
        self.with(Rule::Whole)
    }

    pub fn regex(self, pattern: &'static Pattern) -> Self {
        self.format("regex", pattern)
    }

    pub fn format(self, name: &str, pattern: &'static Pattern) -> Self {
        self.with(Rule::Format(name.into(), pattern))
    }

    pub fn including(self, part: &str) -> Self {
        self.with(Rule::Includes(part.into()))
    }

    pub fn starting_with(self, start: &str) -> Self {
        self.with(Rule::StartsWith(start.into()))
    }

    pub fn ending_with(self, end: &str) -> Self {
        self.with(Rule::EndsWith(end.into()))
    }

    pub fn trim(self) -> Self {
        self.with(Rule::Trim)
    }

    pub fn to_lower_case(self) -> Self {
        self.with(Rule::LowerCase)
    }

    pub fn to_upper_case(self) -> Self {
        self.with(Rule::UpperCase)
    }

    pub fn url(self) -> Self {
        self.with(Rule::Url {
            host: None,
            protocol: None,
        })
    }

    pub fn host(self, pattern: &'static Pattern) -> Self {
        self.with_url_part(|host, _| *host = Some(pattern))
    }

    pub fn protocol(self, pattern: &'static Pattern) -> Self {
        self.with_url_part(|_, protocol| *protocol = Some(pattern))
    }

    fn with_url_part(
        mut self,
        set: impl FnOnce(&mut Option<&'static Pattern>, &mut Option<&'static Pattern>),
    ) -> Self {
        if let Some(Rule::Url { host, protocol }) = self.checks.last_mut().map(|own| &mut own.rule)
        {
            set(host, protocol);
        }
        self
    }

    formats!(cuid cuid2 date datetime duration e164 email emoji guid ipv4 ksuid nanoid time ulid uuid uuidv4 xid);

    fn run(&self, value: Option<Value>) -> Outcome {
        let outcome = match self.is_too_long(&value) {
            Some(check) => {
                let mut outcome = Outcome::new(value);
                self.apply(check, &mut outcome);
                for issue in &mut outcome.issues {
                    issue.goes_on = Some(false);
                }
                outcome
            }
            None => self.parsed(value),
        };
        self.checked(outcome)
    }

    pub fn parse_or_exit(&self, value: impl Js) -> Value {
        match self.parse(value) {
            Ok(value) => value.unwrap_or_default(),
            Err(error) => {
                eprintln!("{error}");
                process::exit(1);
            }
        }
    }

    fn with_issues<T>(
        &self,
        value: Option<&Value>,
        message: Option<&Message>,
        can_go_on: bool,
        run: impl FnOnce(&mut Refinement) -> T,
    ) -> (T, Vec<Issue>) {
        let mut args = Refinement {
            value,
            can_go_on,
            issues: Vec::new(),
        };
        let result = run(&mut args);
        let issues = args.issues.into_iter();
        let issues = issues.map(|issue| self.issue(issue, message, value));
        (result, issues.collect())
    }

    fn issue(&self, issue: Issue, message: Option<&Message>, input: Option<&Value>) -> Issue {
        issue.with_message(message.into_iter().chain(&self.message), input)
    }
}
