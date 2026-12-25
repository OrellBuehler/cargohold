use std::sync::Arc;

use async_trait::async_trait;
use http::Method;
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, Error as _},
};

use crate::{
    Component, ComponentConfig, Concurrency, Cors, Database, DatabaseAdapter, Db, Document, Editor,
    EditorComponents, Email, EmailAdapter, EmailMessage, Error, Field, FieldBase, FieldKind,
    Function, IntoFunction, Kv, KvAdapter, KvStore, Label, LocaleConfig, LogLevel, Origins,
    ReadFile, Req, Result, Retries, RichTextEditor, SanitizedConfig, Storage, StorageAdapter,
    StoredContent, StoredFile, SyncFunction, Toggle, Transformer, UploadTransformer, ValidateArgs,
    Validity, Value, db::IdType, json, services::ByteRange,
};

fn read<'de, T: DeserializeOwned, D: Deserializer<'de>>(value: Value) -> Result<T, D::Error> {
    serde_json::from_value(value).map_err(D::Error::custom)
}

fn expect_function<'de, D: Deserializer<'de>>(deserializer: D) -> Result<(), D::Error> {
    let value = Value::deserialize(deserializer)?;
    match value.get("$function") {
        Some(_) => Ok(()),
        None => Err(D::Error::custom("expected a function")),
    }
}

fn missing_function<A: 'static, R: Send + 'static>() -> Function<A, R> {
    (|_: A| Err::<Missing<R>, _>(Error::not_implemented("this function of the app")))
        .into_function()
}

impl<'de, A: 'static, R: Send + 'static> Deserialize<'de> for Function<A, R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        expect_function(deserializer)?;
        Ok(missing_function())
    }
}

pub(crate) fn handler<'de, A: 'static, R: Send + 'static, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Function<A, R>>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Null => None,
        _ => Some(missing_function()),
    })
}

impl<'de> Deserialize<'de> for Concurrency {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let is_set = |key, default| value.get(key).and_then(Value::as_bool).unwrap_or(default);
        Ok(Self {
            exclusive: is_set("exclusive", true),
            supersedes: is_set("supersedes", false),
            key: match value.get("key") {
                Some(key) => read::<_, D>(key.clone())?,
                None => read::<_, D>(value)?,
            },
        })
    }
}

struct Missing<R>(R);

impl<R> crate::IntoOutput<R> for Missing<R> {
    fn into_output(self) -> Result<R> {
        Ok(self.0)
    }
}

impl<'de, A: 'static, R: 'static> Deserialize<'de> for SyncFunction<A, R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        expect_function(deserializer)?;
        Ok(Self::new(|_| {
            panic!("a function that was read from data has no code")
        }))
    }
}

impl<'de, T: Default + DeserializeOwned> Deserialize<'de> for Toggle<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::Null => Self::Unset,
            Value::Bool(is_enabled) => is_enabled.into(),
            value => Self::Enabled(read::<_, D>(value)?),
        })
    }
}

impl<'de> Deserialize<'de> for Component {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::Null | Value::Bool(_) => Self::Disabled,
            Value::String(path) => Self::Path(path),
            value => Self::WithProps(Box::new(read::<ComponentConfig, D>(value)?)),
        })
    }
}

impl<'de> Deserialize<'de> for Origins {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::String(origin) if origin == "*" => Self::All,
            Value::String(origin) => Self::List(vec![origin]),
            value => Self::List(read::<_, D>(value)?),
        })
    }
}

impl<'de> Deserialize<'de> for Cors {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(deserializer)?;
        let headers = value.get_mut("headers").map(Value::take);
        let origins = match &mut value {
            Value::Object(cors) => cors.shift_remove("origins").unwrap_or(json!([])),
            _ => value,
        };
        Ok(Self {
            origins: read::<_, D>(origins)?,
            headers: headers.map(read::<_, D>).transpose()?.unwrap_or_default(),
        })
    }
}

impl<'de> Deserialize<'de> for LogLevel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(match value.as_str() {
            None => Self::Off,
            Some("trace") => Self::Trace,
            Some("debug") => Self::Debug,
            Some("info") => Self::Info,
            Some("warn") => Self::Warn,
            Some("error") => Self::Error,
            Some("fatal") => Self::Fatal,
            Some(level) => return Err(D::Error::custom(format!("unknown log level {level}"))),
        })
    }
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut data = Document::deserialize(deserializer)?;
        if !data.contains_key("type") {
            data.insert("type".into(), "tab".into());
        }
        let name = data.get("name").cloned().unwrap_or_default();
        let value = Value::Object(data);
        let base: FieldBase = read::<_, D>(value.clone())
            .map_err(|error| D::Error::custom(format!("field {name}: {error}")))?;
        let kind: FieldKind = read::<_, D>(value)
            .map_err(|error| D::Error::custom(format!("field {name}: {error}")))?;
        Ok(Self::new(base, kind))
    }
}

impl<'de> Deserialize<'de> for LocaleConfig {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut data = match Value::deserialize(deserializer)? {
            Value::String(code) => return Ok(Self::from(code.as_str())),
            value => read::<Document, D>(value)?,
        };
        let code = data.shift_remove("code").unwrap_or_default();
        let label = data.shift_remove("label").unwrap_or_else(|| code.clone());
        let fallback_locale = match data.shift_remove("fallbackLocale") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::String(locale)) => vec![locale],
            Some(locales) => read::<_, D>(locales)?,
        };
        Ok(Self {
            fallback_locale,
            rtl: data.get("rtl") == Some(&Value::Bool(true)),
            ..Self::new(read::<String, D>(code)?, read::<Label, D>(label)?)
        })
    }
}

impl<'de> Deserialize<'de> for Label {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::Bool(_) => Self::Hidden,
            Value::String(text) => Self::Text(text),
            value if value.get("$function").is_some() => Self::Function(read::<_, D>(value)?),
            value => Self::Languages(read::<_, D>(value)?),
        })
    }
}

impl<'de> Deserialize<'de> for Retries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut data = match Value::deserialize(deserializer)? {
            Value::Number(attempts) => {
                return Ok(Self::new().attempts(attempts.as_i64().unwrap_or(0)));
            }
            value => read::<Document, D>(value)?,
        };
        let mut take = |key| data.shift_remove(key).unwrap_or_default();
        Ok(Self {
            attempts: read::<_, D>(take("attempts"))?,
            backoff: read::<_, D>(take("backoff"))?,
            should_restore: read::<_, D>(take("shouldRestore"))?,
        })
    }
}

pub(crate) fn one_or_many<'de, T: DeserializeOwned, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => read::<_, D>(items.into()),
        item => Ok(vec![read::<_, D>(item)?]),
    }
}

pub(crate) fn if_list<'de, T: DeserializeOwned, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Array(items) => read::<_, D>(items.into()),
        _ => Ok(Vec::new()),
    }
}

pub(crate) fn unless_list<'de, T: DeserializeOwned, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null | Value::Array(_) => Ok(None),
        value => read::<_, D>(value).map(Some),
    }
}

pub(crate) fn unless_false<'de, T: DeserializeOwned, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null | Value::Bool(false) => Ok(None),
        value => read::<_, D>(value).map(Some),
    }
}

pub(crate) fn method<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Method, D::Error> {
    let method = String::deserialize(deserializer)?;
    method.to_uppercase().parse().map_err(D::Error::custom)
}

#[derive(Debug)]
struct Unported {
    name: String,
    allow_id_on_create: bool,
    default_id_type: IdType,
}

macro_rules! read_adapters {
    ($($name:ident)+) => {
        $(impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = Value::deserialize(deserializer)?;
                let name = ["$adapter", "name", "slug"]
                    .iter()
                    .find_map(|key| value.get(key)?.as_str())
                    .unwrap_or("lexical");
                let default_id_type = match value.get("defaultIDType") {
                    Some(Value::String(kind)) if kind == "text" => IdType::Text,
                    _ => IdType::Number,
                };
                Ok(Unported {
                    name: name.into(),
                    allow_id_on_create: value.get("allowIDOnCreate") == Some(&Value::Bool(true)),
                    default_id_type,
                }
                .into())
            }
        })+
    };
}

read_adapters! { Db Editor Email Kv Storage Transformer }

fn missing(name: &str) -> Error {
    Error::not_implemented(&format!("the adapter {name}"))
}

#[async_trait]
impl DatabaseAdapter for Unported {
    fn name(&self) -> &str {
        &self.name
    }

    fn default_id_type(&self) -> IdType {
        self.default_id_type
    }

    fn allow_id_on_create(&self) -> bool {
        self.allow_id_on_create
    }

    async fn connect(&self, _: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        Err(missing(&self.name))
    }
}

#[async_trait]
impl RichTextEditor for Unported {
    fn name(&self) -> &str {
        &self.name
    }

    fn components(&self) -> EditorComponents {
        EditorComponents {
            cell: Component::Disabled,
            diff: None,
            field: Component::Disabled,
        }
    }

    async fn validate(&self, _: ValidateArgs) -> Result<Validity> {
        Err(missing(&self.name))
    }
}

#[async_trait]
impl EmailAdapter for Unported {
    fn name(&self) -> &str {
        &self.name
    }

    fn default_from_address(&self) -> &str {
        ""
    }

    fn default_from_name(&self) -> &str {
        ""
    }

    async fn send(&self, _: EmailMessage) -> Result<Value> {
        Err(missing(&self.name))
    }
}

#[async_trait]
impl KvAdapter for Unported {
    fn name(&self) -> &str {
        &self.name
    }

    async fn connect(&self, _: Arc<dyn Database>) -> Result<Arc<dyn KvStore>> {
        Err(missing(&self.name))
    }
}

#[async_trait]
impl StorageAdapter for Unported {
    fn name(&self) -> &str {
        &self.name
    }

    fn collections(&self) -> &[String] {
        &[]
    }

    fn storage_key(&self, file: &StoredFile) -> String {
        file.filename.clone()
    }

    async fn write(&self, _: &Req, _: &str, _: StoredContent) -> Result<Document> {
        Err(missing(&self.name))
    }

    async fn read(&self, _: &Req, _: &str, _: Option<ByteRange>) -> Result<ReadFile> {
        Err(missing(&self.name))
    }

    async fn delete(&self, _: &Req, _: &str) -> Result<()> {
        Err(missing(&self.name))
    }

    async fn copy(&self, _: &Req, _: &str, _: &str) -> Result<()> {
        Err(missing(&self.name))
    }
}

impl UploadTransformer for Unported {
    fn name(&self) -> &str {
        &self.name
    }

    fn mime_types(&self) -> &[String] {
        &[]
    }
}
