use cargohold_contracts::{Document, Value, js_number, json};

use super::{
    Change, Issues, Schema,
    issue::{Issue, Outcome},
};
use crate::{Js, Prop, iso_date, pattern, stringify, time_of};

#[derive(Clone)]
pub enum Form {
    Any,
    Bool {
        is_coerced: bool,
    },
    Both(Box<Schema>, Box<Schema>),
    Catch(Box<Schema>, Option<Value>),
    Choice(Vec<Value>),
    Date {
        is_coerced: bool,
    },
    Default(Box<Schema>, Value),
    Defined(Box<Schema>),
    Lazy(fn() -> &'static Schema),
    List(Box<Schema>),
    Never,
    Null,
    Nullable(Box<Schema>),
    Number {
        is_coerced: bool,
    },
    Object(Vec<(String, Schema)>, Others),
    Optional(Box<Schema>),
    Pipe(Box<Schema>, Box<Schema>),
    Prefault(Box<Schema>, Value),
    Record {
        key: Box<Schema>,
        value: Box<Schema>,
        is_partial: bool,
    },
    Tagged(String, Vec<Schema>),
    Text {
        is_coerced: bool,
    },
    Transform(Change),
    Tuple(Vec<Schema>, Option<Box<Schema>>),
    Undefined,
    Union(Vec<Schema>),
}

#[derive(Clone)]
pub enum Others {
    Checked(Box<Schema>),
    Dropped,
    Kept,
    Refused,
}

#[derive(Clone, Copy, PartialEq)]
enum Absence {
    Refused,
    Allowed,
    Filled,
}

struct Part {
    absence: Absence,
    can_be_left_out: bool,
}

impl Schema {
    fn absence(&self) -> Absence {
        let allowed = |inner: &Self| match inner.absence() {
            Absence::Filled => Absence::Filled,
            _ => Absence::Allowed,
        };
        match &self.form {
            Form::Catch(inner, _) | Form::Optional(inner) => allowed(inner),
            Form::Default(..) | Form::Prefault(..) => Absence::Filled,
            Form::Nullable(inner) | Form::Pipe(inner, _) => inner.absence(),
            Form::Lazy(schema) => schema().absence(),
            Form::Transform(_) => Absence::Allowed,
            Form::Tagged(_, options) | Form::Union(options) => {
                let mut options = options.iter().map(Self::absence);
                match options.clone().any(|own| own == Absence::Filled) {
                    true => Absence::Filled,
                    false if options.any(|own| own == Absence::Allowed) => Absence::Allowed,
                    false => Absence::Refused,
                }
            }
            _ => Absence::Refused,
        }
    }

    fn can_be_left_out(&self) -> bool {
        match &self.form {
            Form::Catch(inner, _) | Form::Nullable(inner) | Form::Pipe(_, inner) => {
                inner.can_be_left_out()
            }
            Form::Lazy(schema) => schema().can_be_left_out(),
            Form::Optional(_) => true,
            Form::Tagged(_, options) | Form::Union(options) => {
                options.iter().any(Self::can_be_left_out)
            }
            _ => false,
        }
    }

    fn as_part(&self) -> Part {
        Part {
            absence: self.absence(),
            can_be_left_out: self.can_be_left_out(),
        }
    }

    fn known_values(&self) -> Option<Vec<Option<Value>>> {
        Some(match &self.form {
            Form::Catch(inner, _)
            | Form::Default(inner, _)
            | Form::Pipe(inner, _)
            | Form::Prefault(inner, _) => inner.known_values()?,
            Form::Choice(values) => values.iter().cloned().map(Some).collect(),
            Form::Defined(inner) => {
                let values = inner.known_values()?.into_iter();
                values.filter(Option::is_some).collect()
            }
            Form::Lazy(schema) => schema().known_values()?,
            Form::Null => vec![Some(Value::Null)],
            Form::Nullable(inner) => {
                let values = inner.known_values()?.into_iter();
                values.chain([Some(Value::Null)]).collect()
            }
            Form::Optional(inner) => {
                let values = inner.known_values()?.into_iter();
                values.chain([None]).collect()
            }
            Form::Undefined => vec![None],
            Form::Tagged(_, options) | Form::Union(options) => {
                let values = options.iter().map(Self::known_values);
                values.collect::<Option<Vec<_>>>()?.concat()
            }
            _ => return None,
        })
    }

    fn values_at(&self, key: &str) -> Vec<Option<Value>> {
        match &self.form {
            Form::Object(parts, _) => {
                let own = parts.iter().find(|(own, _)| own == key);
                let Some((own, mut values)) =
                    own.and_then(|(_, own)| Some((own, own.known_values()?)))
                else {
                    return Vec::new();
                };
                if own.absence() != Absence::Refused {
                    values.push(None);
                }
                values
            }
            Form::Lazy(schema) => schema().values_at(key),
            Form::Pipe(inner, _) => inner.values_at(key),
            Form::Tagged(_, options) => options.iter().flat_map(|own| own.values_at(key)).collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn parsed(&self, value: Option<Value>) -> Outcome {
        match &self.form {
            Form::Any => Outcome::new(value),
            Form::Bool { is_coerced } => {
                let value = match is_coerced {
                    true => Some(value.is_truthy().into()),
                    false => value,
                };
                let is_right = matches!(value, Some(Value::Bool(_)));
                self.typed(value, is_right, "boolean")
            }
            Form::Both(left, right) => {
                self.both(left.run(value.clone()), right.run(value.clone()), value)
            }
            Form::Catch(inner, other) => {
                let own = inner.run(value);
                Outcome::new(match own.issues.is_empty() {
                    true => own.value,
                    false => other.clone(),
                })
            }
            Form::Choice(values) => {
                let is_right = value
                    .as_ref()
                    .is_some_and(|value| values.iter().any(|own| value.is(own)));
                let issue = || json!({ "code": "invalid_value", "values": values });
                self.known(value, is_right, || Issue::new(issue()))
            }
            Form::Date { is_coerced } => self.moment(value, *is_coerced),
            Form::Default(_, other) if value.is_none() => Outcome::new(Some(other.clone())),
            Form::Default(inner, other) => {
                let mut outcome = inner.run(value);
                outcome.value.get_or_insert_with(|| other.clone());
                outcome
            }
            Form::Defined(inner) => {
                let mut outcome = inner.run(value);
                if outcome.issues.is_empty() && outcome.value.is_none() {
                    self.add(&mut outcome, missing());
                }
                outcome
            }
            Form::Lazy(schema) => schema().run(value),
            Form::List(item) => {
                let Some(Value::Array(items)) = value else {
                    return self.typed(value, false, "array");
                };
                let mut outcome = Outcome::new(None);
                let mut list = Vec::with_capacity(items.len());
                for (at, own) in items.into_iter().enumerate() {
                    let own = item.run(Some(own));
                    outcome.add_inside(at, own.issues);
                    list.push(own.value.unwrap_or_default());
                }
                outcome.value = Some(list.into());
                outcome
            }
            Form::Never => self.typed(value, false, "never"),
            Form::Null => {
                let is_right = value == Some(Value::Null);
                self.typed(value, is_right, "null")
            }
            Form::Nullable(_) if value == Some(Value::Null) => Outcome::new(value),
            Form::Nullable(inner) => inner.run(value),
            Form::Number { is_coerced } => self.number(value, *is_coerced),
            Form::Object(parts, others) => self.object(parts, others, value),
            Form::Optional(inner) => {
                if value.is_some() {
                    return inner.run(value);
                }
                if inner.absence() != Absence::Filled {
                    return Outcome::new(None);
                }
                let own = inner.run(None);
                Outcome::new(own.value.filter(|_| own.issues.is_empty()))
            }
            Form::Pipe(inner, next) => {
                let mut first = inner.run(value);
                if first
                    .issues
                    .iter()
                    .any(|issue| !issue.is("unrecognized_keys"))
                {
                    first.is_stopped = true;
                    return first;
                }
                let mut outcome = next.run(first.value);
                outcome.issues.splice(0..0, first.issues);
                outcome
            }
            Form::Prefault(inner, other) => inner.run(Some(value.unwrap_or_else(|| other.clone()))),
            Form::Record {
                key,
                value: own,
                is_partial,
            } => self.record(key, own, *is_partial, value),
            Form::Tagged(key, options) => self.tagged(key, options, value),
            Form::Text { is_coerced } => {
                let value = match is_coerced {
                    true => Some(value.to_text().into()),
                    false => value,
                };
                let is_right = matches!(value, Some(Value::String(_)));
                self.typed(value, is_right, "string")
            }
            Form::Transform(change) => {
                let mut issues = Issues::default();
                let mut outcome = Outcome::new(change(value.as_ref(), &mut issues));
                for issue in issues.0 {
                    let issue = Issue::given(issue, None);
                    outcome.issues.push(self.issue(issue, None, value.as_ref()));
                }
                outcome
            }
            Form::Tuple(items, rest) => self.tuple(items, rest.as_deref(), value),
            Form::Undefined => {
                let is_right = value.is_none();
                self.typed(value, is_right, "undefined")
            }
            Form::Union(options) => self.union(options, value),
        }
    }

    fn add(&self, outcome: &mut Outcome, issue: Issue) {
        let issue = self.issue(issue, None, outcome.value.as_ref());
        outcome.issues.push(issue);
    }

    fn known(
        &self,
        value: Option<Value>,
        is_right: bool,
        issue: impl FnOnce() -> Issue,
    ) -> Outcome {
        let mut outcome = Outcome::new(value);
        if !is_right {
            self.add(&mut outcome, issue());
        }
        outcome
    }

    fn typed(&self, value: Option<Value>, is_right: bool, expected: &str) -> Outcome {
        self.known(value, is_right, || Issue::wrong_type(expected))
    }

    fn received(&self, expected: &str, received: &str) -> Outcome {
        self.known(None, false, || {
            Issue::new(json!({
                "expected": expected,
                "code": "invalid_type",
                "received": received,
            }))
        })
    }

    fn moment(&self, value: Option<Value>, is_coerced: bool) -> Outcome {
        if !is_coerced {
            return self.typed(value, false, "date");
        }
        match iso_date(time_of(&value)) {
            Some(date) => Outcome::new(Some(date.into())),
            None => self.received("date", "Invalid Date"),
        }
    }

    fn number(&self, value: Option<Value>, is_coerced: bool) -> Outcome {
        let value = match is_coerced {
            true => {
                let number = value.to_number();
                if !number.is_finite() {
                    return self.received("number", &number.to_text());
                }
                Some(js_number(number))
            }
            false => value,
        };
        let is_right = matches!(value, Some(Value::Number(_)));
        self.typed(value, is_right, "number")
    }

    fn object(&self, parts: &[(String, Self)], others: &Others, value: Option<Value>) -> Outcome {
        let Some(Value::Object(input)) = value else {
            return self.typed(value, false, "object");
        };
        let mut outcome = Outcome::new(None);
        let mut object = Document::new();
        for (key, part) in parts {
            let own = part.run(input.get(key).cloned());
            let is_present = input.contains_key(key);
            put(
                &mut outcome,
                &mut object,
                key,
                own,
                is_present,
                &part.as_part(),
            );
        }
        let unknown = input
            .iter()
            .filter(|(key, _)| !parts.iter().any(|(own, _)| own == *key));
        match others {
            Others::Checked(schema) => {
                for (key, value) in unknown {
                    let own = schema.run(Some(value.clone()));
                    put(&mut outcome, &mut object, key, own, true, &schema.as_part());
                }
            }
            Others::Dropped => {}
            Others::Kept => {
                object.extend(unknown.map(|(key, value)| (key.clone(), value.clone())));
            }
            Others::Refused => {
                let keys: Vec<&String> = unknown.map(|(key, _)| key).collect();
                if !keys.is_empty() {
                    let issue = self.unrecognized(&keys);
                    outcome.issues.push(issue);
                }
            }
        }
        outcome.value = Some(object.into());
        outcome
    }

    fn unrecognized(&self, keys: &[&String]) -> Issue {
        let issue = Issue::new(json!({ "code": "unrecognized_keys", "keys": keys }));
        self.issue(issue, None, None).going_on(true)
    }

    fn record(&self, key: &Self, own: &Self, is_partial: bool, value: Option<Value>) -> Outcome {
        let Some(Value::Object(input)) = value else {
            return self.typed(value, false, "record");
        };
        let mut outcome = Outcome::new(None);
        let mut object = Document::new();
        let mut unknown = Vec::new();
        let invalid = |name: &str, issues: Vec<Issue>| {
            let issues: Value = issues.into_iter().map(Issue::finished).collect();
            let issue = json!({ "code": "invalid_key", "origin": "record", "issues": issues });
            let issue = Issue::new(issue).at(vec![name.into()]);
            self.issue(issue, None, Some(&name.into()))
        };
        let known = key.known_values();
        if let Some(known) = known.as_ref().filter(|_| !is_partial) {
            let names: Vec<&Value> = known.iter().flatten().collect();
            for name in &names {
                let place = name.to_text();
                let named = key.run(Some((*name).clone()));
                if !named.issues.is_empty() {
                    outcome.issues.push(invalid(&place, named.issues));
                    continue;
                }
                let part = own.run(input.get(&place).cloned());
                outcome.add_inside((*name).clone(), part.issues);
                if let Some(value) = part.value {
                    object.insert(named.value.to_text(), value);
                }
            }
            let is_known = |key: &str| names.iter().any(|name| name.to_text() == key);
            unknown.extend(input.keys().filter(|key| !is_known(key)));
        } else {
            for (name, value) in &input {
                let mut named = key.run(Some(name.as_str().into()));
                if !named.issues.is_empty() && pattern!(r"^-?\d+(?:\.\d+)?$").test(name) {
                    let number = key.run(Some(js_number(name.to_number())));
                    if number.issues.is_empty() {
                        named = number;
                    }
                }
                if !named.issues.is_empty() {
                    match known {
                        Some(_) => unknown.push(name),
                        None => outcome.issues.push(invalid(name, named.issues)),
                    }
                    continue;
                }
                let part = own.run(Some(value.clone()));
                outcome.add_inside(name.as_str(), part.issues);
                if let Some(value) = part.value {
                    object.insert(named.value.to_text(), value);
                }
            }
        }
        if !unknown.is_empty() {
            outcome.issues.push(self.unrecognized(&unknown));
        }
        outcome.value = Some(object.into());
        outcome
    }

    fn tuple(&self, items: &[Self], rest: Option<&Self>, value: Option<Value>) -> Outcome {
        let Some(Value::Array(input)) = value else {
            return self.typed(value, false, "tuple");
        };
        let start = |is_needed: fn(&Self) -> bool| {
            let last = items.iter().rposition(is_needed);
            last.map_or(0, |last| last + 1)
        };
        let least = start(|item| item.absence() == Absence::Refused);
        let least_out = start(|item| !item.can_be_left_out());
        let size = |code: &str, key: &str, limit: usize| {
            Issue::new(json!({
                "code": code,
                key: limit,
                "inclusive": true,
                "origin": "array",
            }))
        };
        let mut outcome = Outcome::new(None);
        if rest.is_none() && input.len() < least {
            self.add(&mut outcome, size("too_small", "minimum", least));
            outcome.value = Some(input.into());
            return outcome;
        }
        if rest.is_none() && input.len() > items.len() {
            self.add(&mut outcome, size("too_big", "maximum", items.len()));
        }
        let mut list = Vec::new();
        for (at, value) in input.iter().enumerate().skip(items.len()) {
            if let Some(rest) = rest {
                let own = rest.run(Some(value.clone()));
                outcome.add_inside(at, own.issues);
                list.push(own.value.unwrap_or_default());
            }
        }
        let mut first = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let is_absent = at >= input.len() && at >= least_out;
            if is_absent && item.absence() == Absence::Allowed {
                break;
            }
            let own = item.run(input.get(at).cloned());
            if is_absent && !own.issues.is_empty() {
                break;
            }
            outcome.add_inside(at, own.issues);
            first.push(own.value);
        }
        while first.len() > input.len()
            && first.last().is_some_and(Option::is_none)
            && items[first.len() - 1].can_be_left_out()
        {
            first.pop();
        }
        let first = first.into_iter().map(Option::unwrap_or_default);
        outcome.value = Some(first.chain(list).collect());
        outcome
    }

    fn union(&self, options: &[Self], value: Option<Value>) -> Outcome {
        if let [only] = options {
            return only.run(value);
        }
        let mut results = Vec::new();
        for option in options {
            let own = option.run(value.clone());
            if own.issues.is_empty() {
                return own;
            }
            results.push(own);
        }
        let mut valid = (0..results.len()).filter(|at| !results[*at].is_aborted_since(0));
        if let (Some(at), None) = (valid.next(), valid.next()) {
            return results.swap_remove(at);
        }
        let errors: Value = results
            .into_iter()
            .map(|own| {
                own.issues
                    .into_iter()
                    .map(Issue::finished)
                    .collect::<Value>()
            })
            .collect();
        self.known(value, false, || {
            Issue::new(json!({ "code": "invalid_union", "errors": errors }))
        })
    }

    fn tagged(&self, key: &str, options: &[Self], value: Option<Value>) -> Outcome {
        if !matches!(value, Some(Value::Object(_))) {
            return self.known(value, false, || {
                Issue::new(json!({ "code": "invalid_type", "expected": "object" }))
            });
        }
        let tag = value.prop(key);
        let option = options.iter().find(|option| {
            let values = option.values_at(key);
            values.iter().any(|own| own.is(tag))
        });
        if let Some(option) = option {
            return option.run(value);
        }
        let mut known: Vec<Value> = Vec::new();
        for own in options.iter().flat_map(|option| option.values_at(key)) {
            let own = own.unwrap_or_default();
            if !known.contains(&own) {
                known.push(own);
            }
        }
        self.known(value, false, || {
            let issue = json!({
                "code": "invalid_union",
                "errors": [],
                "note": "No matching discriminator",
                "discriminator": key,
                "options": known,
            });
            Issue::new(issue).at(vec![key.into()])
        })
    }

    fn both(&self, left: Outcome, right: Outcome, value: Option<Value>) -> Outcome {
        let mut outcome = Outcome::new(value);
        let (mut unknown, mut keys) = (None, Vec::new());
        for own in [left.issues, right.issues] {
            for issue in own {
                match issue.is("unrecognized_keys") && issue.is_at_top() {
                    true => {
                        keys.push(issue.part("keys").each().into_owned());
                        unknown.get_or_insert(issue);
                    }
                    false => outcome.issues.push(issue),
                }
            }
        }
        if let (Some(mut issue), [one, two]) = (unknown, keys.as_slice()) {
            let shared: Vec<Value> = one
                .iter()
                .filter(|key| two.contains(key))
                .cloned()
                .collect();
            if !shared.is_empty() {
                issue.set("keys", shared);
                outcome.issues.push(issue);
            }
        }
        match merged(left.value, right.value) {
            Ok(value) => outcome.value = value,
            Err(_) if outcome.is_aborted_since(0) => {}
            Err(path) => {
                let message = "Unmergable intersection. Error path: ";
                let message = format!("{message}{}", stringify(Value::from(path)));
                let issue = json!({ "code": "custom", "message": message });
                self.add(&mut outcome, Issue::new(issue));
            }
        }
        outcome
    }
}

fn missing() -> Issue {
    Issue::new(json!({ "code": "invalid_type", "expected": "nonoptional" }))
}

fn put(
    outcome: &mut Outcome,
    object: &mut Document,
    key: &str,
    own: Outcome,
    is_present: bool,
    part: &Part,
) {
    if !is_present && part.can_be_left_out {
        let is_dropped = match part.absence {
            Absence::Allowed => true,
            Absence::Filled => !own.issues.is_empty(),
            Absence::Refused => false,
        };
        if is_dropped {
            return;
        }
    }
    let is_right = own.issues.is_empty();
    outcome.add_inside(key, own.issues);
    if !is_present && part.absence == Absence::Refused {
        if is_right {
            let issue = missing().with_message([].into_iter(), None);
            outcome.add_inside(key, vec![issue]);
        }
        return;
    }
    if let Some(value) = own.value {
        object.insert(key.into(), value);
    }
}

fn merged(left: Option<Value>, right: Option<Value>) -> Result<Option<Value>, Vec<Value>> {
    let within = |key: Value| {
        move |mut path: Vec<Value>| {
            path.insert(0, key);
            path
        }
    };
    match (left, right) {
        (left, right) if left == right => Ok(left),
        (Some(Value::Object(mut left)), Some(Value::Object(right))) => {
            for (key, value) in right {
                let value = match left.get(&key) {
                    Some(own) => merged(Some(own.clone()), Some(value))
                        .map_err(within(key.as_str().into()))?
                        .unwrap_or_default(),
                    None => value,
                };
                left.insert(key, value);
            }
            Ok(Some(left.into()))
        }
        (Some(Value::Array(left)), Some(Value::Array(right))) if left.len() == right.len() => {
            let pairs = left.into_iter().zip(right).enumerate();
            let items = pairs.map(|(at, (left, right))| {
                let item = merged(Some(left), Some(right)).map_err(within(at.into()))?;
                Ok(item.unwrap_or_default())
            });
            items.collect::<Result<Value, _>>().map(Some)
        }
        _ => Err(Vec::new()),
    }
}
