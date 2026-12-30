use oxc::ast::ast::{AssignmentExpression, AssignmentTarget, Expression, ObjectExpression};
use oxc::syntax::operator::{AssignmentOperator, LogicalOperator};

use super::{
    Kind, Output, Result, Term, Translator,
    changes::Target,
    members::{Member, OPERATION_ARGS, OPERATION_RESULT},
    mentions, stop,
    values::Property,
    waits,
};

pub const ARGS: &str = "args.args";
pub const DATA: &str = "args.args.data_ref()";
pub const DOC: &str = "args.result.doc_ref()";
pub const DOCS: &str = "args.result.docs_ref()";
pub const FILE: &str = "args.req.file";
pub const FILE_PART: &str = "args.req.file.as_ref()";
pub const TOTAL: &str = "args.result.total_docs()";
pub const RESULT: &str = "args.result";

const ARGUMENTS: [&str; 29] = [
    "allQueues",
    "autosave",
    "currentDepth",
    "depth",
    "disableEmail",
    "disableErrors",
    "disableTransaction",
    "disableVerificationEmail",
    "draft",
    "duplicateFromID",
    "expiration",
    "flattenLocales",
    "includeLockStatus",
    "joins",
    "limit",
    "overrideAccess",
    "overrideLock",
    "overwriteExistingFiles",
    "page",
    "pagination",
    "populate",
    "publishAllLocales",
    "select",
    "selectedLocales",
    "showHiddenFields",
    "sort",
    "trash",
    "unpublishAllLocales",
    "where",
];

pub fn owner(place: &str) -> &str {
    match place {
        DATA => ARGS,
        DOC | DOCS => RESULT,
        place => place,
    }
}

pub fn changeable(place: &str) -> String {
    match place {
        DATA | DOC | DOCS => place.replace("_ref()", "_mut()"),
        place => place.into(),
    }
}

fn is_part(key: &str, parts: &[Member]) -> bool {
    parts.iter().any(|(name, ..)| *name == key)
}

impl<'a> Translator<'_, 'a> {
    pub fn operation_part(&self, term: &Term, key: &str) -> Option<Term> {
        match term.kind {
            Kind::Fields(OPERATION_ARGS) if key == "req" => {
                Some(Term::place("args.req", Kind::Request))
            }
            Kind::Fields(OPERATION_ARGS) if key == "data" => {
                Some(Term::place(DATA, Kind::Optional))
            }
            Kind::Fields(OPERATION_ARGS) if ARGUMENTS.contains(&key) => {
                Some(Term::new(format!("{ARGS}.arg(\"{key}\")"), Kind::Owned))
            }
            Kind::Fields(OPERATION_RESULT) if key == "docs" => {
                Some(Term::place(DOCS, Kind::Documents))
            }
            Kind::Fields(OPERATION_RESULT) if !is_part(key, OPERATION_RESULT) => Some(Term::place(
                format!("{DOC}.prop({})", crate::rust::quote(key)),
                Kind::Json,
            )),
            _ => None,
        }
    }

    pub fn operation_target(&self, term: &Term, path: &[String]) -> Result<Option<Target>> {
        let code = match (term.kind, path.first()) {
            (Kind::Optional, _) if term.code == DATA => DATA,
            (Kind::Fields(OPERATION_ARGS), Some(key)) => {
                if !self.owns_file || self.is_in_callback {
                    return stop("changes the arguments of an operation in an unusual place");
                }
                if !ARGUMENTS.contains(&key.trim_matches('"')) {
                    return stop(format!("sets {key} of the arguments of an operation"));
                }
                return Ok(Some(Target::Property(term.clone(), path.to_vec())));
            }
            (Kind::Fields(OPERATION_RESULT), Some(key)) => {
                if key == "\"docs\"" || is_part(key.trim_matches('"'), OPERATION_RESULT) {
                    return stop(format!("sets {key} of the result"));
                }
                DOC
            }
            _ => return Ok(None),
        };
        let object = Term::place(code, Kind::Optional);
        Ok(Some(Target::Property(object, path.to_vec())))
    }

    pub fn operation_change(
        &mut self,
        assignment: &AssignmentExpression<'a>,
        value: &Expression<'a>,
    ) -> Result<Option<String>> {
        let AssignmentTarget::StaticMemberExpression(member) = &assignment.left else {
            return Ok(None);
        };
        let Ok(object) = self.value(&member.object) else {
            return Ok(None);
        };
        let key = member.property.name.as_str();
        let (own, method) = match (object.kind, key) {
            (Kind::Fields(OPERATION_ARGS), "data") => (ARGS, "with_data_of"),
            (Kind::Fields(OPERATION_RESULT), "docs") => (RESULT, "with_docs"),
            _ => return self.file_change(&object, key, assignment, value),
        };
        if assignment.operator != AssignmentOperator::Assign || self.is_in_callback {
            return stop(format!("changes `{key}` in an unusual way"));
        }
        let value = match own {
            ARGS => {
                let data = self.object_of(value)?;
                self.document(&data)?
            }
            _ => self.listed_as(value)?,
        };
        self.change(own)?;
        self.forget(DATA, "the data");
        self.forget(DOCS, "the documents");
        let name = self.name(key);
        self.names.remove(&name);
        Ok(Some(format!(
            "let {name} = {value};\n{own} = {own}.{method}({name});"
        )))
    }

    fn file_change(
        &mut self,
        object: &Term,
        key: &str,
        assignment: &AssignmentExpression<'a>,
        value: &Expression<'a>,
    ) -> Result<Option<String>> {
        let is_file = object.kind == Kind::Request && key == "file";
        if !is_file && object.kind != Kind::Upload {
            return Ok(None);
        }
        let is_own = object.code == if is_file { "args.req" } else { FILE };
        if !self.owns_file || !is_own || self.is_in_callback {
            return stop("changes the file of a request");
        }
        if assignment.operator != AssignmentOperator::Assign {
            return stop("changes the file of a request with an unusual operator");
        }
        let value = match is_file {
            true => self.file(value)?,
            false => self.file_part(key, value)?,
        };
        self.change(ARGS)?;
        self.forget(FILE_PART, "the file");
        let (first, value) = match mentions(&value, "args") || waits(&value) {
            true => {
                let name = self.name(if is_file { "file" } else { key });
                self.names.remove(&name);
                (format!("let {name} = {value};\n"), name)
            }
            false => (String::new(), value),
        };
        Ok(Some(match is_file {
            true => format!("{first}args.set_file({value});"),
            false => format!("{first}args.change_file(|file| file.{key} = {value});"),
        }))
    }

    fn other_arguments(&mut self, properties: &[Property<'_, 'a>]) -> Result<String> {
        let filled = self.filled.clone();
        let (lines, code) = self.changed_arguments(properties)?;
        self.filled = filled;
        let result = self.leaf(format!("Some({code})"));
        Ok(match lines.is_empty() {
            true => result,
            false => format!("{{\n{lines}{result}\n}}"),
        })
    }

    fn changed_arguments(&mut self, properties: &[Property<'_, 'a>]) -> Result<(String, String)> {
        self.must_throw()?;
        let mut lines = String::new();
        let mut code = String::from(ARGS);
        for property in properties {
            let (key, value) = match property {
                Property::Value(key, value) => (key, value),
                Property::Spread(value) => {
                    let (test, sides) = match value.get_inner_expression() {
                        Expression::ConditionalExpression(own) => {
                            (&own.test, [Some(&own.consequent), Some(&own.alternate)])
                        }
                        Expression::LogicalExpression(own)
                            if own.operator == LogicalOperator::And =>
                        {
                            (&own.left, [Some(&own.right), None])
                        }
                        _ => return stop("returns other arguments of an operation"),
                    };
                    self.change(ARGS)?;
                    if code != ARGS {
                        lines.push_str(&format!("{ARGS} = {code};\n"));
                        code = ARGS.into();
                    }
                    let test = self.condition(test)?;
                    let mut changes = Vec::new();
                    for side in sides {
                        let properties = match side.map(Expression::get_inner_expression) {
                            Some(Expression::ObjectExpression(side)) => self.properties(side)?,
                            None => Vec::new(),
                            Some(_) => return stop("returns other arguments of an operation"),
                        };
                        changes.push(match properties.is_empty() {
                            true => String::new(),
                            false => {
                                let (first, code) = self.changed_arguments(&properties)?;
                                format!("{first}{ARGS} = {code};\n")
                            }
                        });
                    }
                    lines.push_str(&match (&*changes[0], &*changes[1]) {
                        ("", "") => continue,
                        (yes, "") => format!("if {} {{\n{yes}}}\n", test.into_code()),
                        ("", no) => format!("if {} {{\n{no}}}\n", test.negate().into_code()),
                        (yes, no) => {
                            format!("if {} {{\n{yes}}} else {{\n{no}}}\n", test.into_code())
                        }
                    });
                    continue;
                }
                Property::Computed(..) => return stop("returns other arguments of an operation"),
            };
            if key == "data" {
                let data = self.object_of(value)?;
                let data = self.document(&data)?;
                let name = self.name("data");
                self.names.remove(&name);
                lines.push_str(&format!("let {name} = {data};\n"));
                code.push_str(&format!(".with_data_of({name})"));
                self.filled.insert(DATA.into());
                continue;
            }
            if !ARGUMENTS.contains(&key.as_str()) {
                return stop(format!("sets \"{key}\" of the arguments of an operation"));
            }
            let value = self.value(value)?;
            let (first, value) = self.apart(&value, ARGS)?;
            lines.push_str(&first);
            code.push_str(&format!(".with_arg(\"{key}\", {value})?"));
            self.filled.insert(format!("{ARGS}.{key}"));
        }
        Ok((lines, code))
    }

    pub fn operation(&mut self, object: &ObjectExpression<'a>, output: Output) -> Result<String> {
        let own = match output {
            Output::DefaultOperation => ARGS,
            _ => RESULT,
        };
        let properties = self.properties(object)?;
        let [Property::Spread(first), rest @ ..] = properties.as_slice() else {
            return stop("returns other arguments or another result of an operation");
        };
        if self.value(first)?.code != own {
            return stop("returns other arguments or another result of an operation");
        }
        if output == Output::DefaultOperation
            && !matches!(rest, [Property::Value(key, _)] if key == "data")
        {
            return self.other_arguments(rest);
        }
        let (method, value) = match (output, rest) {
            (Output::DefaultOperation, [Property::Value(key, value)]) if key == "data" => {
                let data = self.object_of(value)?;
                ("with_data_of", self.document(&data)?)
            }
            (Output::DefaultResult, [Property::Value(key, value)]) if key == "docs" => {
                ("with_docs", self.listed_as(value)?)
            }
            (Output::DefaultResult, _)
                if rest.iter().all(|property| match property {
                    Property::Value(key, _) => key != "docs" && !is_part(key, OPERATION_RESULT),
                    _ => false,
                }) =>
            {
                let doc = self.object(object)?;
                ("with_doc", self.document(&doc)?)
            }
            _ => return stop("returns other arguments or another result of an operation"),
        };
        let name = self.name(match method {
            "with_data_of" => "data",
            "with_docs" => "docs",
            _ => "doc",
        });
        self.names.remove(&name);
        let result = self.leaf(format!("Some({own}.{method}({name}))"));
        Ok(format!("{{\nlet {name} = {value};\n{result}\n}}"))
    }
}
