use std::path::{Component, Path, PathBuf};

use oxc::ast::ast::Expression;
use serde_json::Value;

use super::{
    Kind, Result, Term, Translator, collections::encoding_name, conditions::Condition, stop,
    values::Property,
};
use crate::{
    components::relative,
    project::Project,
    rust::{quote, snake},
};

pub fn own_path(project: &Project<'_>, text: &str) -> Option<Term> {
    let place = project.place_in_port(Path::new(text))?;
    Some(path_at(&place, text))
}

fn path_at(place: &str, original: &str) -> Term {
    Term {
        known: original.into(),
        ..Term::new(format!("app_path({})", quote(place)), Kind::Text)
    }
}

fn joined(folder: &Path, path: &str) -> PathBuf {
    let mut joined = folder.to_path_buf();
    for part in Path::new(path).components() {
        match part {
            Component::Normal(name) => joined.push(name),
            Component::ParentDir => {
                joined.pop();
            }
            _ => {}
        }
    }
    joined
}

impl<'a> Translator<'_, 'a> {
    pub fn working_folder(&self) -> Term {
        Term {
            known: self.project.root.to_string_lossy().into(),
            ..Term::new("working_folder()", Kind::Text)
        }
    }

    pub fn joined_path(&mut self, name: &str, paths: &[&Expression<'a>]) -> Result<Option<Term>> {
        let mut terms = Vec::new();
        for path in paths {
            terms.push(self.value(path)?);
        }
        let mut rest = terms.as_slice();
        let mut parts = Vec::new();
        if let [first, others @ ..] = rest
            && let Some(own) = first.known.as_str()
        {
            let is_fixed = |term: &&Term| {
                let path = term.constant.as_str();
                path.is_some_and(|path| !path.starts_with('/') && !path.ends_with('/'))
            };
            let fixed: Vec<&Term> = others.iter().take_while(is_fixed).collect();
            let path = fixed.iter().fold(PathBuf::from(own), |path, term| {
                joined(&path, term.constant.as_str().unwrap_or_default())
            });
            let place = self.project.place_in_port(&path);
            let place = place.unwrap_or_else(|| relative(&self.project.root, &path));
            let own = path_at(&place, &path.to_string_lossy());
            if fixed.len() == others.len() {
                return Ok(Some(own));
            }
            if !fixed.is_empty() {
                rest = &others[fixed.len()..];
                parts.push(format!("{}.string()", own.code));
            }
        }
        for term in rest {
            let path = self.by_reference(term)?;
            parts.push(format!("{}.string()", path.trim_start_matches('&')));
        }
        self.must_throw()?;
        let function = match name {
            "resolve" => "resolved_path",
            _ => "join_paths",
        };
        let code = format!("{function}([{}])?", parts.join(", "));
        Ok(Some(Term::new(code, Kind::Text)))
    }

    pub fn file_exists(&mut self, arguments: &[&Expression<'a>]) -> Result<Option<Condition>> {
        let [path] = arguments else {
            return Ok(None);
        };
        let path = self.passed_value(path)?;
        Ok(Some(Condition::new(format!("fs::exists_sync({path})"))))
    }

    pub fn file_function(
        &mut self,
        is_promise: bool,
        name: &str,
        arguments: &[&Expression<'a>],
    ) -> Result<Option<Term>> {
        if !is_promise && !name.ends_with("Sync") {
            return Ok(None);
        }
        let own = name.trim_end_matches("Sync");
        let mut encoding = None;
        let given = match (own, arguments) {
            ("access" | "readdir" | "rmdir" | "stat" | "unlink", [path]) => {
                self.passed_value(path)?
            }
            ("copyFile" | "rename", [from, to]) => {
                let (from, to) = (self.passed_value(from)?, self.passed_value(to)?);
                format!("{from}, {to}")
            }
            ("readFile", [path, options @ ..]) if options.len() < 2 => {
                encoding = self.encoding_of(options.first().copied())?;
                self.passed_value(path)?
            }
            ("appendFile" | "writeFile", [path, content, options @ ..]) if options.len() < 2 => {
                let own = self.encoding_of(options.first().copied())?;
                if own.is_some_and(|own| own != "utf8") {
                    return stop("writes a file with another encoding than `utf8`");
                }
                let path = self.passed_value(path)?;
                format!("{path}, {}", self.content(content)?)
            }
            ("mkdir", [path, options @ ..]) if options.len() < 2 => {
                let options = self.known_file_options(options.first().copied(), &["recursive"])?;
                let is_recursive = options["recursive"] == true;
                format!("{}, {is_recursive}", self.passed_value(path)?)
            }
            ("rm", [path, options @ ..]) if options.len() < 2 => {
                let names = ["force", "recursive"];
                let options = self.known_file_options(options.first().copied(), &names)?;
                let options = match options.is_null() {
                    true => "Value::Null".into(),
                    false => format!("json!({options})"),
                };
                format!("{}, {options}", self.passed_value(path)?)
            }
            _ => return Ok(None),
        };
        let kind = match own {
            "readFile" => Kind::Raw,
            "readdir" => Kind::Item,
            "stat" => Kind::Fields(super::members::STATS),
            _ => Kind::Undefined,
        };
        let code = format!("fs::{}({given})", snake(name));
        let term = match is_promise {
            true => self.wait(&code, kind)?,
            false => {
                self.must_throw()?;
                Term::new(format!("{code}?"), kind)
            }
        };
        Ok(Some(match encoding {
            Some(encoding) => {
                let code = format!("text_of(&{}, {})", term.code, quote(encoding));
                Term::new(code, Kind::Text)
            }
            None => term,
        }))
    }

    fn encoding_of(&mut self, options: Option<&Expression<'a>>) -> Result<Option<&'static str>> {
        let Some(options) = options else {
            return Ok(None);
        };
        let own = match options.get_inner_expression() {
            Expression::ObjectExpression(_) => {
                self.known_file_options(Some(options), &["encoding"])?["encoding"].take()
            }
            _ => self.value(options)?.constant,
        };
        match (&own, own.as_str().and_then(encoding_name)) {
            (Value::Null, _) => Ok(None),
            (_, Some(name)) => Ok(Some(name)),
            _ => stop("reads or writes a file in an unusual way"),
        }
    }

    fn known_file_options(
        &mut self,
        options: Option<&Expression<'a>>,
        names: &[&str],
    ) -> Result<Value> {
        let options = match options.map(Expression::get_inner_expression) {
            None => return Ok(Value::Null),
            Some(Expression::ObjectExpression(options)) => self.properties(options)?,
            Some(_) => return stop("computes the options of a file"),
        };
        let mut known = serde_json::Map::new();
        for option in options {
            let Property::Value(name, value) = option else {
                return stop("computes the options of a file");
            };
            let value = self.value(value)?;
            if value.kind != Kind::Constant || !names.contains(&&*name) {
                return stop(format!("passes `{name}` to a function of `fs`"));
            }
            known.insert(name, value.constant);
        }
        Ok(known.into())
    }
}
