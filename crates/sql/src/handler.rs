use std::{fmt, sync::Arc};

use cargohold_contracts::{Error, Field, Operator, Result, Value};

use crate::{schema::ColumnKind, sql::Sql};

#[derive(Clone, Debug)]
pub enum Operand {
    Value(Value),
    Sql(Sql),
}

impl Operand {
    pub fn sql(self) -> Sql {
        match self {
            Self::Sql(sql) => sql,
            Self::Value(value) => Sql::value(&value),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Comparison<'a> {
    pub column: Sql,
    pub value: Operand,
    pub field: &'a Field,
    pub kind: &'a ColumnKind,
    pub locale: Option<&'a str>,
    pub operator: Operator,
    pub original_operator: Operator,
    pub path: &'a str,
}

type Transform = dyn Fn(&Comparison<'_>) -> (Sql, Operand) + Send + Sync;
type Replace = dyn Fn(&Comparison<'_>) -> Sql + Send + Sync;

#[derive(Clone)]
enum Action {
    Transform(Arc<Transform>),
    Replace(Arc<Replace>),
}

#[derive(Clone)]
pub struct OperatorHandler {
    name: String,
    operators: Vec<Operator>,
    field_types: Vec<String>,
    required_extensions: Vec<String>,
    action: Action,
}

impl fmt::Debug for OperatorHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OperatorHandler")
            .field("name", &self.name)
            .field("operators", &self.operators)
            .finish_non_exhaustive()
    }
}

impl OperatorHandler {
    pub fn transform(
        name: impl Into<String>,
        operators: impl Into<Vec<Operator>>,
        transform: impl Fn(&Comparison<'_>) -> (Sql, Operand) + Send + Sync + 'static,
    ) -> Self {
        Self::new(name, operators, Action::Transform(Arc::new(transform)))
    }

    pub fn replace(
        name: impl Into<String>,
        operators: impl Into<Vec<Operator>>,
        replace: impl Fn(&Comparison<'_>) -> Sql + Send + Sync + 'static,
    ) -> Self {
        Self::new(name, operators, Action::Replace(Arc::new(replace)))
    }

    fn new(name: impl Into<String>, operators: impl Into<Vec<Operator>>, action: Action) -> Self {
        Self {
            name: name.into(),
            operators: operators.into(),
            field_types: Vec::new(),
            required_extensions: Vec::new(),
            action,
        }
    }

    pub fn field_types<T: Into<String>>(mut self, types: impl IntoIterator<Item = T>) -> Self {
        self.field_types = types.into_iter().map(Into::into).collect();
        self
    }

    pub fn required_extensions<T: Into<String>>(
        mut self,
        extensions: impl IntoIterator<Item = T>,
    ) -> Self {
        self.required_extensions = extensions.into_iter().map(Into::into).collect();
        self
    }

    fn matches(&self, operator: Operator, field: &Field) -> bool {
        let field_type = field.kind.type_name();
        self.operators.contains(&operator)
            && (self.field_types.is_empty() || self.field_types.iter().any(|own| own == field_type))
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.field_types.is_empty()
            || other.field_types.is_empty()
            || self
                .field_types
                .iter()
                .any(|own| other.field_types.contains(own))
    }
}

pub(crate) fn check_handlers(handlers: &[OperatorHandler]) -> Result<()> {
    let is_replacement = |handler: &&OperatorHandler| matches!(handler.action, Action::Replace(_));
    let mut replacements: Vec<&OperatorHandler> = Vec::new();
    for handler in handlers.iter().filter(is_replacement) {
        for known in replacements.iter().filter(|known| known.overlaps(handler)) {
            let mut operators = handler.operators.iter();
            if let Some(operator) = operators.find(|own| known.operators.contains(own)) {
                return Err(Error::internal(format!(
                    "The operator handlers \"{}\" and \"{}\" both replace the operator \"{operator}\".",
                    known.name, handler.name
                )));
            }
        }
        replacements.push(handler);
    }
    Ok(())
}

pub fn missing_extension<'h>(
    handlers: &'h [OperatorHandler],
    installed: &[String],
) -> Option<(&'h str, &'h str)> {
    handlers.iter().find_map(|handler| {
        let mut required = handler.required_extensions.iter();
        let missing = required.find(|extension| !installed.contains(extension))?;
        Some((handler.name.as_str(), missing.as_str()))
    })
}

pub(crate) fn is_handled(handlers: &[OperatorHandler], operator: Operator, field: &Field) -> bool {
    handlers
        .iter()
        .any(|handler| handler.matches(operator, field))
}

pub(crate) fn handle(handlers: &[OperatorHandler], comparison: &mut Comparison<'_>) -> Option<Sql> {
    let mut replace = None;
    for handler in handlers {
        if !handler.matches(comparison.operator, comparison.field) {
            continue;
        }
        match &handler.action {
            Action::Transform(transform) => {
                (comparison.column, comparison.value) = transform(comparison);
            }
            Action::Replace(own) => replace = Some(own),
        }
    }
    replace.map(|replace| replace(comparison))
}
