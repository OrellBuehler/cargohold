use std::{borrow::Cow, collections::BTreeSet, error::Error as StdError, fmt};

use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{Document, I18n, Id, Label, Value, json};

pub type Result<T, E = Error> = std::result::Result<T, E>;

type Source = Box<dyn StdError + Send + Sync>;

pub struct Error(Box<ErrorParts>);

#[derive(Debug)]
pub struct ErrorParts {
    pub name: Cow<'static, str>,
    pub message: String,
    pub status: StatusCode,
    pub data: Option<Value>,
    pub field_errors: Option<Vec<FieldError>>,
    pub is_public: bool,
    pub source: Option<Source>,
}

impl std::ops::Deref for Error {
    type Target = ErrorParts;

    fn deref(&self) -> &ErrorParts {
        &self.0
    }
}

impl std::ops::DerefMut for Error {
    fn deref_mut(&mut self) -> &mut ErrorParts {
        &mut self.0
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.message)
    }
}

impl<E: StdError + Send + Sync + 'static> From<E> for Error {
    fn from(error: E) -> Self {
        let mut wrapped = Self::internal(error.to_string());
        wrapped.name = "Error".into();
        wrapped.source = Some(Box::new(error));
        wrapped
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FieldError {
    #[serde(skip_serializing_if = "is_no_data")]
    pub label: Option<Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    pub message: String,
    pub path: String,
    #[serde(rename = "tableName", skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
}

fn is_no_data(label: &Option<Label>) -> bool {
    matches!(label, None | Some(Label::Function(_) | Label::Element(_)))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabaseError {
    pub code: String,
    pub message: String,
    pub constraint: Option<String>,
    pub detail: Option<String>,
    pub table: Option<String>,
}

impl fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl StdError for DatabaseError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity<'a> {
    Collection(&'a str),
    Global(&'a str),
}

impl Error {
    fn named(name: &'static str, message: impl Into<String>, status: StatusCode) -> Self {
        Self(Box::new(ErrorParts {
            name: name.into(),
            message: message.into(),
            status,
            data: None,
            field_errors: None,
            is_public: status != StatusCode::INTERNAL_SERVER_ERROR,
            source: None,
        }))
    }

    pub fn api(message: impl Into<String>, status: StatusCode) -> Self {
        Self::named("APIError", message, status)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::api(message, StatusCode::INTERNAL_SERVER_ERROR)
    }

    pub fn lost_transaction() -> Self {
        Self::internal("Nothing was saved, because an earlier error ended the transaction")
    }

    pub fn database(error: DatabaseError) -> Self {
        let mut wrapped = Self::internal(&error.message);
        wrapped.source = Some(Box::new(error));
        wrapped
    }

    pub fn database_error(&self) -> Option<&DatabaseError> {
        self.source.as_ref()?.downcast_ref()
    }

    pub fn configuration(name: &'static str, message: impl Into<String>) -> Self {
        Self::named(name, message, StatusCode::INTERNAL_SERVER_ERROR)
    }

    pub fn not_implemented(what: &str) -> Self {
        Self::named(
            "NotImplemented",
            format!("{what} is not implemented yet"),
            StatusCode::NOT_IMPLEMENTED,
        )
    }

    pub fn job_cancelled(message: impl Into<String>) -> Self {
        Self::internal(message).with_name("JobCancelledError")
    }

    pub fn with_data(mut self, data: impl Into<Value>) -> Self {
        self.data = Some(data.into());
        self
    }

    pub fn with_name(mut self, name: impl Into<Cow<'static, str>>) -> Self {
        self.name = name.into();
        self
    }

    pub fn public(mut self, is_public: bool) -> Self {
        self.is_public = is_public;
        self
    }

    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }

    pub fn authentication(i18n: &I18n, with_username: bool) -> Self {
        let message = if with_username {
            i18n.t_or(
                "error:usernameOrPasswordIncorrect",
                None,
                "The username or password provided is incorrect.",
            )
        } else {
            i18n.t_or(
                "error:emailOrPasswordIncorrect",
                None,
                "The email or password provided is incorrect.",
            )
        };
        Self::named("AuthenticationError", message, StatusCode::UNAUTHORIZED)
    }

    pub fn file_retrieval(i18n: &I18n, details: Option<&str>) -> Self {
        let mut message = i18n.t_or(
            "error:problemUploadingFile",
            None,
            "There was a problem while retrieving the file.",
        );
        if let Some(details) = details {
            message = format!("{message} {details}");
        }
        Self::named(
            "FileRetrievalError",
            message,
            StatusCode::INTERNAL_SERVER_ERROR,
        )
    }

    pub fn invalid_schema(message: impl Into<String>, results: Value) -> Self {
        Self::named("InvalidSchema", message, StatusCode::INTERNAL_SERVER_ERROR).with_data(results)
    }

    pub fn locked(message: impl Into<String>) -> Self {
        Self::named("Locked", message, StatusCode::LOCKED)
    }

    pub fn query(paths: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let paths: Vec<String> = paths.into_iter().map(Into::into).collect();
        let plural = if paths.len() == 1 { "" } else { "s" };
        Self::named(
            "QueryError",
            format!(
                "The following path{plural} cannot be queried: {}",
                paths.join(", ")
            ),
            StatusCode::BAD_REQUEST,
        )
        .with_data(
            paths
                .into_iter()
                .map(|path| json!({ "path": path }))
                .collect::<Value>(),
        )
    }

    pub fn validation(
        i18n: &I18n,
        entity: Option<Entity<'_>>,
        id: Option<&Id>,
        errors: Vec<FieldError>,
    ) -> Self {
        let summary = i18n.t_or(
            "error:followingFieldsInvalid",
            Some(errors.len() as i64),
            if errors.len() == 1 {
                "The following field is invalid:"
            } else {
                "The following fields are invalid:"
            },
        );
        let locales: BTreeSet<_> = errors
            .iter()
            .filter_map(|error| error.locale.as_ref())
            .collect();
        let fields: Vec<_> = errors
            .iter()
            .map(|error| {
                let field = error.label.as_ref().and_then(|label| label.resolve(i18n));
                let field = field.as_deref().unwrap_or(&error.path);
                match &error.locale {
                    Some(locale) if locales.len() > 1 => format!("[{locale}] {field}"),
                    _ => field.into(),
                }
            })
            .collect();
        let message = format!("{summary} {}", fields.join(", "));
        let mut data = Document::new();
        if let Some(id) = id {
            data.insert("id".into(), id.clone().into());
        }
        match entity {
            Some(Entity::Collection(slug)) => data.insert("collection".into(), slug.into()),
            Some(Entity::Global(slug)) => data.insert("global".into(), slug.into()),
            None => None,
        };
        data.insert("errors".into(), json!(errors));
        let mut error = Self::named("ValidationError", message, StatusCode::BAD_REQUEST);
        error.field_errors = Some(errors);
        error.with_data(data)
    }
}

macro_rules! translated_errors {
    ($($method:ident $name:literal $status:ident $key:literal $default:literal;)+) => {
        impl Error {
            $(pub fn $method(i18n: &I18n) -> Self {
                Self::named($name, i18n.t_or($key, None, $default), StatusCode::$status)
            })+
        }
    };
}

translated_errors! {
    deleting_file "ErrorDeletingFile" INTERNAL_SERVER_ERROR
        "error:deletingFile" "There was an error deleting file.";
    file_upload "FileUploadError" BAD_REQUEST
        "error:problemUploadingFile" "There was a problem while uploading the file.";
    forbidden "Forbidden" FORBIDDEN
        "error:notAllowedToPerformAction" "You are not allowed to perform this action.";
    locked_auth "LockedAuth" UNAUTHORIZED
        "error:userLocked" "This user is locked due to having too many failed login attempts.";
    missing_file "MissingFile" BAD_REQUEST
        "error:noFilesUploaded" "No files were uploaded.";
    not_found "NotFound" NOT_FOUND
        "general:notFound" "Not Found";
    unauthorized "UnauthorizedError" UNAUTHORIZED
        "error:unauthorized" "Unauthorized, you must be logged in to make this request.";
    unverified_email "UnverifiedEmail" FORBIDDEN
        "error:unverifiedEmail" "Please verify your email before logging in.";
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedError {
    pub name: String,
    pub message: String,
    pub status: u16,
    #[serde(default)]
    pub data: Option<Value>,
    pub is_public: bool,
}

impl From<&Error> for SerializedError {
    fn from(error: &Error) -> Self {
        Self {
            name: error.name.to_string(),
            message: error.message.clone(),
            status: error.status.as_u16(),
            data: error.data.clone(),
            is_public: error.is_public,
        }
    }
}

impl From<SerializedError> for Error {
    fn from(error: SerializedError) -> Self {
        Self(Box::new(ErrorParts {
            name: error.name.into(),
            message: error.message,
            status: StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            data: error.data,
            field_errors: None,
            is_public: error.is_public,
            source: None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_match_payload() {
        let i18n = I18n::default();
        let error = Error::query(["a", "b.c"]);
        assert_eq!(
            error.message,
            "The following paths cannot be queried: a, b.c"
        );
        assert_eq!(
            error.data,
            Some(json!([{ "path": "a" }, { "path": "b.c" }]))
        );
        let error = Error::validation(
            &i18n,
            Some(Entity::Collection("posts")),
            None,
            vec![FieldError {
                label: Some("Title".into()),
                locale: None,
                message: "This field is required.".into(),
                path: "title".into(),
                table_name: None,
            }],
        );
        assert_eq!(error.message, "The following field is invalid: Title");
        assert_eq!(
            error.data,
            Some(json!({
                "collection": "posts",
                "errors": [{ "label": "Title", "message": "This field is required.", "path": "title" }],
            }))
        );
        assert!(!Error::from("x".parse::<i32>().unwrap_err()).is_public);
        assert!(Error::forbidden(&i18n).is_public);
    }
}
