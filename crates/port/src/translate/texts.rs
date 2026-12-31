use cargohold_js::Pattern;
use oxc::ast::ast::{Argument, CallExpression, Expression, NewExpression};
use serde_json::{Value, json};

use super::{
    Kind, Nothing, Output, Result, Term, Translator,
    callbacks::{FAILS_IN_CALLBACK, can_fail, only_expressions},
    calls::single,
    conditions::Condition,
    mentions, passed, stop,
    values::{bare, boolean},
};
use crate::rust::{quote, raw};

pub const NOW: &str = "now_ms()";

pub fn pattern(source: &str, flags: &str) -> Result<Term> {
    if Pattern::new(source, flags).is_err() || flags.contains(['d', 'y']) {
        return stop(format!("uses the pattern `/{source}/{flags}`"));
    }
    let code = match flags {
        "" => format!("pattern!({})", raw(source)),
        flags => format!("pattern!({}, \"{flags}\")", raw(source)),
    };
    Ok(Term {
        constant: json!({ "source": source, "flags": flags }),
        ..Term::new(code, Kind::Pattern)
    })
}

fn groups(source: &str) -> usize {
    let mut count = 0;
    let mut is_in_class = false;
    let mut rest = source;
    while let Some(letter) = rest.chars().next() {
        rest = &rest[letter.len_utf8()..];
        match letter {
            '\\' => rest = rest.strip_prefix(|_| true).unwrap_or_default(),
            '[' => is_in_class = true,
            ']' => is_in_class = false,
            '(' if !is_in_class => {
                let is_named =
                    rest.starts_with("?<") && !rest.starts_with("?<=") && !rest.starts_with("?<!");
                count += usize::from(is_named || !rest.starts_with('?'));
            }
            _ => {}
        }
    }
    count
}

pub fn pattern_of(text: &str) -> Result<Term> {
    match text
        .strip_prefix('/')
        .and_then(|text| text.rsplit_once('/'))
    {
        Some((source, flags)) => pattern(source, flags),
        None => stop(format!("uses the pattern `{text}`")),
    }
}

pub fn pattern_code(text: &str) -> Option<String> {
    pattern_of(text).ok().map(|pattern| pattern.code)
}

pub fn date_value(term: &Term) -> Term {
    if let Kind::MaybeDate(nothing) = term.kind {
        let code = format!("{}.and_then(iso_date)", term.code);
        return match nothing {
            Nothing::Null => Term::new(format!("{code}.or_null()"), Kind::Item),
            Nothing::Undefined => Term::new(code, Kind::Scalar),
            Nothing::Either => Term::new(code, Kind::Unknown("a date that can be missing")),
        };
    }
    match term.code.as_str() {
        NOW => Term::new("now_iso()", Kind::Text),
        code => Term::new(format!("iso_date({})", bare(code)), Kind::Scalar),
    }
}

fn is_now(code: &str) -> bool {
    code.split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .filter(|word| word.starts_with(|first: char| first.is_ascii_alphabetic()))
        .all(|word| matches!(word, "now_ms" | "time_of"))
}

pub fn has_words(code: &str) -> bool {
    code.contains(|letter: char| letter.is_ascii_alphabetic())
}

pub fn calculated(number: &str, method: &str) -> String {
    match has_words(number) {
        true => format!("{number}.{method}()"),
        false => format!("f64::{method}({})", bare(number)),
    }
}

fn extreme(name: &str) -> &'static str {
    match name {
        "Math.max" => "largest",
        _ => "smallest",
    }
}

fn is_text(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Entry
            | Kind::Json
            | Kind::Owned
            | Kind::Item
            | Kind::Scalar
            | Kind::Text
            | Kind::Header
    )
}

impl<'a> Translator<'_, 'a> {
    pub fn date(&mut self, new: &NewExpression<'a>) -> Result<Term> {
        let code = match new.arguments.as_slice() {
            [] => NOW.into(),
            [date] => match date.as_expression() {
                Some(date) => {
                    let term = self.value(date)?;
                    if term.kind == Kind::Date {
                        return Ok(Term::new(term.code, Kind::Date));
                    }
                    format!("time_of({})", self.by_reference(&term)?)
                }
                None => return stop("spreads a list"),
            },
            parts => match only_expressions(parts) {
                Some(parts) => return self.date_of_parts("local_time", &parts),
                None => return stop("spreads a list"),
            },
        };
        Ok(Term::new(code, Kind::Date))
    }

    pub fn new_pattern(&mut self, new: &NewExpression<'a>) -> Result<Term> {
        let mut parts = Vec::new();
        for argument in &new.arguments {
            let Some(argument) = argument.as_expression() else {
                return stop("spreads a list");
            };
            parts.push(self.value(argument)?.constant);
        }
        match parts.as_slice() {
            [Value::String(source)] => pattern(source, ""),
            [Value::String(source), Value::String(flags)] => pattern(source, flags),
            _ => stop("creates a pattern from a computed text"),
        }
    }

    pub fn collator(&mut self, arguments: &[Argument<'a>]) -> Result<Term> {
        let Some(arguments) = only_expressions(arguments) else {
            return stop("spreads a list");
        };
        let mut code = match self.locale_of(arguments.first(), |_| true)? {
            Some(locale) => format!("Collator::new({locale})"),
            None => "Collator::default()".into(),
        };
        let options = match arguments.get(1) {
            Some(options) => self.value(options)?.constant,
            None => Value::Null,
        };
        let options = match (arguments.len(), &options) {
            (0 | 1, _) => None,
            (2, Value::Object(options)) => Some(options),
            _ => return stop("compares texts with computed options"),
        };
        for (key, value) in options.into_iter().flatten() {
            match (key.as_str(), value) {
                ("numeric", Value::Bool(true)) => code.push_str(".numeric()"),
                ("numeric", Value::Bool(false)) => {}
                ("sensitivity", Value::String(level)) => {
                    code.push_str(&format!(".sensitivity({})", quote(level)));
                }
                ("usage", Value::String(usage)) if usage == "sort" => {}
                _ => return stop(format!("compares texts with `{key}`")),
            }
        }
        Ok(Term::new(code, Kind::Collator))
    }

    pub fn tested(&mut self, pattern: &Term, call: &CallExpression<'a>) -> Result<Condition> {
        self.has_own_place(pattern, call)?;
        let Some(text) = call.arguments.first().and_then(Argument::as_expression) else {
            return stop("tests a pattern without a text");
        };
        let text = self.value(text)?;
        let text = self.by_reference(&text)?;
        Ok(Condition::new(format!("{}.test({text})", pattern.code)))
    }

    fn has_own_place(&self, pattern: &Term, call: &CallExpression<'a>) -> Result<()> {
        let is_literal = call
            .callee
            .get_inner_expression()
            .as_member_expression()
            .is_some_and(|callee| {
                matches!(
                    callee.object().get_inner_expression(),
                    Expression::RegExpLiteral(_)
                )
            });
        let is_global = pattern.constant["flags"]
            .as_str()
            .is_some_and(|flags| flags.contains('g'));
        match is_global && !is_literal {
            true => stop("uses a pattern that keeps the place of its last match"),
            false => Ok(()),
        }
    }

    pub fn number_test(&mut self, name: &str, number: &Term) -> Result<Term> {
        Ok(match (name, number.kind) {
            ("isFinite", _) => boolean(calculated(&self.number(number)?, "is_finite")),
            ("isNaN", _) => boolean(calculated(&self.number(number)?, "is_nan")),
            ("Number.isNaN", Kind::Number) => boolean(calculated(&number.code, "is_nan")),
            _ => {
                let test = match name {
                    "Number.isFinite" => "is_number",
                    "Number.isInteger" => "is_whole",
                    _ => "is_nan",
                };
                boolean(format!("{}.{test}()", self.reference(number)?))
            }
        })
    }

    pub fn global_function(
        &mut self,
        name: &str,
        call: &CallExpression<'a>,
    ) -> Result<Option<Term>> {
        if matches!(name, "Math.max" | "Math.min") && call.arguments.iter().any(Argument::is_spread)
        {
            let mut all = String::new();
            for argument in &call.arguments {
                let code = match argument {
                    Argument::SpreadElement(list) => {
                        let numbers = match self.holds_counts(&list.argument)? {
                            true => "kept_numbers",
                            false => "numbers",
                        };
                        let list = self.value(&list.argument)?;
                        let list = self.listed(&list);
                        format!("{numbers}({})", self.by_reference(&list)?)
                    }
                    argument => {
                        let number = self.value(argument.to_expression())?;
                        format!("[{}]", self.number(&number)?)
                    }
                };
                all = match all.is_empty() {
                    true => code,
                    false => format!("{all}.into_iter().chain({code})"),
                };
            }
            let code = format!("{}({all})", extreme(name));
            return Ok(Some(Term::new(code, Kind::Number)));
        }
        let mut terms = Vec::new();
        for argument in &call.arguments {
            let Some(argument) = argument.as_expression() else {
                return Ok(None);
            };
            terms.push(argument);
        }
        if let Some(term) = self.object_function(name, &terms)? {
            return Ok(Some(term));
        }
        let term = match (name, terms.as_slice()) {
            ("Buffer.concat", [list])
                if let Expression::ArrayExpression(list) = list.get_inner_expression() =>
            {
                let mut parts = Vec::new();
                for part in &list.elements {
                    let Some(part) = part.as_expression() else {
                        return stop("joins a computed list of bytes");
                    };
                    let part = self.value(part)?;
                    parts.push(self.bytes(&part)?);
                }
                let code = format!("join_bytes([{}])", parts.join(", "));
                Term::new(code, Kind::Raw)
            }
            ("Buffer.from", arguments) => return self.buffer(arguments),
            ("Date.UTC", parts) => {
                let time = self.date_of_parts("utc_time", parts)?;
                Term::new(time.code, Kind::Number)
            }
            ("Date.parse", [text]) => {
                let text = self.value(text)?;
                let text = match text.kind {
                    Kind::Date => self.text(&text)?,
                    _ => self.by_reference(&text)?,
                };
                Term::new(format!("date_parse({text})"), Kind::Number)
            }
            ("decodeURI" | "decodeURIComponent", [text]) => {
                let text = self.value(text)?;
                let text = self.by_reference(&text)?;
                self.must_throw()?;
                Term::new(format!("{}({text})?", crate::rust::snake(name)), Kind::Text)
            }
            ("encodeURI" | "encodeURIComponent", [text]) => {
                let text = self.value(text)?;
                let text = self.by_reference(&text)?;
                Term::new(format!("{}({text})", crate::rust::snake(name)), Kind::Text)
            }
            ("URL.parse", [address]) => {
                let address = self.value(address)?;
                let address = self.by_reference(&address)?;
                Term::new(format!("Url::new({address}).ok()"), Kind::MaybeLink)
            }
            ("atob", [text]) => self.recoded(text, "base64", "latin1")?,
            ("btoa", [text]) => self.recoded(text, "latin1", "base64")?,
            ("parseFloat" | "Number.parseFloat", [text]) => {
                let text = self.value(text)?;
                let text = self.by_reference(&text)?;
                Term::new(format!("parse_float({text})"), Kind::Number)
            }
            ("parseInt" | "Number.parseInt", [text, rest @ ..]) if rest.len() < 2 => {
                let text = self.value(text)?;
                let text = self.by_reference(&text)?;
                let radix = match rest.first() {
                    Some(radix) => self.value(radix)?.constant,
                    None => 0.into(),
                };
                let Some(radix) = radix.as_u64() else {
                    return stop("reads a number with a computed radix");
                };
                Term::new(format!("parse_int({text}, {radix})"), Kind::Number)
            }
            ("Math.random", []) => Term::new("random()", Kind::Number),
            ("crypto.randomUUID", []) => Term::new("random_uuid()", Kind::Text),
            (
                "isFinite" | "isNaN" | "Number.isFinite" | "Number.isInteger" | "Number.isNaN",
                [number],
            ) => {
                if self.is_mixed_count(number) {
                    return stop("tests a value that can be `NaN` or `null`");
                }
                let number = self.value(number)?;
                self.number_test(name, &number)?
            }
            ("Number.isSafeInteger", [number]) => {
                let number = self.value(number)?;
                boolean(format!("{}.is_safe_integer()", self.reference(&number)?))
            }
            ("Math.round", [number]) => {
                let number = self.value(number)?;
                let number = self.number(&number)?;
                Term::new(
                    calculated(&format!("({number} + 0.5)"), "floor"),
                    Kind::Number,
                )
            }
            ("Math.abs" | "Math.ceil" | "Math.floor" | "Math.sqrt" | "Math.trunc", [number]) => {
                let number = self.value(number)?;
                let number = self.number(&number)?;
                let method = name.trim_start_matches("Math.");
                Term::new(calculated(&number, method), Kind::Number)
            }
            (
                "Math.acos" | "Math.asin" | "Math.atan" | "Math.cbrt" | "Math.cos" | "Math.cosh"
                | "Math.exp" | "Math.expm1" | "Math.log" | "Math.log10" | "Math.log1p"
                | "Math.log2" | "Math.sin" | "Math.sinh" | "Math.tan" | "Math.tanh",
                [number],
            ) => {
                let number = self.value(number)?;
                let number = self.number(&number)?;
                let method = match name.trim_start_matches("Math.") {
                    "expm1" => "exp_m1",
                    "log" => "ln",
                    "log1p" => "ln_1p",
                    method => method,
                };
                Term::new(calculated(&number, method), Kind::Number)
            }
            ("Math.sign", [number]) => {
                let number = self.value(number)?;
                let number = self.number(&number)?;
                Term::new(format!("sign({})", bare(&number)), Kind::Number)
            }
            ("Math.clz32" | "Math.fround", [number]) => {
                let number = self.value(number)?;
                let number = self.number(&number)?;
                let function = name.trim_start_matches("Math.");
                Term::new(format!("{function}({})", bare(&number)), Kind::Number)
            }
            ("Math.imul", [one, two]) => {
                let (one, two) = (self.value(one)?, self.value(two)?);
                let (one, two) = (self.number(&one)?, self.number(&two)?);
                let code = format!("imul({}, {})", bare(&one), bare(&two));
                Term::new(code, Kind::Number)
            }
            ("Math.atan2" | "Math.pow", [one, two]) => {
                let (one, two) = (self.value(one)?, self.value(two)?);
                let (one, two) = (self.number(&one)?, self.number(&two)?);
                let function = if name == "Math.pow" { "powf" } else { "atan2" };
                let code = format!("f64::{function}({}, {})", bare(&one), bare(&two));
                Term::new(code, Kind::Number)
            }
            ("Math.hypot", numbers) => {
                Term::new(format!("hypot({})", self.numbers(numbers)?), Kind::Number)
            }
            ("String.fromCharCode", codes) => {
                let code = format!("letters_of({})", self.numbers(codes)?);
                Term::new(code, Kind::Text)
            }
            ("Math.max" | "Math.min", [_, ..]) => {
                let mut numbers = Vec::new();
                for number in terms {
                    let number = self.value(number)?;
                    numbers.push(self.number(&number)?);
                }
                let function = extreme(name);
                Term::new(
                    format!("{function}([{}])", numbers.join(", ")),
                    Kind::Number,
                )
            }
            _ => return Ok(None),
        };
        Ok(Some(term))
    }

    pub fn optional_date(&mut self, value: &Expression<'a>) -> Result<Option<String>> {
        let Expression::ConditionalExpression(own) = value.get_inner_expression() else {
            return Ok(None);
        };
        let (yes, no) = (self.value(&own.consequent)?, self.value(&own.alternate)?);
        let is_nothing = |term: &Term| term.is_nothing() || term.constant.is_null();
        let (yes, no) = match (yes.kind, no.kind) {
            (Kind::Date, Kind::Constant | Kind::Undefined) if is_nothing(&no) => {
                (format!("Some({})", self.iso_text(&yes)?), "None".into())
            }
            (Kind::Constant | Kind::Undefined, Kind::Date) if is_nothing(&yes) => {
                ("None".into(), format!("Some({})", self.iso_text(&no)?))
            }
            _ => return Ok(None),
        };
        let test = self.condition(&own.test)?.into_code();
        Ok(Some(format!("if {test} {{ {yes} }} else {{ {no} }}")))
    }

    pub fn iso_text(&mut self, date: &Term) -> Result<String> {
        if is_now(&date.code) {
            let text = date_value(date);
            return self.text(&text);
        }
        self.must_throw()?;
        Ok(format!("valid_iso_date({})?", bare(&date.code)))
    }

    pub fn text_method(
        &mut self,
        object: &Term,
        method: &str,
        call: &CallExpression<'a>,
    ) -> Result<Option<Term>> {
        let mut arguments = Vec::new();
        for argument in &call.arguments {
            match argument.as_expression() {
                Some(argument) => arguments.push(argument),
                None => return Ok(None),
            }
        }
        if let Some(term) = self.intl_method(object, method, &arguments)? {
            return Ok(Some(term));
        }
        match (object.kind, method, arguments.as_slice()) {
            (Kind::Collator, "compare", [one, two]) => {
                let (one, two) = (self.value(one)?, self.value(two)?);
                let (one, two) = (self.by_reference(&one)?, self.by_reference(&two)?);
                let code = format!("{}.compare({one}, {two})", object.code);
                return Ok(Some(Term::new(code, Kind::Number)));
            }
            (kind, "localeCompare", [other, ..])
                if is_text(kind) || object.constant.is_string() =>
            {
                let other = self.value(other)?;
                let other = self.by_reference(&other)?;
                let collator = self.collator(&call.arguments[1..])?.code;
                let code = match collator.as_str() {
                    "Collator::default()" => {
                        format!("{}.locale_compare({other})", self.reference(object)?)
                    }
                    _ => format!(
                        "{collator}.compare({}, {other})",
                        self.by_reference(object)?
                    ),
                };
                return Ok(Some(Term::new(code, Kind::Number)));
            }
            (Kind::BigInt | Kind::Raw, ..)
                if let Some(term) = self.big_method(object, method, &arguments)? =>
            {
                return Ok(Some(term));
            }
            (Kind::Date, "getTime" | "valueOf", []) => {
                return Ok(Some(Term::new(&*object.code, Kind::Number)));
            }
            (Kind::LinkParams, "toString", []) => {
                return Ok(Some(Term::new(
                    format!("{}.params().to_string()", object.code),
                    Kind::Text,
                )));
            }
            (Kind::Address, "toString", []) => {
                let link = self.request_url(object)?;
                return Ok(Some(Term::new(format!("{}.href()", link.code), Kind::Text)));
            }
            (Kind::Link | Kind::Params, "toString", []) => {
                return Ok(Some(Term::new(
                    format!("{}.to_string()", object.code),
                    Kind::Text,
                )));
            }
            (Kind::Date, "toISOString", []) if self.mode.throws && !is_now(&object.code) => {
                let code = self.iso_text(object)?;
                return Ok(Some(Term::new(code, Kind::Text)));
            }
            (Kind::Date, "toISOString" | "toJSON", []) => return Ok(Some(date_value(object))),
            (Kind::Date, ..) => return self.date_method(object, method, &arguments),
            (kind, "toString", [radix])
                if !matches!(kind, Kind::Bytes | Kind::Raw | Kind::Text) =>
            {
                let radix = self.value(radix)?;
                let (number, radix) = (self.by_reference(object)?, self.by_reference(&radix)?);
                return Ok(Some(Term::new(
                    format!("in_radix({}, {radix})", bare(&number)),
                    Kind::Text,
                )));
            }
            (Kind::Bytes | Kind::Raw, "toString", [] | [_]) => {
                return self
                    .bytes_as_text(object, arguments.first().copied())
                    .map(Some);
            }
            (Kind::Pattern, "exec", [text]) => {
                self.has_own_place(object, call)?;
                let pattern = &object.constant;
                let flags = pattern["flags"].as_str().unwrap_or_default();
                let source = pattern["source"].as_str().unwrap_or_default();
                let pattern = self::pattern(source, &flags.replace('g', ""))?;
                let text = self.value(text)?;
                let text = self.reference(&text)?;
                let code = format!("{text}.found({})", pattern.code);
                return Ok(Some(Term::new(code, Kind::Found)));
            }
            (kind, "toFixed", digits) if is_text(kind) || kind == Kind::Number => {
                let digits = match digits.first() {
                    Some(digits) => self.value(digits)?.constant.as_u64(),
                    None => Some(0),
                };
                let Some(digits) = digits else {
                    return stop("writes a number with a computed number of digits");
                };
                let number = self.number(object)?;
                let code = format!("to_fixed({}, {digits})", bare(&number));
                return Ok(Some(Term::new(code, Kind::Text)));
            }
            (Kind::Constant, ..) if object.constant.is_string() => {}
            (Kind::Documents, "toReversed" | "toSorted", _) => {}
            (kind, ..) if is_text(kind) => {}
            _ => return Ok(None),
        }
        let text = self.reference(object)?;
        match (method, arguments.as_slice()) {
            ("sort" | "toSorted", []) if method == "toSorted" || !object.is_place => {
                let code = format!("{text}.sorted_as_texts()");
                return Ok(Some(Term::new(code, Kind::Owned)));
            }
            ("sort" | "toSorted", [order]) => {
                let code = self.sorted(&text, order)?;
                return Ok(Some(Term::new(code, Kind::Owned)));
            }
            ("flat", []) => {
                return Ok(Some(Term::new(format!("{text}.flat()"), Kind::Owned)));
            }
            ("concat", others) => {
                let mut code = text;
                for other in others {
                    let other = self.value(other)?;
                    code.push_str(&format!(".concat({})", self.by_reference(&other)?));
                }
                return Ok(Some(Term::new(code, Kind::Owned)));
            }
            ("reverse" | "toReversed", []) if method == "toReversed" || !object.is_place => {
                let code = format!("{text}.reversed()");
                return Ok(Some(Term::new(code, Kind::Owned)));
            }
            _ => {}
        }
        let scalar = |code: String| Ok(Some(Term::new(code, Kind::Scalar)));
        let (kind, count) = match method {
            "match" | "replace" | "replaceAll" | "search" | "split" => (Kind::Scalar, 0),
            "slice" => (Kind::Owned, 2),
            "at" => (Kind::Owned, 1),
            "substring" | "padStart" | "padEnd" => (Kind::Scalar, 2),
            "charAt" => (Kind::Scalar, 1),
            "charCodeAt" | "indexOf" | "lastIndexOf" => (Kind::Number, 1),
            "codePointAt" => (Kind::Scalar, 1),
            "repeat" => (Kind::Scalar, 1),
            "fill" if arguments.len() == 1 && !object.is_place => (Kind::Owned, 1),
            "normalize" => {
                let form = match arguments.first() {
                    Some(form) => self.value(form)?.constant,
                    None => "NFC".into(),
                };
                return match form.as_str() {
                    Some(form) => scalar(format!("{text}.normalized(\"{form}\")")),
                    None => Ok(None),
                };
            }
            _ => return Ok(None),
        };
        match (method, arguments.as_slice()) {
            ("match", [search]) => {
                let search = self.value(search)?;
                if search.kind != Kind::Pattern {
                    return Ok(None);
                }
                let is_global = search.constant["flags"]
                    .as_str()
                    .is_some_and(|flags| flags.contains('g'));
                let kind = if is_global { Kind::Owned } else { Kind::Found };
                let code = format!("{text}.found({})", search.code);
                Ok(Some(Term::new(code, kind)))
            }
            ("search", [pattern]) => {
                let pattern = self.value(pattern)?;
                if pattern.kind != Kind::Pattern {
                    return Ok(None);
                }
                let code = format!("{text}.found_at({})", pattern.code);
                Ok(Some(Term::new(code, Kind::Number)))
            }
            ("split", [separator, limit @ ..]) if limit.len() < 2 => {
                let separator = self.value(separator)?;
                let separator = self.search(&separator)?;
                let code = match object.kind {
                    Kind::Constant | Kind::Header | Kind::Text => {
                        format!("Js::split(&{text}, {separator})")
                    }
                    _ => format!("{text}.split({separator})"),
                };
                let code = match limit {
                    [limit] => {
                        let limit = self.value(limit)?;
                        if !limit.constant.is_u64() {
                            return Ok(None);
                        }
                        format!("{code}.slice(0, {})", self.by_reference(&limit)?)
                    }
                    _ => code,
                };
                Ok(Some(Term::new(code, Kind::Owned)))
            }
            ("replace" | "replaceAll", [search, by]) => {
                let pattern = self.value(search)?;
                let search = self.search(&pattern)?;
                let is_function = self.function_at(by).is_some()
                    || self.is_own_function(by)
                    || self.function_called(by).is_some();
                if is_function || self.is_global(by) {
                    let by = self.replacement(&pattern, by)?;
                    let method = match method {
                        "replace" => "replaced_with",
                        _ => "replaced_all_with",
                    };
                    return scalar(format!("{text}.{method}({search}, {by})"));
                }
                let by = self.value(by)?;
                let by = self.by_reference(&by)?;
                let method = match method {
                    "replace" => "replaced",
                    _ => "replaced_all",
                };
                scalar(format!("{text}.{method}({search}, {by})"))
            }
            (_, given) if count > 0 && given.len() <= count => {
                let mut code = Vec::new();
                for at in 0..count {
                    code.push(match given.get(at) {
                        Some(argument) => {
                            let term = self.value(argument)?;
                            self.by_reference(&term)?
                        }
                        None => "None::<Value>".into(),
                    });
                }
                let method = match method {
                    "fill" => "filled".into(),
                    "repeat" => "repeated".into(),
                    method => crate::rust::snake(method),
                };
                let code = format!("{text}.{method}({})", code.join(", "));
                Ok(Some(Term::new(code, kind)))
            }
            _ => Ok(None),
        }
    }

    fn replacement(&mut self, pattern: &Term, by: &Expression<'a>) -> Result<String> {
        let count = pattern.constant["source"].as_str().map_or(0, groups);
        let source = match self.function_at(by) {
            Some(source) => Some(source),
            None => self.function_called(by).map(|(_, source)| source),
        };
        if source.is_some_and(|source| source.parameters.items.len() > count + 1) {
            return stop("asks where a text was found");
        }
        let name = self.name("found");
        self.names.remove(&name);
        let given: Vec<Term> = (0..=count)
            .map(|at| Term::place(format!("{name}.group({at})"), Kind::Scalar))
            .collect();
        let is_longer = self
            .function_at(by)
            .is_some_and(|source| single(source.body).is_none());
        let code = self.inside_callback(|own| match is_longer {
            true => own.called(by, &given, |own, source| {
                own.steps(source, Output::FieldValue)
            }),
            false => {
                let term = own.converted(by, &given)?;
                own.text(&term)
            }
        })?;
        let places = given.iter().map(|own| own.code.as_str());
        let code = places.fold(code, |code, place| passed(&code, place));
        match can_fail(&code) {
            true => stop(FAILS_IN_CALLBACK),
            false => {
                let shown = if mentions(&code, &name) { &name } else { "_" };
                Ok(format!("|{shown}| {}", bare(&code)))
            }
        }
    }

    fn search(&mut self, term: &Term) -> Result<String> {
        match term.kind {
            Kind::Pattern => Ok(term.code.clone()),
            Kind::Constant if term.constant.is_string() => self.by_reference(term),
            _ => self.text(term),
        }
    }
}
