use oxc::ast::ast::{AssignmentExpression, AssignmentTarget, Expression, ObjectExpression};
use oxc::syntax::operator::AssignmentOperator;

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
