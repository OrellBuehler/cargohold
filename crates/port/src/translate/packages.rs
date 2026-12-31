use oxc::{
    ast::ast::{ArrowFunctionBody, BindingPattern, CallExpression, Expression, Statement},
    syntax::operator::BinaryOperator,
};
use serde_json::Value;

use super::{
    Kind, Part, Result, Term, Translator,
    callbacks::only_expressions,
    conditions::{Condition, relation},
    part, stop,
    values::{Property, bare},
};
use crate::{
    project::{FileId, Resolved},
    rust::{quote, snake},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Package {
    Dates,
    EscapeHtml,
    Fs(bool),
    Lodash,
    MultiTenant,
    Nanoid,
    Path,
    RichText,
    Sentry,
    Slugify,
    Uuid,
}

const LODASH: &[&str] = &[
    "camelCase",
    "capitalize",
    "chunk",
    "cloneDeep",
    "compact",
    "deburr",
    "get",
    "groupBy",
    "isArray",
    "isBoolean",
    "isEmpty",
    "isEqual",
    "isNil",
    "isNull",
    "isNumber",
    "isString",
    "isUndefined",
    "kebabCase",
    "keyBy",
    "lowerFirst",
    "omit",
    "orderBy",
    "pick",
    "snakeCase",
    "sortBy",
    "startCase",
    "sumBy",
    "truncate",
    "uniq",
    "uniqBy",
    "upperFirst",
    "words",
];

const DURATION: [&str; 7] = [
    "years", "months", "weeks", "days", "hours", "minutes", "seconds",
];

fn known(package: &str, name: &str) -> Option<(Package, String)> {
    if package == "@payloadcms/plugin-multi-tenant/utilities" {
        return Some((Package::MultiTenant, name.into()));
    }
    if package.starts_with("@payloadcms/richtext-lexical") && name.starts_with("convertLexicalTo") {
        return Some((Package::RichText, name.into()));
    }
    if matches!(package.trim_start_matches("node:"), "path" | "path/posix") {
        return Some((Package::Path, name.into()));
    }
    if let own @ ("fs" | "fs/promises") = package.trim_start_matches("node:") {
        return Some((Package::Fs(own != "fs"), name.into()));
    }
    if package.starts_with("@sentry/") {
        return Some((Package::Sentry, name.into()));
    }
    let (own, inner) = match package.split_once('/') {
        Some((own, inner)) => (own, Some(inner)),
        None => (package, None),
    };
    let name = match (inner, name) {
        (Some(inner), "default") => inner,
        (_, name) => name,
    };
    let of = match own {
        "date-fns" => Package::Dates,
        "escape-html" => Package::EscapeHtml,
        "lodash" | "lodash-es" if inner != Some("fp") => Package::Lodash,
        "nanoid" if inner.is_none() => Package::Nanoid,
        "slugify" => Package::Slugify,
        "uuid" => Package::Uuid,
        own => {
            let name = own.strip_prefix("lodash.")?;
            let is_same = |known: &&&str| known.eq_ignore_ascii_case(name);
            let known = LODASH.iter().find(is_same)?;
            return Some((Package::Lodash, known.to_string()));
        }
    };
    Some((of, name.trim_end_matches(".js").into()))
}

pub fn is_known_package(name: &str) -> bool {
    known(name, "default").is_some()
}

impl<'a> Translator<'_, 'a> {
    pub fn imported(&self, expression: &Expression<'a>) -> Option<(String, String)> {
        self.imported_in(self.file, expression)
    }

    pub fn imported_in(
        &self,
        file: FileId,
        expression: &Expression<'a>,
    ) -> Option<(String, String)> {
        let Expression::Identifier(identifier) = expression.get_inner_expression() else {
            return None;
        };
        let scoping = self.project.files[file].semantic.scoping();
        let reference = scoping.get_reference(identifier.reference_id());
        match self.project.resolve(file, reference.symbol_id()?) {
            Resolved::Package(package, name) => Some((package, name)),
            _ => None,
        }
    }

    pub fn package_of(&self, callee: &Expression<'a>) -> Option<(Package, String)> {
        if let Some((package, name)) = self.imported(callee) {
            return known(&package, &name);
        }
        let Some(Part::Static(member)) = part(callee) else {
            return None;
        };
        let mut promises = "";
        let object = match part(&member.object) {
            Some(Part::Static(inner)) if inner.property.name == "posix" => &inner.object,
            Some(Part::Static(inner)) if inner.property.name == "promises" => {
                promises = "/promises";
                &inner.object
            }
            _ => &member.object,
        };
        let (mut package, mut name) = self.imported(object)?;
        if name == "promises" {
            (promises, name) = ("/promises", "*".into());
        }
        package.push_str(promises);
        matches!(&*name, "*" | "default")
            .then(|| known(&package, member.property.name.as_str()))
            .flatten()
    }

    pub fn package_condition(&mut self, call: &CallExpression<'a>) -> Result<Option<Condition>> {
        let (Some((package, name)), Some(arguments)) = (
            self.package_of(&call.callee),
            only_expressions(&call.arguments),
        ) else {
            return Ok(None);
        };
        match package {
            Package::Dates => self.date_condition(&name, &arguments),
            Package::Fs(false) if name == "existsSync" => self.file_exists(&arguments),
            Package::Path if name == "isAbsolute" && arguments.len() == 1 => {
                self.must_throw()?;
                let path = self.passed_value(arguments[0])?;
                Ok(Some(Condition::new(format!("is_absolute({path})?"))))
            }
            Package::Lodash => self.lodash_condition(&name, &arguments),
            _ => Ok(None),
        }
    }

    pub fn package_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let Some((package, name)) = self.package_of(&call.callee) else {
            return Ok(None);
        };
        let Some(arguments) = only_expressions(&call.arguments) else {
            return stop("spreads a list");
        };
        let term = match (package, &*name, arguments.as_slice()) {
            (Package::Dates, name, arguments) => self.date_function(name, arguments)?,
            (Package::Lodash, name, arguments) => self.lodash_function(name, arguments)?,
            (Package::EscapeHtml, _, [text]) => {
                let text = self.passed_value(text)?;
                Some(Term::new(format!("escaped_html({text})"), Kind::Text))
            }
            (Package::Fs(is_promise), name, arguments) => {
                self.file_function(is_promise, name, arguments)?
            }
            (Package::MultiTenant, name, arguments) => self.tenant_function(name, arguments)?,
            (Package::Nanoid, "nanoid", []) => Some(Term::new("nanoid(21)", Kind::Text)),
            (Package::Nanoid, "nanoid", [length]) => {
                let length = self.passed_value(length)?;
                Some(Term::new(format!("nanoid({length})"), Kind::Text))
            }
            (Package::Path, "basename", [path, rest @ ..]) if rest.len() < 2 => {
                let path = self.passed_value(path)?;
                let suffix = match rest.first() {
                    Some(suffix) => self.passed_value(suffix)?,
                    None => "None::<String>".into(),
                };
                self.must_throw()?;
                Some(Term::new(
                    format!("basename({path}, {suffix})?"),
                    Kind::Text,
                ))
            }
            (Package::Path, "dirname" | "extname", [path]) => {
                let path = self.passed_value(path)?;
                self.must_throw()?;
                Some(Term::new(format!("{name}({path})?"), Kind::Text))
            }
            (Package::Path, "relative", [from, to]) => {
                let (from, to) = (self.passed_value(from)?, self.passed_value(to)?);
                self.must_throw()?;
                let code = format!("relative_path({from}, {to})?");
                Some(Term::new(code, Kind::Text))
            }
            (Package::Path, "resolve", []) => Some(self.working_folder()),
            (Package::Path, "join" | "normalize" | "resolve", [_, ..]) => {
                self.joined_path(&name, &arguments)?
            }
            (Package::RichText, name, [options]) => self.converted_text(name, options)?,
            (Package::Sentry, name, arguments) => self.sentry_function(name, arguments)?,
            (Package::Slugify, _, [text, options @ ..]) if options.len() < 2 => {
                Some(self.slug_of(text, options.first().copied())?)
            }
            (Package::Uuid, "v4", []) => Some(Term::new("random_uuid()", Kind::Text)),
            _ => None,
        };
        match term {
            Some(term) => Ok(Some(term)),
            None => stop(format!("calls {} of a package", self.snippet(&call.callee))),
        }
    }

    fn sentry_function(
        &mut self,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let (first, rest) = match (name, arguments) {
            ("addBreadcrumb", [breadcrumb]) => {
                let code = format!("add_breadcrumb({})", self.passed_value(breadcrumb)?);
                return Ok(Some(Term::new(code, Kind::Undefined)));
            }
            ("close" | "flush", _) => return Ok(Some(Term::constant(true.into()))),
            ("captureException" | "captureMessage", [first, rest @ ..])
                if rest.len() < 2 && rest.iter().all(|own| self.function_at(own).is_none()) =>
            {
                (*first, rest)
            }
            _ => return Ok(None),
        };
        let first = match (name, first.get_inner_expression()) {
            ("captureException", Expression::NewExpression(_)) => {
                format!("&{}", self.error(first)?)
            }
            ("captureException", _) => {
                let term = self.value(first)?;
                match term.kind {
                    Kind::Error | Kind::Failure => format!("&{}", term.code),
                    Kind::Constant | Kind::Json | Kind::Owned | Kind::Scalar | Kind::Text => {
                        let value = self.by_reference(&term)?;
                        let context = self.sentry_context(rest)?;
                        let code = format!("capture_value({value}, {context})");
                        return Ok(Some(Term::new(code, Kind::Text)));
                    }
                    _ => return stop("sends an unknown error to Sentry"),
                }
            }
            _ => self.passed_value(first)?,
        };
        let context = self.sentry_context(rest)?;
        let code = format!("{}({first}, {context})", snake(name));
        Ok(Some(Term::new(code, Kind::Text)))
    }

    fn sentry_context(&mut self, rest: &[&Expression<'a>]) -> Result<String> {
        match rest.first() {
            Some(context) => self.passed_value(context),
            None => Ok("Value::Null".into()),
        }
    }

    pub fn passed_value(&mut self, expression: &Expression<'a>) -> Result<String> {
        let term = self.value(expression)?;
        self.by_reference(&term)
    }

    fn tenant_function(
        &mut self,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        Ok(match (name, arguments) {
            ("getTenantFromCookie", [headers, id_type]) => {
                let (headers, id_type) = (self.value(headers)?, self.value(id_type)?);
                let id_type = match (id_type.kind, id_type.constant.as_str()) {
                    (Kind::Enumeration("IdType", false), _) => id_type.code,
                    (_, Some("number")) => "IdType::Number".into(),
                    (_, Some("text")) => "IdType::Text".into(),
                    _ => return stop("reads a tenant with a computed kind of id"),
                };
                match headers.kind {
                    Kind::Headers => Some(Term::new(
                        format!("get_tenant_from_cookie(&{}, {id_type})", headers.code),
                        Kind::Scalar,
                    )),
                    _ => None,
                }
            }
            ("getUserTenantIDs", [user, options @ ..]) if options.len() < 2 => {
                let user = self.value(user)?;
                let user = match user.kind {
                    Kind::Optional if user.code.ends_with("req.user") => {
                        format!("{}.as_ref()", user.code)
                    }
                    Kind::Object if user.code == "user" => "Some(&user)".into(),
                    _ => return stop("reads the tenants of a computed user"),
                };
                let mut tenancy = String::from("Tenancy::new()");
                if let [options] = options {
                    let names = ["tenantsArrayFieldName", "tenantsArrayTenantFieldName"];
                    for (name, value) in self.options(options, &names)? {
                        let value = self.passed_value(value)?;
                        tenancy.push_str(&format!(".{}({value})", snake(&name)));
                    }
                }
                Some(Term::new(
                    format!("json!(get_user_tenant_ids({user}, &{tenancy}))"),
                    Kind::Item,
                ))
            }
            _ => None,
        })
    }

    fn slug_of(&mut self, text: &Expression<'a>, options: Option<&Expression<'a>>) -> Result<Term> {
        self.must_throw()?;
        let text = self.passed_value(text)?;
        let mut code = "Slug::new()".to_string();
        match options.map(|options| options.get_inner_expression()) {
            None => {}
            Some(Expression::ObjectExpression(options)) => {
                for option in self.properties(options)? {
                    let Property::Value(name, value) = option else {
                        return stop("makes a slug with computed options");
                    };
                    let value = self.value(value)?;
                    match (&*name, &value.constant) {
                        ("lower" | "strict", Value::Bool(true)) => {
                            code.push_str(&format!(".{name}()"));
                        }
                        ("trim", Value::Bool(false)) => code.push_str(".untrimmed()"),
                        ("lower" | "strict", Value::Bool(false)) | ("trim", Value::Bool(true)) => {}
                        ("locale" | "replacement", _) => {
                            let value = self.by_reference(&value)?;
                            code.push_str(&format!(".{name}({value})"));
                        }
                        ("remove", _) if value.kind == Kind::Pattern => {
                            code.push_str(&format!(".remove({})", value.code));
                        }
                        _ => return stop(format!("makes a slug with a computed `{name}`")),
                    }
                }
            }
            Some(replacement) => {
                let replacement = self.value(replacement)?;
                if !replacement.constant.is_string() {
                    return stop("makes a slug with computed options");
                }
                let replacement = self.by_reference(&replacement)?;
                code.push_str(&format!(".replacement({replacement})"));
            }
        }
        Ok(Term::new(format!("{code}.of({text})?"), Kind::Text))
    }

    fn time(&mut self, date: &Expression<'a>) -> Result<String> {
        let term = self.value(date)?;
        Ok(match term.kind {
            Kind::Date => bare(&term.code).into(),
            _ => format!("time_of({})", self.by_reference(&term)?),
        })
    }

    fn amount(&mut self, number: &Expression<'a>) -> Result<String> {
        let term = self.value(number)?;
        let number = self.number(&term)?;
        Ok(bare(&number).into())
    }

    fn locale(&mut self, locale: &Expression<'a>) -> Result<String> {
        if let Expression::ConditionalExpression(choice) = locale.get_inner_expression() {
            let condition = self.condition(&choice.test)?.into_code();
            let (yes, no) = (
                self.locale(&choice.consequent)?,
                self.locale(&choice.alternate)?,
            );
            return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
        }
        match self.imported(locale) {
            Some((package, name)) if package.starts_with("date-fns") => {
                let inner = package.rsplit('/').next().unwrap_or_default();
                let name = if name == "default" { inner } else { &name };
                Ok(quote(&name.replace('-', "")))
            }
            _ => stop("writes a date in a computed language"),
        }
    }

    fn options<'e>(
        &mut self,
        options: &'e Expression<'a>,
        known: &[&str],
    ) -> Result<Vec<(String, &'e Expression<'a>)>> {
        let Expression::ObjectExpression(options) = options.get_inner_expression() else {
            return stop("passes computed options to a package");
        };
        let mut own = Vec::new();
        for option in self.properties(options)? {
            match option {
                Property::Value(name, value) if known.contains(&&*name) => {
                    own.push((name.to_string(), value));
                }
                _ => return stop("passes other options to a package"),
            }
        }
        Ok(own)
    }

    fn date_condition(
        &mut self,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Condition>> {
        let code = match (name, arguments) {
            ("isAfter" | "isBefore" | "isEqual", [left, right]) => {
                let (left, right) = (self.time(left)?, self.time(right)?);
                return Ok(Some(match name {
                    "isAfter" => Condition::ordered(&left, BinaryOperator::GreaterThan, &right),
                    "isBefore" => Condition::ordered(&left, BinaryOperator::LessThan, &right),
                    _ => relation(&left, BinaryOperator::StrictEquality, &right),
                }));
            }
            ("isValid", [date]) => {
                let term = self.value(date)?;
                if !matches!(term.kind, Kind::Date | Kind::Integer | Kind::Number) {
                    return stop("checks if a value is a date");
                }
                let time = self.time(date)?;
                return Ok(Some(Condition::new(format!("{time}.is_nan()")).negate()));
            }
            ("isFuture" | "isPast" | "isToday" | "isWeekend", [date]) => {
                format!("{}({})", snake(name), self.time(date)?)
            }
            ("isSameDay" | "isSameMonth" | "isSameYear", [left, right]) => {
                let (left, right) = (self.time(left)?, self.time(right)?);
                format!("{}({left}, {right})", snake(name))
            }
            ("isWithinInterval", [date, interval]) => {
                let date = self.time(date)?;
                let interval = self.options(interval, &["start", "end"])?;
                let mut end_of = |name: &str| match interval.iter().find(|(own, _)| own == name) {
                    Some((_, date)) => self.time(date),
                    None => stop("checks an interval without an end"),
                };
                let (start, end) = (end_of("start")?, end_of("end")?);
                format!("is_within_interval({date}, {start}, {end})")
            }
            _ => return Ok(None),
        };
        Ok(Some(Condition::new(format!("date_fns::{code}"))))
    }

    fn date_function(&mut self, name: &str, arguments: &[&Expression<'a>]) -> Result<Option<Term>> {
        let own = snake(name);
        let (code, kind) = match (name, arguments) {
            (
                "addBusinessDays" | "addDays" | "addHours" | "addMilliseconds" | "addMinutes"
                | "addMonths" | "addQuarters" | "addSeconds" | "addWeeks" | "addYears" | "setMonth"
                | "subBusinessDays" | "subDays" | "subHours" | "subMilliseconds" | "subMinutes"
                | "subMonths" | "subQuarters" | "subSeconds" | "subWeeks" | "subYears",
                [date, amount],
            ) => {
                let (date, amount) = (self.time(date)?, self.amount(amount)?);
                (format!("date_fns::{own}({date}, {amount})"), Kind::Date)
            }
            ("add" | "sub", [date, duration]) => {
                let date = self.time(date)?;
                let mut parts = Vec::new();
                for (name, value) in self.options(duration, &DURATION)? {
                    parts.push(format!("{name}: {}", self.amount(value)?));
                }
                if parts.len() < DURATION.len() {
                    parts.push("..Default::default()".into());
                }
                let parts = parts.join(", ");
                let code = format!("date_fns::{own}({date}, date_fns::Duration {{ {parts} }})");
                (code, Kind::Date)
            }
            (
                "differenceInCalendarDays"
                | "differenceInCalendarMonths"
                | "differenceInCalendarYears"
                | "differenceInDays"
                | "differenceInHours"
                | "differenceInMilliseconds"
                | "differenceInMinutes"
                | "differenceInMonths"
                | "differenceInSeconds"
                | "differenceInWeeks"
                | "differenceInYears"
                | "compareAsc"
                | "compareDesc",
                [left, right],
            ) => {
                let (left, right) = (self.time(left)?, self.time(right)?);
                (format!("date_fns::{own}({left}, {right})"), Kind::Number)
            }
            (
                "endOfDay" | "endOfHour" | "endOfMinute" | "endOfMonth" | "endOfQuarter"
                | "endOfYear" | "startOfDay" | "startOfHour" | "startOfMinute" | "startOfMonth"
                | "startOfQuarter" | "startOfYear",
                [date],
            ) => (format!("date_fns::{own}({})", self.time(date)?), Kind::Date),
            ("endOfToday" | "startOfToday", []) => (format!("date_fns::{own}()"), Kind::Date),
            ("endOfISOWeek" | "startOfISOWeek", [date]) => {
                let own = own.replace("iso_", "");
                let date = self.time(date)?;
                (format!("date_fns::{own}({date}, 1.0)"), Kind::Date)
            }
            ("endOfWeek" | "startOfWeek", [date, options @ ..]) if options.len() < 2 => {
                let date = self.time(date)?;
                let mut first_day = "0.0".to_string();
                if let Some(options) = options.first() {
                    for (name, value) in self.options(options, &["locale", "weekStartsOn"])? {
                        first_day = match &*name {
                            "locale" => format!("date_fns::first_day({})", self.locale(value)?),
                            _ => self.amount(value)?,
                        };
                    }
                }
                (format!("date_fns::{own}({date}, {first_day})"), Kind::Date)
            }
            (
                "getDayOfYear" | "getDaysInMonth" | "getISOWeek" | "getQuarter" | "getUnixTime"
                | "getWeek",
                [date],
            ) => (
                format!("date_fns::{own}({})", self.time(date)?),
                Kind::Number,
            ),
            (
                "getDate" | "getDay" | "getHours" | "getMinutes" | "getMonth" | "getSeconds",
                [date],
            ) => (format!("{own}({})", self.time(date)?), Kind::Number),
            ("getTime", [date]) => (self.time(date)?, Kind::Number),
            ("getYear", [date]) => (format!("get_full_year({})", self.time(date)?), Kind::Number),
            ("setDate" | "setHours" | "setMinutes" | "setSeconds" | "setYear", [date, value]) => {
                let own = if name == "setYear" {
                    "set_full_year"
                } else {
                    &own
                };
                let (date, value) = (self.time(date)?, self.amount(value)?);
                (format!("{own}({date}, [{value}])"), Kind::Date)
            }
            ("fromUnixTime", [seconds]) => {
                let seconds = self.amount(seconds)?;
                (format!("date_fns::from_unix_time({seconds})"), Kind::Date)
            }
            ("max" | "min", [dates]) => {
                let Expression::ArrayExpression(dates) = dates.get_inner_expression() else {
                    return stop("compares a computed list of dates");
                };
                let mut times = Vec::new();
                for date in &dates.elements {
                    let Some(date) = date.as_expression() else {
                        return stop("compares a computed list of dates");
                    };
                    times.push(self.time(date)?);
                }
                let own = if name == "max" { "latest" } else { "earliest" };
                let times = times.join(", ");
                (format!("date_fns::{own}([{times}])"), Kind::Date)
            }
            ("parseISO", [text]) => {
                let text = self.passed_value(text)?;
                (format!("date_fns::parse_iso({text})"), Kind::Date)
            }
            ("toDate", [date]) => (self.time(date)?, Kind::Date),
            ("format", [date, pattern, options @ ..]) if options.len() < 2 => {
                self.must_throw()?;
                let (date, pattern) = (self.time(date)?, self.passed_value(pattern)?);
                let mut code = format!("date_fns::format({date}, {pattern})?");
                if let Some(options) = options.first() {
                    for (_, value) in self.options(options, &["locale"])? {
                        let locale = self.locale(value)?;
                        code = format!("date_fns::format_in({date}, {pattern}, {locale})?");
                    }
                }
                (code, Kind::Text)
            }
            ("formatISO", [date, options @ ..]) if options.len() < 2 => {
                let mut pattern = None;
                if let Some(options) = options.first() {
                    for (_, value) in self.options(options, &["representation"])? {
                        pattern = match self.value(value)?.constant.as_str() {
                            Some("complete") => None,
                            Some("date") => Some("yyyy-MM-dd"),
                            Some("time") => Some("HH:mm:ssXXX"),
                            _ => return stop("writes a date in a computed form"),
                        };
                    }
                }
                self.must_throw()?;
                let date = self.time(date)?;
                let code = match pattern {
                    Some(pattern) => format!("date_fns::format({date}, {})?", quote(pattern)),
                    None => format!("date_fns::format_iso({date})?"),
                };
                (code, Kind::Text)
            }
            _ => return Ok(None),
        };
        Ok(Some(Term::new(code, kind)))
    }

    fn lodash_condition(
        &mut self,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Condition>> {
        let code = match (name, arguments) {
            ("isBoolean" | "isNumber" | "isString", [value]) => {
                let term = self.value(value)?;
                let name = name.trim_start_matches("is").to_ascii_lowercase();
                return self.type_check(&term, &name).map(Some);
            }
            ("isArray" | "isNil" | "isNull" | "isUndefined", [value]) => {
                let term = self.value(value)?;
                let method = match name {
                    "isArray" => "is_array",
                    "isNil" => "is_nullish",
                    "isNull" => "is_null",
                    _ => "is_undefined",
                };
                format!("{}.{method}()", self.reference(&term)?)
            }
            ("isEmpty", [value]) => format!("lodash::is_empty({})", self.passed_value(value)?),
            ("isEqual", [left, right]) => {
                let (left, right) = (self.passed_value(left)?, self.passed_value(right)?);
                format!("lodash::is_equal({left}, {right})")
            }
            _ => return Ok(None),
        };
        Ok(Some(Condition::new(code)))
    }

    fn lodash_function(
        &mut self,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let own = snake(name);
        let (code, kind) = match (name, arguments) {
            (
                "camelCase" | "capitalize" | "deburr" | "kebabCase" | "lowerFirst" | "snakeCase"
                | "startCase" | "upperFirst",
                [text],
            ) => (
                format!("lodash::{own}({})", self.passed_value(text)?),
                Kind::Text,
            ),
            ("compact" | "uniq" | "words", [value]) => (
                format!("lodash::{own}({})", self.passed_value(value)?),
                Kind::Item,
            ),
            ("chunk", [list, size]) => {
                let (list, size) = (self.passed_value(list)?, self.passed_value(size)?);
                (format!("lodash::chunk({list}, {size})"), Kind::Item)
            }
            ("cloneDeep", [value]) => {
                return self.object_function("structuredClone", &[value]);
            }
            ("get", [object, path, default @ ..]) if default.len() < 2 => {
                return self
                    .found_at(object, path, default.first().copied())
                    .map(Some);
            }
            ("omit" | "pick", [object, names]) => {
                let names = self.names_of(names)?;
                let object = self.passed_value(object)?;
                let own = if name == "omit" {
                    "without"
                } else {
                    "lodash::pick"
                };
                (format!("{own}({object}, &[{names}])"), Kind::Document)
            }
            ("groupBy" | "keyBy" | "sumBy" | "uniqBy", [list, by]) => {
                let (list, by) = (self.passed_value(list)?, self.path_of(by)?);
                let kind = match name {
                    "sumBy" => Kind::Owned,
                    "uniqBy" => Kind::Item,
                    _ => Kind::Document,
                };
                (format!("lodash::{own}({list}, {})", quote(&by)), kind)
            }
            ("orderBy" | "sortBy", [list, by, orders @ ..])
                if orders.len() <= usize::from(name == "orderBy") =>
            {
                let list = self.passed_value(list)?;
                let by = match by.get_inner_expression() {
                    Expression::ArrayExpression(all) => {
                        let mut paths = Vec::new();
                        for by in &all.elements {
                            let Some(by) = by.as_expression() else {
                                return stop("sorts by a computed list");
                            };
                            paths.push(quote(&self.path_of(by)?));
                        }
                        paths.join(", ")
                    }
                    by => quote(&self.path_of(by)?),
                };
                let code = match orders.first() {
                    Some(orders) => {
                        let orders = self.names_of(orders)?;
                        format!("lodash::order_by({list}, &[{by}], &[{orders}])")
                    }
                    None => format!("lodash::sort_by({list}, &[{by}])"),
                };
                (code, Kind::Item)
            }
            ("truncate", [text, options @ ..]) if options.len() < 2 => {
                let text = self.passed_value(text)?;
                let (mut length, mut omission) = ("30".to_string(), quote("..."));
                if let Some(options) = options.first() {
                    for (name, value) in self.options(options, &["length", "omission"])? {
                        let value = self.passed_value(value)?;
                        match &*name {
                            "length" => length = value,
                            _ => omission = value,
                        }
                    }
                }
                let code = format!("lodash::truncate({text}, {length}, {omission})");
                (code, Kind::Text)
            }
            _ => return Ok(None),
        };
        Ok(Some(Term::new(code, kind)))
    }

    fn names_of(&mut self, names: &Expression<'a>) -> Result<String> {
        let names = self.value(names)?.constant;
        let names = match names {
            Value::Array(names) => names,
            name => vec![name],
        };
        let mut code = Vec::new();
        for name in &names {
            match name.as_str() {
                Some(name) if !name.contains(['.', '[']) => code.push(quote(name)),
                _ => return stop("picks properties by a computed name"),
            }
        }
        Ok(code.join(", "))
    }

    fn found_at(
        &mut self,
        object: &Expression<'a>,
        path: &Expression<'a>,
        default: Option<&Expression<'a>>,
    ) -> Result<Term> {
        let object = self.value(object)?;
        let path = self.value(path)?;
        let is_plain = |path: &str| !path.is_empty() && !path.contains(['[', '"', '\'']);
        let mut found = match &path.constant {
            Value::String(path) if is_plain(path) => {
                let mut found = object;
                for name in path.split('.') {
                    let key = match name.parse::<usize>() {
                        Ok(index) => Term::constant(index.into()),
                        Err(_) => Term::constant(name.into()),
                    };
                    found = self.computed(&found, &key)?;
                }
                found
            }
            _ => {
                let is_object = matches!(
                    object.kind,
                    Kind::Document
                        | Kind::Item
                        | Kind::Json
                        | Kind::Object
                        | Kind::Optional
                        | Kind::Owned
                );
                if !is_object {
                    return stop("reads a property by a computed name");
                }
                let object = self.by_reference(&object)?;
                let path = self.by_reference(&path)?;
                Term::new(format!("lodash::get({object}, {path})"), Kind::Json)
            }
        };
        if let Some(default) = default {
            found = self.or_default(found, default)?;
        }
        Ok(found)
    }

    fn path_of(&mut self, by: &Expression<'a>) -> Result<String> {
        let unknown = || stop("passes a function to a package");
        let Expression::ArrowFunctionExpression(arrow) = by.get_inner_expression() else {
            return match self.value(by) {
                Ok(Term {
                    constant: Value::String(path),
                    ..
                }) => Ok(path),
                _ => unknown(),
            };
        };
        let body = match &arrow.body {
            ArrowFunctionBody::FunctionBody(body) => match body.statements.as_slice() {
                [Statement::ReturnStatement(statement)] => statement.argument.as_ref(),
                _ => None,
            },
            body => body.as_expression(),
        };
        let (Some(mut body), [item]) = (body, arrow.params.items.as_slice()) else {
            return unknown();
        };
        let BindingPattern::BindingIdentifier(item) = &item.pattern else {
            return unknown();
        };
        let mut names = Vec::new();
        while let Some(Part::Static(member)) = part(body) {
            names.push(member.property.name.as_str());
            body = &member.object;
        }
        match body.get_inner_expression() {
            Expression::Identifier(object) if object.name == item.name && !names.is_empty() => {
                names.reverse();
                Ok(names.join("."))
            }
            _ => unknown(),
        }
    }
}
