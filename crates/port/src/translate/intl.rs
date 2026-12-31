use cargohold_js::{has_known_dates, is_known_currency, is_known_locale, is_known_time_zone};
use oxc::ast::ast::{Argument, Expression};
use serde_json::Value;

use super::{
    Kind, Part, Result, Term, Translator,
    callbacks::only_expressions,
    part, stop,
    texts::NOW,
    values::{Property, bare, constant_text},
};
use crate::rust::{quote, snake};

const DATE: &[&str] = &["weekday", "year", "month", "day"];
const TIME: &[&str] = &["hour", "minute", "second"];

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Date,
    Time,
    Any,
    AnyAsDate,
}

pub fn intl_name<'e>(callee: &'e Expression<'_>) -> Option<&'e str> {
    let Some(Part::Static(member)) = part(callee) else {
        return None;
    };
    match member.object.get_inner_expression() {
        Expression::Identifier(object) if object.name == "Intl" => {
            Some(member.property.name.as_str())
        }
        _ => None,
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn intl(&mut self, name: &str, arguments: &[Argument<'a>]) -> Result<Term> {
        let Some(own) = only_expressions(arguments) else {
            return stop("spreads a list");
        };
        match name {
            "Collator" => self.collator(arguments),
            "DateTimeFormat" => Ok(Term::new(
                self.date_format(&own, Shown::AnyAsDate)?,
                Kind::DateFormat,
            )),
            "NumberFormat" => Ok(Term::new(self.number_format(&own)?, Kind::NumberFormat)),
            _ => stop(format!("uses `Intl.{name}`")),
        }
    }

    pub fn locale_of(
        &mut self,
        locale: Option<&&Expression<'a>>,
        is_known: fn(&str) -> bool,
    ) -> Result<Option<String>> {
        let Some(locale) = locale else {
            return Ok(None);
        };
        let term = self.value(locale)?;
        let first = match (&term.constant, term.kind) {
            (_, Kind::Undefined) => return Ok(None),
            (Value::Array(locales), Kind::Constant) => match locales.first() {
                Some(first) => first.clone(),
                None => return Ok(None),
            },
            (locale, Kind::Constant) => locale.clone(),
            _ => return Ok(Some(self.by_reference(&term)?)),
        };
        let locale = constant_text(&first);
        match is_known(&locale) {
            true => Ok(Some(quote(&locale))),
            false => stop(format!("writes for the language `{locale}`")),
        }
    }

    fn intl_options(
        &mut self,
        options: Option<&&Expression<'a>>,
        what: &str,
    ) -> Result<Vec<(String, Term)>> {
        let Some(options) = options else {
            return Ok(Vec::new());
        };
        let computed = || stop(format!("writes {what} with computed options"));
        let mut all: Vec<(String, Term)> = Vec::new();
        let spread = |own: &mut Self, options: &Expression<'a>| {
            let term = own.value(options)?;
            let known = match term.kind {
                Kind::Undefined => return Ok(Vec::new()),
                Kind::Constant => term.constant,
                _ => term.known,
            };
            let Value::Object(known) = known else {
                return computed();
            };
            let known = known.into_iter();
            Ok(known
                .map(|(key, value)| (key, Term::constant(value)))
                .collect())
        };
        let Expression::ObjectExpression(object) = options.get_inner_expression() else {
            return spread(self, options);
        };
        for property in self.properties(object)? {
            let more = match property {
                Property::Value(key, value) => vec![(key, self.value(value)?)],
                Property::Spread(value) => spread(self, value)?,
                Property::Computed(..) => return computed(),
            };
            for (key, term) in more {
                all.retain(|(own, _)| *own != key);
                if term.kind != Kind::Undefined {
                    all.push((key, term));
                }
            }
        }
        Ok(all)
    }

    fn number_format(&mut self, arguments: &[&Expression<'a>]) -> Result<String> {
        let locale = self.locale_of(arguments.first(), is_known_locale)?;
        let options = self.intl_options(arguments.get(1), "numbers")?;
        let mut code = match locale {
            Some(locale) => format!("NumberFormat::new({locale})"),
            None => "NumberFormat::default()".into(),
        };
        let style = options.iter().find(|(key, _)| key == "style");
        let style = match style.map(|(_, term)| &term.constant) {
            None => "decimal",
            Some(Value::String(style)) => style,
            Some(_) => return stop("writes numbers in a computed style"),
        };
        if !matches!(style, "currency" | "decimal" | "percent") {
            return stop(format!("writes numbers in the style `{style}`"));
        }
        let is_price = style == "currency";
        if is_price && !options.iter().any(|(key, _)| key == "currency") {
            return stop("writes prices without a currency");
        }
        if style == "percent" {
            code.push_str(".percent()");
        }
        for (key, term) in &options {
            let value = &term.constant;
            let call = match (key.as_str(), value) {
                ("currency", _) if !is_price => continue,
                ("currency", value) if term.kind == Kind::Constant => {
                    let currency = constant_text(value);
                    if !is_known_currency(&currency.to_ascii_uppercase()) {
                        return stop(format!("writes prices in the currency `{currency}`"));
                    }
                    format!(".currency({})", quote(&currency))
                }
                ("currency", _) => format!(".currency({})", self.by_reference(term)?),
                ("currencyDisplay", _) if !is_price => continue,
                ("currencyDisplay", Value::String(shown)) => match shown.as_str() {
                    "code" => ".with_code()".into(),
                    "narrowSymbol" => ".with_narrow_symbol()".into(),
                    "symbol" => continue,
                    _ => return stop("writes the names of currencies"),
                },
                ("useGrouping", Value::Bool(false)) => ".ungrouped()".into(),
                ("useGrouping", Value::Bool(true)) => ".grouped()".into(),
                ("style", _) => continue,
                ("useGrouping" | "signDisplay", Value::String(auto)) if auto == "auto" => continue,
                ("currencySign" | "notation", Value::String(usual)) if usual == "standard" => {
                    continue;
                }
                (
                    "maximumFractionDigits"
                    | "maximumSignificantDigits"
                    | "minimumFractionDigits"
                    | "minimumIntegerDigits"
                    | "minimumSignificantDigits",
                    _,
                ) => {
                    let name = key.replace("imum", "").replace("Integer", "Whole");
                    let name = name.replace("Fraction", "");
                    format!(".{}({})", snake(&name), self.by_reference(term)?)
                }
                _ => return stop(format!("writes numbers with `{key}`")),
            };
            code.push_str(&call);
        }
        let count = |name: &str| {
            let option = options.iter().find(|(key, _)| key == name);
            option.and_then(|(_, term)| term.constant.as_u64())
        };
        let least = count("minimumFractionDigits");
        match (least, count("maximumFractionDigits")) {
            (Some(least), Some(most)) if least > most => {
                stop("writes numbers with a wrong number of digits")
            }
            _ => Ok(code),
        }
    }

    fn date_format(&mut self, arguments: &[&Expression<'a>], shown: Shown) -> Result<String> {
        let locale = self.locale_of(arguments.first(), has_known_dates)?;
        let options = self.intl_options(arguments.get(1), "dates")?;
        let mut code = match locale {
            Some(locale) => format!("DateFormat::new({locale})"),
            None => "DateFormat::default()".into(),
        };
        let has = |names: &[&str]| options.iter().any(|(key, _)| names.contains(&key.as_str()));
        let (has_date, has_time) = (has(DATE), has(TIME));
        let has_style = has(&["dateStyle", "timeStyle"]);
        let is_wrong = has_style
            && (has_date
                || has_time
                || shown == Shown::Date && has(&["timeStyle"])
                || shown == Shown::Time && has(&["dateStyle"]));
        if is_wrong {
            return stop("writes a date with options that do not go together");
        }
        if has(&["minute", "second"]) && !has(&["hour"]) {
            return stop("writes minutes without hours");
        }
        if has(&["hour"]) && has(&["second"]) && !has(&["minute"]) {
            return stop("writes seconds without minutes");
        }
        let is_plain = shown == Shown::Any && !has_date && !has_time;
        if !has_style && (is_plain || shown == Shown::Date && has_time && !has_date) {
            code.push_str(".with_date()");
        }
        if !has_style && (is_plain || shown == Shown::Time && !has_time) {
            code.push_str(".with_time()");
        }
        for (key, term) in &options {
            let value = &term.constant;
            let call = match (key.as_str(), value) {
                ("dateStyle" | "timeStyle", Value::String(style))
                    if matches!(style.as_str(), "medium" | "short")
                        || key == "dateStyle" && matches!(style.as_str(), "full" | "long") =>
                {
                    format!(".{}({})", snake(key), quote(style))
                }
                ("dateStyle" | "timeStyle", _) => {
                    return stop("writes the name of a time zone");
                }
                ("weekday", Value::String(length)) if matches!(&**length, "long" | "short") => {
                    format!(".weekday({})", quote(length))
                }
                ("month", Value::String(length)) if matches!(&**length, "long" | "short") => {
                    format!(".month({})", quote(length))
                }
                (
                    "day" | "hour" | "minute" | "month" | "second" | "year",
                    Value::String(length),
                ) if matches!(&**length, "2-digit" | "numeric") => {
                    format!(".{key}({})", quote(length))
                }
                ("hour12", _) => format!(".hour12({})", self.by_reference(term)?),
                ("hourCycle", Value::String(cycle)) if cycle == "h23" => match has(&["hour12"]) {
                    true => continue,
                    false => ".hour12(false)".into(),
                },
                ("calendar", Value::String(calendar)) if calendar == "gregory" => continue,
                ("timeZone", value) if term.kind == Kind::Constant => {
                    let zone = constant_text(value);
                    if !is_known_time_zone(&zone) {
                        return stop(format!("writes a date in the time zone `{zone}`"));
                    }
                    format!(".time_zone({})", quote(&zone))
                }
                ("timeZone", _) => {
                    self.must_throw()?;
                    format!(".try_time_zone({})?", self.by_reference(term)?)
                }
                _ => return stop(format!("writes a date with `{key}`")),
            };
            code.push_str(&call);
        }
        Ok(code)
    }

    fn shown_date(&mut self, date: &Expression<'a>) -> Result<String> {
        let date = self.value(date)?;
        if !matches!(date.kind, Kind::Date | Kind::Integer | Kind::Number) {
            return stop("writes a value that may not be a date");
        }
        self.must_throw()?;
        Ok(bare(&self.number(&date)?).to_string())
    }

    pub fn intl_method(
        &mut self,
        object: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        let code = match (object.kind, method, arguments) {
            (Kind::NumberFormat, "format", [number]) => {
                let number = self.value(number)?;
                format!("{}.format({})", object.code, self.by_reference(&number)?)
            }
            (Kind::DateFormat, "format", []) => format!("{}.format({NOW})", object.code),
            (Kind::DateFormat, "format", [date]) => {
                let date = self.shown_date(date)?;
                format!("{}.try_format({date})?", object.code)
            }
            (Kind::DateFormat, "formatToParts", [date]) => {
                let date = self.shown_date(date)?;
                let code = format!("{}.format_to_parts({date})?", object.code);
                return Ok(Some(Term::new(code, Kind::Owned)));
            }
            (Kind::Json | Kind::Owned, "format" | "formatToParts", [date]) => {
                let date = self.shown_date(date)?;
                let format = format!("KeptFormat::of({})?", self.by_reference(object)?);
                let (name, kind) = match method {
                    "format" => ("format", Kind::Text),
                    _ => ("format_to_parts", Kind::Owned),
                };
                let code = format!("{format}.{name}({date})?");
                return Ok(Some(Term::new(code, kind)));
            }
            (Kind::Date, _, _) => {
                let shown = match method {
                    "toLocaleDateString" => Shown::Date,
                    "toLocaleString" => Shown::Any,
                    "toLocaleTimeString" => Shown::Time,
                    _ => return Ok(None),
                };
                let format = self.date_format(arguments, shown)?;
                format!("{format}.format({})", bare(&object.code))
            }
            (Kind::Integer | Kind::Number, "toLocaleString", _) => {
                let format = self.number_format(arguments)?;
                format!("{format}.format({})", bare(&object.code))
            }
            (Kind::Json | Kind::Owned | Kind::Scalar, "toLocaleString", _) => {
                let format = self.number_format(arguments)?;
                format!("{format}.shown({})", self.by_reference(object)?)
            }
            _ => return Ok(None),
        };
        Ok(Some(Term::new(code, Kind::Text)))
    }
}
