use oxc::{
    ast::ast::{
        AssignmentExpression, AssignmentOperator, BinaryOperator, CallExpression, Expression,
        UnaryOperator,
    },
    semantic::SymbolId,
};
use serde_json::{Map, Value};

use super::{
    INFINITY, Kind, Local, Part, Result, Term, Translator, callbacks::only_expressions, part, stop,
    values::bare,
};
use crate::rust::snake;

const READS: &[(&str, Kind)] = &[
    ("readBigInt64BE", Kind::BigInt),
    ("readBigInt64LE", Kind::BigInt),
    ("readBigUInt64BE", Kind::BigInt),
    ("readBigUInt64LE", Kind::BigInt),
    ("readInt16BE", Kind::Number),
    ("readInt16LE", Kind::Number),
    ("readInt32BE", Kind::Number),
    ("readInt32LE", Kind::Number),
    ("readUInt16BE", Kind::Number),
    ("readUInt16LE", Kind::Number),
    ("readUInt32BE", Kind::Number),
    ("readUInt32LE", Kind::Number),
];

pub fn constant(number: i128) -> Term {
    Term {
        constant: number.to_string().into(),
        ..Term::new(number.to_string(), Kind::BigInt)
    }
}

fn known(term: &Term) -> Option<i128> {
    match &term.constant {
        Value::String(number) if term.kind == Kind::BigInt => number.parse().ok(),
        Value::Number(number) if term.kind == Kind::Constant => number.as_i64().map(i128::from),
        _ => None,
    }
}

pub fn text(term: &Term) -> String {
    match known(term) {
        Some(number) => format!("\"{number}\".to_string()"),
        None => format!("{}.to_string()", term.code),
    }
}

pub fn number(term: &Term) -> Term {
    match known(term).and_then(|number| i64::try_from(number).ok()) {
        Some(number) => Term::constant(number.into()),
        None => Term::new(format!("({} as f64)", term.code), Kind::Number),
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn big_int(&mut self, term: &Term) -> Result<Term> {
        if term.kind == Kind::BigInt {
            return Ok(term.clone());
        }
        let text = match &term.constant {
            Value::Number(number) => number.as_i64().map(i128::from),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        };
        if let Some(number) = text.filter(|_| term.kind == Kind::Constant) {
            return Ok(constant(number));
        }
        self.must_throw()?;
        let value = self.by_reference(term)?;
        Ok(Term::new(format!("big_int({value})?"), Kind::BigInt))
    }

    pub fn big_int_function(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let is_global = match part(&call.callee) {
            Some(Part::Static(callee)) => self.is_global(&callee.object),
            _ => self.is_global(&call.callee),
        };
        if !is_global {
            return Ok(None);
        }
        let name = self.snippet(&call.callee);
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        match (name.trim_matches('`'), arguments.as_slice()) {
            ("BigInt", [value]) => {
                let value = self.value(value)?;
                self.big_int(&value).map(Some)
            }
            (name @ ("BigInt.asIntN" | "BigInt.asUintN"), [bits, value]) => {
                let bits = self.value(bits)?;
                let value = self.value(value)?;
                let (Some(bits), Kind::BigInt) = (bits.constant.as_u64(), value.kind) else {
                    return stop("cuts off an integer in an unusual way");
                };
                let value = bare(&value.code);
                let code = match name {
                    "BigInt.asIntN" => format!("as_int_n({bits}, {value})"),
                    _ => {
                        self.must_throw()?;
                        format!("as_uint_n({bits}, {value})?")
                    }
                };
                Ok(Some(Term::new(code, Kind::BigInt)))
            }
            _ => Ok(None),
        }
    }

    pub fn special_number(&self, number: &Map<String, Value>) -> Option<Result<Term>> {
        let text = |key: &str| number.get(key).and_then(Value::as_str);
        match (text("$bigint"), text("$number")) {
            (Some(digits), _) => Some(self.big_int_literal(digits)),
            (_, Some("Infinity")) => Some(Ok(Term::new(INFINITY, Kind::Number))),
            _ => None,
        }
    }

    pub fn big_int_literal(&self, digits: &str) -> Result<Term> {
        match digits.parse() {
            Ok(number) => Ok(constant(number)),
            Err(_) => stop("uses an integer of more than 128 bits"),
        }
    }

    pub fn big_arithmetic(
        &mut self,
        operator: BinaryOperator,
        left: &Term,
        right: &Term,
    ) -> Result<Term> {
        use BinaryOperator::{
            Addition, BitwiseAnd, BitwiseOR, BitwiseXOR, Division, Exponential, Multiplication,
            Remainder, ShiftLeft, ShiftRight, Subtraction,
        };
        if left.kind != right.kind {
            return stop("computes with a `BigInt` and another value");
        }
        let is_known = known(left).zip(known(right));
        let folded = is_known.and_then(|(left, right)| match operator {
            Addition => left.checked_add(right),
            Subtraction => left.checked_sub(right),
            Multiplication => left.checked_mul(right),
            Division => left.checked_div(right),
            Remainder => left.checked_rem(right),
            Exponential => left.checked_pow(right.try_into().ok()?),
            BitwiseAnd => Some(left & right),
            BitwiseOR => Some(left | right),
            BitwiseXOR => Some(left ^ right),
            _ => None,
        });
        if let Some(number) = folded {
            return Ok(constant(number));
        }
        let name = match operator {
            BitwiseAnd | BitwiseOR | BitwiseXOR => {
                let code = format!("({} {} {})", left.code, operator.as_str(), right.code);
                return Ok(Term::new(code, Kind::BigInt));
            }
            Addition => "add",
            Subtraction => "subtract",
            Multiplication => "multiply",
            Division => "divide",
            Remainder => "remainder",
            Exponential => "power",
            ShiftLeft => "shift_left",
            ShiftRight => "shift_right",
            _ => return stop("computes with a `BigInt` in an unusual way"),
        };
        self.must_throw()?;
        let (left, right) = (bare(&left.code), bare(&right.code));
        let code = format!("big_{name}({left}, {right})?");
        Ok(Term::new(code, Kind::BigInt))
    }

    pub fn big_unary(&mut self, operator: UnaryOperator, term: &Term) -> Result<Term> {
        match operator {
            UnaryOperator::BitwiseNot => Ok(match known(term) {
                Some(number) => constant(!number),
                None => Term::new(format!("(!{})", term.code), Kind::BigInt),
            }),
            UnaryOperator::UnaryNegation => {
                self.big_arithmetic(BinaryOperator::Subtraction, &constant(0), term)
            }
            UnaryOperator::Typeof => Ok(Term::constant("bigint".into())),
            _ => stop("computes with a `BigInt` in an unusual way"),
        }
    }

    pub fn big_pair(&self, left: &Term, right: &Term) -> Result<Option<(String, String)>> {
        let is_big = |term: &Term| term.kind == Kind::BigInt;
        if !is_big(left) && !is_big(right) {
            return Ok(None);
        }
        let code = |term: &Term| match known(term) {
            Some(number) => Some(number.to_string()),
            None => is_big(term).then(|| term.code.clone()),
        };
        match (code(left), code(right)) {
            (Some(left), Some(right)) => Ok(Some((left, right))),
            _ => stop("compares a `BigInt` with another value"),
        }
    }

    pub fn big_method(
        &mut self,
        object: &Term,
        method: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        match (object.kind, method, arguments) {
            (Kind::BigInt, "toString", []) => Ok(Some(Term::new(text(object), Kind::Text))),
            (Kind::BigInt, "toString", [radix]) => {
                let radix = self.value(radix)?;
                let Some(radix @ 2..=36) = radix.constant.as_u64() else {
                    return stop("writes a `BigInt` in a computed way");
                };
                let code = format!("big_text({}, {radix})", bare(&object.code));
                Ok(Some(Term::new(code, Kind::Text)))
            }
            (Kind::BigInt, "valueOf", []) => Ok(Some(object.clone())),
            (Kind::Raw, "slice" | "subarray", [_] | [_, _]) => {
                let mut code = format!("byte_part(&{}", object.code);
                for argument in arguments {
                    let at = self.value(argument)?;
                    code.push_str(&format!(", {}", self.by_reference(&at)?));
                }
                if arguments.len() == 1 {
                    code.push_str(", None::<Value>");
                }
                Ok(Some(Term::new(format!("{code})"), Kind::Raw)))
            }
            (Kind::Raw, method, [] | [_]) => {
                let read = READS.iter().find(|(name, _)| *name == method);
                let Some((_, kind)) = read else {
                    return Ok(None);
                };
                let at = match arguments {
                    [at] => {
                        let at = self.value(at)?;
                        self.number(&at)?
                    }
                    _ => "0.0".into(),
                };
                self.must_throw()?;
                let name = snake(&method.replace("UInt", "Uint"));
                let bytes = match object.is_place {
                    true => format!("&{}", object.code),
                    false => format!("&{}", bare(&object.code)),
                };
                Ok(Some(Term::new(
                    format!("{name}({bytes}, {})?", bare(&at)),
                    *kind,
                )))
            }
            _ => Ok(None),
        }
    }

    pub fn declare_big_int(&mut self, symbol: SymbolId, name: &str, start: &Term) -> String {
        let name = self.name(name);
        let term = Term::place(&*name, Kind::BigInt);
        self.locals.insert(symbol, Local::Term(term));
        format!("let {name}: i128 = {};", bare(&start.code))
    }

    pub fn set_big_int(
        &mut self,
        own: &Term,
        assignment: &AssignmentExpression<'a>,
        right: &Expression<'a>,
    ) -> Result<String> {
        let value = self.value(right)?;
        let (sign, value) = match assignment.operator.to_binary_operator() {
            Some(
                operator @ (BinaryOperator::BitwiseAnd
                | BinaryOperator::BitwiseOR
                | BinaryOperator::BitwiseXOR),
            ) => (operator.as_str(), value),
            Some(operator) => ("", self.big_arithmetic(operator, own, &value)?),
            None if assignment.operator == AssignmentOperator::Assign => ("", value),
            None => return stop(format!("changes the variable `{}`", own.code)),
        };
        if value.kind != Kind::BigInt {
            return stop("keeps another value in place of a `BigInt`");
        }
        self.changed.insert(own.code.clone());
        Ok(format!("{} {sign}= {};", own.code, bare(&value.code)))
    }
}
