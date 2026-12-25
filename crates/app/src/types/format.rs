use super::doc::{Doc, group, indent, join, print, text};

#[derive(Debug)]
enum Type {
    Keyword(String),
    Raw(String),
    Reference(String, Vec<Type>),
    Union(Vec<Type>),
    Intersection(Vec<Type>),
    Array(Box<Type>),
    Rest(Box<Type>),
    Tuple(Vec<Type>),
    Object(Vec<Member>, bool),
}

#[derive(Debug)]
struct Member {
    comment: Vec<String>,
    key: String,
    value: Type,
}

#[derive(Debug)]
struct Unknown;

type Parsed<T> = Result<T, Unknown>;

const KEYWORDS: [&str; 14] = [
    "any",
    "bigint",
    "boolean",
    "false",
    "never",
    "null",
    "number",
    "object",
    "string",
    "symbol",
    "true",
    "undefined",
    "unknown",
    "void",
];

struct Parser<'a> {
    source: &'a str,
    position: usize,
}

fn is_word(char: char) -> bool {
    char.is_alphanumeric() || matches!(char, '_' | '$')
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.position..]
    }

    fn space(&mut self) -> &'a str {
        let rest = self.rest();
        let skipped = &rest[..rest.len() - rest.trim_start().len()];
        self.position += skipped.len();
        skipped
    }

    fn peek(&mut self) -> Option<char> {
        self.space();
        self.rest().chars().next()
    }

    fn take(&mut self, token: &str) -> bool {
        let start = self.position;
        self.space();
        let is_there = self.rest().starts_with(token);
        self.position = if is_there {
            self.position + token.len()
        } else {
            start
        };
        is_there
    }

    fn expect(&mut self, token: &str) -> Parsed<()> {
        self.take(token).then_some(()).ok_or(Unknown)
    }

    fn word(&mut self) -> &'a str {
        self.space();
        let rest = self.rest();
        let word = &rest[..rest.find(|char| !is_word(char)).unwrap_or(rest.len())];
        self.position += word.len();
        word
    }

    fn string(&mut self) -> Parsed<String> {
        let rest = self.rest();
        let quote = rest.chars().next().ok_or(Unknown)?;
        let mut is_escaped = false;
        let end = rest
            .char_indices()
            .skip(1)
            .find(|(_, char)| {
                let is_end = !is_escaped && *char == quote;
                is_escaped = !is_escaped && *char == '\\';
                is_end
            })
            .ok_or(Unknown)?
            .0;
        self.position += end + 1;
        Ok(requote(&rest[1..end]))
    }

    fn comment(&mut self) -> Parsed<Vec<String>> {
        if !self.take("/**") {
            return Ok(Vec::new());
        }
        let rest = self.rest();
        let end = rest.find("*/").ok_or(Unknown)?;
        self.position += end + 2;
        let mut lines = vec!["/**".to_owned()];
        let mut inner = rest[..end].split('\n').skip(1).peekable();
        while let Some(line) = inner.next() {
            if inner.peek().is_some() {
                lines.push(format!(" {}", line.trim()));
            }
        }
        lines.push(" */".into());
        Ok(lines)
    }

    fn union(&mut self) -> Parsed<Type> {
        self.take("|");
        let mut types = vec![self.intersection()?];
        while self.take("|") {
            types.push(self.intersection()?);
        }
        Ok(one_or(types, Type::Union))
    }

    fn intersection(&mut self) -> Parsed<Type> {
        let mut types = vec![self.array()?];
        while self.take("&") {
            types.push(self.array()?);
        }
        Ok(one_or(types, Type::Intersection))
    }

    fn array(&mut self) -> Parsed<Type> {
        let mut value = self.single()?;
        while self.rest().starts_with("[]") {
            self.position += 2;
            value = Type::Array(Box::new(value));
        }
        Ok(value)
    }

    fn list(&mut self, end: &str) -> Parsed<Vec<Type>> {
        let mut types = Vec::new();
        while !self.take(end) {
            types.push(if self.take("...") {
                Type::Rest(Box::new(self.array()?))
            } else {
                self.union()?
            });
            if !self.take(",") {
                self.expect(end)?;
                break;
            }
        }
        Ok(types)
    }

    fn single(&mut self) -> Parsed<Type> {
        match self.peek().ok_or(Unknown)? {
            '(' => {
                self.position += 1;
                let value = self.union()?;
                self.expect(")")?;
                Ok(value)
            }
            '[' => {
                self.position += 1;
                Ok(Type::Tuple(self.list("]")?))
            }
            '{' => {
                self.position += 1;
                self.object()
            }
            '"' | '\'' => Ok(Type::Keyword(self.string()?)),
            '-' | '0'..='9' => {
                let rest = self.rest();
                let end = rest
                    .find(|char: char| !char.is_ascii_alphanumeric() && !"+-.".contains(char))
                    .unwrap_or(rest.len());
                self.position += end;
                Ok(Type::Keyword(rest[..end].replace("e+", "e")))
            }
            _ => self.reference(),
        }
    }

    fn reference(&mut self) -> Parsed<Type> {
        let start = self.position;
        let word = self.word();
        if word.is_empty() || matches!(word, "keyof" | "typeof" | "readonly" | "infer" | "unique") {
            return Err(Unknown);
        }
        if KEYWORDS.contains(&word) {
            return Ok(Type::Keyword(word.to_owned()));
        }
        while self.rest().starts_with('.') {
            self.position += 1;
            self.word();
        }
        let name = self.source[start..self.position].to_owned();
        let parameters = if self.rest().starts_with('<') {
            self.position += 1;
            self.list(">")?
        } else {
            Vec::new()
        };
        Ok(Type::Reference(name, parameters))
    }

    fn object(&mut self) -> Parsed<Type> {
        let breaks = self.space().contains('\n');
        let mut members = Vec::new();
        while !self.take("}") {
            members.push(self.member()?);
            let _ = self.take(";") || self.take(",");
        }
        Ok(Type::Object(members, breaks))
    }

    fn member(&mut self) -> Parsed<Member> {
        let comment = self.comment()?;
        let mut key = match self.peek().ok_or(Unknown)? {
            '"' | '\'' => self.string()?,
            '[' => {
                let rest = self.rest();
                let end = rest.find(']').ok_or(Unknown)? + 1;
                self.position += end;
                rest[..end].to_owned()
            }
            _ => self.word().to_owned(),
        };
        if key.is_empty() {
            return Err(Unknown);
        }
        if self.take("?") {
            key.push('?');
        }
        self.expect(":")?;
        let start = self.position;
        let value = match self.union() {
            Ok(value) if self.is_end() => value,
            _ => {
                self.position = start;
                self.raw()?
            }
        };
        Ok(Member {
            comment,
            key,
            value,
        })
    }

    fn is_end(&mut self) -> bool {
        let start = self.position;
        let has_newline = self.space().contains('\n');
        let is_end =
            has_newline || self.rest().is_empty() || self.rest().starts_with([';', ',', '}']);
        self.position = start;
        is_end
    }

    fn raw(&mut self) -> Parsed<Type> {
        self.space();
        let mut depth = 0_i32;
        let mut previous = ' ';
        let end = self
            .rest()
            .char_indices()
            .find(|(_, char)| {
                match char {
                    '{' | '(' | '[' | '<' => depth += 1,
                    '>' if previous == '=' => {}
                    '}' | ')' | ']' | '>' => depth -= 1,
                    _ => {}
                }
                previous = *char;
                depth < 0 || depth == 0 && matches!(char, '\n' | ';')
            })
            .map_or(self.rest().len(), |(end, _)| end);
        let raw = self.rest()[..end].trim_end().to_owned();
        self.position += end;
        if raw.is_empty() {
            Err(Unknown)
        } else {
            Ok(Type::Raw(raw))
        }
    }
}

fn one_or(mut types: Vec<Type>, many: impl Fn(Vec<Type>) -> Type) -> Type {
    match types.pop() {
        Some(only) if types.is_empty() => only,
        last => {
            types.extend(last);
            many(types)
        }
    }
}

fn requote(raw: &str) -> String {
    let count = |quote| raw.matches(quote).count();
    let quote = if count('\'') > count('"') { '"' } else { '\'' };
    let mut quoted = String::from(quote);
    let mut chars = raw.chars();
    while let Some(char) = chars.next() {
        match char {
            '\\' => match chars.next() {
                Some(escaped @ ('"' | '\'')) if escaped != quote => quoted.push(escaped),
                Some(escaped) => quoted.extend(['\\', escaped]),
                None => quoted.push('\\'),
            },
            _ if char == quote => quoted.extend(['\\', char]),
            _ => quoted.push(char),
        }
    }
    quoted.push(quote);
    quoted
}

fn is_inline(types: &[Type]) -> bool {
    let is_object = |one: &Type| matches!(one, Type::Object(..) | Type::Reference(..));
    types.iter().filter(|one| is_object(one)).count() == 1
        && types.iter().all(|one| {
            is_object(one) || matches!(one, Type::Keyword(word) if word == "null" || word == "void")
        })
}

impl Type {
    fn is_inline_union(&self) -> bool {
        matches!(self, Self::Union(types) if is_inline(types))
    }

    fn is_short(&self) -> bool {
        match self {
            Self::Keyword(_) | Self::Object(..) => true,
            Self::Reference(_, parameters) => parameters.is_empty(),
            _ => self.is_inline_union(),
        }
    }

    fn nested(self) -> Doc {
        match self {
            Self::Union(_) if self.is_inline_union() => {
                Doc::Concat(vec![text("("), self.doc(), text(")")])
            }
            Self::Union(types) => Doc::Concat(vec![
                text("("),
                group(vec![indent(vec![Doc::Soft, lines(types)]), Doc::Soft]),
                text(")"),
            ]),
            Self::Intersection(_) => Doc::Concat(vec![text("("), self.doc(), text(")")]),
            _ => self.doc(),
        }
    }

    fn in_list(self, is_only: bool) -> Doc {
        match self {
            Self::Union(types) if !is_inline(&types) => {
                if is_only {
                    lines(types)
                } else {
                    group(vec![
                        indent(vec![Doc::IfBreak("(", ""), Doc::Soft, lines(types)]),
                        Doc::Soft,
                        Doc::IfBreak(")", ""),
                    ])
                }
            }
            _ => self.doc(),
        }
    }

    fn doc(self) -> Doc {
        match self {
            Self::Keyword(word) | Self::Raw(word) => text(word),
            Self::Union(types) if is_inline(&types) => {
                join(types.into_iter().map(Self::nested).collect(), || {
                    vec![text(" | ")]
                })
            }
            Self::Union(types) => group(vec![indent(vec![Doc::Soft, lines(types)])]),
            Self::Intersection(types) => intersection(types),
            Self::Array(value) => Doc::Concat(vec![value.nested(), text("[]")]),
            Self::Rest(value) => Doc::Concat(vec![text("..."), value.nested()]),
            Self::Tuple(types) if types.is_empty() => text("[]"),
            Self::Tuple(types) => {
                let is_only = types.len() == 1;
                let types = types
                    .into_iter()
                    .map(|one| group(vec![one.in_list(is_only)]))
                    .collect();
                group(vec![
                    text("["),
                    indent(vec![Doc::Soft, join(types, || vec![text(","), Doc::Line])]),
                    Doc::Soft,
                    text("]"),
                ])
            }
            Self::Reference(name, parameters) if parameters.is_empty() => text(name),
            Self::Reference(name, parameters) => {
                let is_short = parameters.len() == 1 && parameters[0].is_short();
                let parameters: Vec<_> = parameters
                    .into_iter()
                    .map(|one| one.in_list(true))
                    .collect();
                Doc::Concat(if is_short {
                    vec![text(name), text("<"), Doc::Concat(parameters), text(">")]
                } else {
                    vec![
                        text(name),
                        group(vec![
                            text("<"),
                            indent(vec![
                                Doc::Soft,
                                join(parameters, || vec![text(","), Doc::Line]),
                            ]),
                            Doc::Soft,
                            text(">"),
                        ]),
                    ]
                })
            }
            Self::Object(members, _) if members.is_empty() => text("{}"),
            Self::Object(members, breaks) => Doc::Group(
                Box::new(Doc::Concat(vec![
                    text("{"),
                    indent(vec![Doc::Soft, member_list(members, false)]),
                    Doc::Soft,
                    text("}"),
                ])),
                breaks,
            ),
        }
    }
}

fn lines(types: Vec<Type>) -> Doc {
    group(
        types
            .into_iter()
            .enumerate()
            .flat_map(|(index, one)| {
                let start = if index == 0 {
                    vec![Doc::IfBreak("| ", "")]
                } else {
                    vec![Doc::Line, text("| ")]
                };
                start.into_iter().chain([indent(vec![one.nested()])])
            })
            .collect(),
    )
}

fn intersection(types: Vec<Type>) -> Doc {
    let mut docs = Vec::new();
    let mut previous = None;
    let mut was_mixed = false;
    for (index, one) in types.into_iter().enumerate() {
        let is_object = matches!(one, Type::Object(..));
        let doc = one.nested();
        docs.push(match previous {
            None => doc,
            Some(true) if is_object => Doc::Concat(vec![
                text(" & "),
                if was_mixed { indent(vec![doc]) } else { doc },
            ]),
            Some(false) if !is_object => indent(vec![text(" &"), Doc::Line, doc]),
            Some(_) => {
                was_mixed |= index > 1;
                Doc::Concat(vec![
                    text(" & "),
                    if index > 1 { indent(vec![doc]) } else { doc },
                ])
            }
        });
        previous = Some(is_object);
    }
    group(docs)
}

fn comment_lines(comment: Vec<String>) -> Vec<Doc> {
    comment
        .into_iter()
        .flat_map(|line| [text(line), Doc::Hard])
        .collect()
}

fn member_list(members: Vec<Member>, is_interface: bool) -> Doc {
    let last = members.len() - 1;
    let mut docs = Vec::new();
    for (index, member) in members.into_iter().enumerate() {
        docs.extend(comment_lines(member.comment));
        docs.push(group(vec![
            text(member.key),
            text(": "),
            member.value.doc(),
        ]));
        docs.push(if is_interface || index < last {
            text(";")
        } else {
            Doc::IfBreak(";", "")
        });
        if index < last {
            docs.push(if is_interface { Doc::Hard } else { Doc::Line });
        }
    }
    Doc::Concat(docs)
}

fn statement(parser: &mut Parser<'_>) -> Parsed<Doc> {
    let mut docs = comment_lines(parser.comment()?);
    parser.expect("export")?;
    let kind = parser.word();
    let name = parser.word();
    match kind {
        "interface" => {
            parser.expect("{")?;
            let Type::Object(members, _) = parser.object()? else {
                return Err(Unknown);
            };
            docs.push(text(format!("export interface {name} ")));
            docs.push(if members.is_empty() {
                text("{}")
            } else {
                Doc::Concat(vec![
                    text("{"),
                    indent(vec![Doc::Hard, member_list(members, true)]),
                    Doc::Hard,
                    text("}"),
                ])
            });
        }
        "type" => {
            parser.expect("=")?;
            let start = parser.position;
            let value = match parser.union() {
                Ok(value) if parser.is_end() => value,
                _ => {
                    parser.position = start;
                    parser.raw()?
                }
            };
            docs.push(text(format!("export type {name} =")));
            docs.push(match value {
                Type::Union(types) if !is_inline(&types) => {
                    group(vec![indent(vec![Doc::Line, lines(types)])])
                }
                value => Doc::AfterOperator(Box::new(value.doc())),
            });
            docs.push(text(";"));
        }
        _ => return Err(Unknown),
    }
    Ok(Doc::Concat(docs))
}

pub(super) fn format(source: &str) -> Option<String> {
    let mut parser = Parser {
        source,
        position: 0,
    };
    let mut output = String::new();
    loop {
        let newlines = parser.space().matches('\n').count();
        if parser.rest().is_empty() {
            break;
        }
        if !output.is_empty() {
            output.push_str(if newlines > 1 { "\n\n" } else { "\n" });
        }
        output.push_str(&print(statement(&mut parser).ok()?));
    }
    output.push('\n');
    Some(output)
}
