use std::{
    any::Any,
    collections::{BTreeMap, HashMap},
    fmt,
    sync::Arc,
};

use async_trait::async_trait;
use bytes::Bytes;
use http::HeaderMap;
use serde::{Deserialize, Serialize, Serializer};

use crate::{
    Block, ByteStream, Collection, Component, Database, DatabaseAdapter, Document, DocumentRef,
    EntityConfig, Error, FallbackLocale, Field, FieldError, FieldOperation, FlattenedField,
    Function, Locale, PathSegment, Populate, Req, Response, Result, SanitizedConfig, SchemaPurpose,
    SchemaVariant, User, ValidateArgs, Validity, Value, macros::model,
};

macro_rules! handles {
    ($($name:ident($trait:ident);)+) => {
        $(
            #[derive(Clone)]
            pub struct $name(pub Arc<dyn $trait>);

            impl<T: $trait + 'static> From<T> for $name {
                fn from(implementation: T) -> Self {
                    Self(Arc::new(implementation))
                }
            }

            impl std::ops::Deref for $name {
                type Target = dyn $trait;

                fn deref(&self) -> &Self::Target {
                    &*self.0
                }
            }

            impl fmt::Debug for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str(stringify!($name))
                }
            }

            impl Serialize for $name {
                fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                    serializer.collect_map([("$adapter", self.name())])
                }
            }
        )+
    };
}

handles! {
    Db(DatabaseAdapter);
    Editor(RichTextEditor);
    Email(EmailAdapter);
    Kv(KvAdapter);
    Storage(StorageAdapter);
    Transformer(UploadTransformer);
}

#[async_trait]
pub trait EmailAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn default_from_address(&self) -> &str;
    fn default_from_name(&self) -> &str;
    async fn send(&self, message: EmailMessage) -> Result<Value>;

    async fn verify(&self) -> Result<()> {
        Ok(())
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct EmailMessage {
        from: Option<String>,
        to: Vec<String>,
        cc: Vec<String>,
        bcc: Vec<String>,
        reply_to: Option<String>,
        subject: Option<String>,
        html: Option<String>,
        text: Option<String>,
        headers: BTreeMap<String, String>,
        attachments: Vec<EmailAttachment>,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EmailAttachment {
    pub filename: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
    pub content: Bytes,
}

#[async_trait]
pub trait KvAdapter: Send + Sync {
    fn name(&self) -> &str;

    fn collection(&self) -> Option<Collection> {
        None
    }

    async fn connect(&self, db: Arc<dyn Database>) -> Result<Arc<dyn KvStore>>;
}

#[async_trait]
pub trait KvStore: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Value>>;
    async fn set(&self, key: &str, value: Value) -> Result<()>;
    async fn delete(&self, key: &str) -> Result<()>;
    async fn keys(&self) -> Result<Vec<String>>;
    async fn clear(&self) -> Result<()>;

    async fn has(&self, key: &str) -> Result<bool> {
        Ok(self.get(key).await?.is_some())
    }
}

#[async_trait]
pub trait StorageAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn collections(&self) -> &[String];

    fn storage_key(&self, file: &StoredFile) -> String;
    async fn write(&self, req: &Req, key: &str, content: StoredContent) -> Result<Document>;
    async fn read(&self, req: &Req, key: &str, range: Option<ByteRange>) -> Result<ReadFile>;
    async fn delete(&self, req: &Req, key: &str) -> Result<()>;
    async fn copy(&self, req: &Req, from: &str, to: &str) -> Result<()>;

    async fn rename(&self, req: &Req, from: &str, to: &str) -> Result<()> {
        self.copy(req, from, to).await?;
        self.delete(req, from).await
    }

    async fn upload_instructions(&self, _req: &Req, _upload: UploadRequest) -> Result<Value> {
        Err(Error::not_implemented("client uploads for this storage"))
    }

    fn accepts_segments(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredFile {
    pub object_key: Option<String>,
    pub filename: String,
    pub prefix: Option<String>,
}

pub struct StoredContent {
    pub mime_type: String,
    pub size: u64,
    pub content: ByteStream,
}

pub struct ReadFile {
    pub headers: HeaderMap,
    pub size: u64,
    pub content: ByteStream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UploadRequest {
    pub collection_slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc_prefix: Option<String>,
    pub filename: String,
    pub filesize: u64,
    pub mime_type: String,
}

#[async_trait]
pub trait UploadTransformer: Send + Sync {
    fn name(&self) -> &str;
    fn mime_types(&self) -> &[String];

    async fn transform_file(&self, args: TransformArgs) -> Result<TransformResult> {
        Ok(TransformResult::Continue(args.file))
    }

    async fn transform_variant(&self, _args: TransformArgs) -> Result<Option<TransformedVariant>> {
        Ok(None)
    }

    async fn handle_request(&self, _args: TransformArgs) -> Result<Option<Response>> {
        Ok(None)
    }
}

#[derive(Clone, Debug)]
pub struct TransformArgs {
    pub req: Req,
    pub collection_slug: String,
    pub doc: Arc<Document>,
    pub file: crate::File,
    pub variant_name: Option<String>,
}

#[derive(Clone, Debug)]
pub enum TransformResult {
    Continue(crate::File),
    Complete(crate::File),
}

#[derive(Clone, Debug)]
pub struct TransformedVariant {
    pub file: crate::File,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

pub trait JsonSchemas {
    fn config(&self) -> &SanitizedConfig;

    fn variant(&self) -> SchemaVariant;

    fn purpose(&self) -> Option<SchemaPurpose>;

    fn id_type(&self, collection: &str) -> &'static str;

    fn definitions(&mut self) -> &mut Document;

    fn add_types(&mut self, source: &str);

    fn fields(&mut self, fields: &[FlattenedField]) -> Result<Document>;

    fn name_block(&mut self, block: &Block, schema: Value) -> Result<String>;

    fn name_interface(&mut self, name: &str, schema: &dyn Fn(&str) -> Value) -> Result<String>;

    fn is_same_shape(&self, one: &Value, other: &Value) -> bool;
}

#[async_trait]
pub trait RichTextEditor: Any + Send + Sync {
    fn name(&self) -> &str;
    fn components(&self) -> EditorComponents;

    fn prepare(&self, _: PrepareEditor<'_>) -> Result<Option<Editor>> {
        Ok(None)
    }

    fn node_fields<'a>(
        &'a self,
        _node: &Document,
        _config: &'a SanitizedConfig,
    ) -> Option<&'a [Field]> {
        None
    }

    fn node_relation(&self, _node: &Document) -> Option<NodeRelation> {
        None
    }

    fn node_hooks(&self, _stage: NodeStage) -> Option<&NodeHooks> {
        None
    }

    fn sub_fields(&self) -> Vec<(String, Vec<Field>)> {
        Vec::new()
    }

    fn llm_instructions(&self) -> Option<Editor> {
        None
    }

    fn json_schema(
        &self,
        _schemas: &mut dyn JsonSchemas,
        _field: &Field,
        is_required: bool,
    ) -> Result<Value> {
        let kind = if is_required {
            Value::from("array")
        } else {
            crate::json!(["array", "null"])
        };
        Ok(crate::json!({ "type": kind, "items": { "type": "object" } }))
    }

    fn write_markdown(&self, _value: &Value) -> Result<String> {
        Err(Error::not_implemented("rich text to markdown"))
    }

    fn read_markdown(&self, _markdown: &str) -> Result<Value> {
        Err(Error::not_implemented("markdown to rich text"))
    }

    async fn validate(&self, args: ValidateArgs) -> Result<Validity>;

    async fn before_validate(&self, args: RichTextArgs) -> Result<Option<Value>> {
        Ok(args.value)
    }

    async fn before_change(&self, args: RichTextArgs) -> Result<RichTextChange> {
        Ok(RichTextChange {
            value: args.value,
            errors: Vec::new(),
        })
    }

    async fn after_change(&self, args: RichTextArgs) -> Result<Option<Value>> {
        Ok(args.value)
    }

    async fn after_read(&self, args: RichTextArgs) -> Result<Option<Value>> {
        Ok(args.value)
    }

    async fn populate_graphql(&self, args: RichTextPopulationArgs) -> Result<Value> {
        Ok(args.value)
    }
}

#[derive(Clone, Debug)]
pub struct RichTextPopulationArgs {
    pub value: Value,
    pub req: Req,
    pub field: Field,
    pub parent_is_localized: bool,
    pub sibling_data: Document,
    pub depth: i64,
    pub draft: bool,
}

pub struct PrepareEditor<'a> {
    pub config: &'a SanitizedConfig,
    pub is_root: bool,
    pub parent_is_localized: bool,
    pub finish_fields: &'a dyn Fn(Vec<Field>) -> Result<Vec<Field>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRelation {
    pub collection: String,
    pub max_depth: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeStage {
    BeforeValidate,
    BeforeChange,
    AfterChange,
    AfterRead,
    AfterPopulate,
}

pub type NodeHook = Function<NodeHookArgs, Option<Document>>;
pub type NodeHooks = HashMap<String, Vec<NodeHook>>;

#[derive(Clone, Debug)]
pub struct NodeHookArgs {
    pub node: Document,
    pub req: Req,
    pub operation: Option<FieldOperation>,
    pub path: Vec<PathSegment>,
    pub schema_path: Vec<String>,
    pub original_node: Option<Document>,
    pub previous_node: Option<Document>,
    pub node_with_locales: Option<Document>,
    pub current_depth: i64,
    pub depth: i64,
    pub draft: bool,
    pub find_many: bool,
    pub flatten_locales: bool,
    pub locale: Option<Locale>,
    pub fallback_locale: Option<FallbackLocale>,
    pub populate: Option<Arc<Populate>>,
    pub override_access: bool,
    pub show_hidden_fields: bool,
    pub skip_validation: bool,
    pub trigger_hooks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditorComponents {
    pub cell: Component,
    pub diff: Option<Component>,
    pub field: Component,
}

#[derive(Clone, Debug)]
pub struct RichTextArgs {
    pub value: Option<Value>,
    pub req: Req,
    pub field: Field,
    pub entity: EntityConfig,
    pub operation: Option<FieldOperation>,
    pub path: Vec<PathSegment>,
    pub schema_path: Vec<String>,
    pub index_path: Vec<usize>,
    pub parent_is_localized: bool,
    pub data: Option<Arc<Document>>,
    pub sibling_data: DocumentRef,
    pub original_doc: Option<Arc<Document>>,
    pub previous_value: Option<Value>,
    pub value_with_locales: Option<Value>,
    pub current_depth: i64,
    pub depth: i64,
    pub draft: bool,
    pub duplicate: bool,
    pub find_many: bool,
    pub flatten_locales: bool,
    pub locale: Option<Locale>,
    pub fallback_locale: Option<FallbackLocale>,
    pub populate: Option<Arc<Populate>>,
    pub override_access: bool,
    pub show_hidden_fields: bool,
    pub skip_validation: bool,
    pub trigger_hooks: bool,
    pub field_label_path: String,
}

#[derive(Clone, Debug, Default)]
pub struct RichTextChange {
    pub value: Option<Value>,
    pub errors: Vec<FieldError>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthStrategy {
    pub name: String,
    pub authenticate: Function<AuthStrategyArgs, AuthStrategyResult>,
}

#[derive(Clone, Debug)]
pub struct AuthStrategyArgs {
    pub req: Req,
    pub headers: Arc<HeaderMap>,
    pub can_set_headers: bool,
    pub strategy_name: String,
}

#[derive(Clone, Debug, Default)]
pub struct AuthStrategyResult {
    pub user: Option<User>,
    pub response_headers: Option<HeaderMap>,
}

crate::function::outputs! {
    AuthStrategyResult => AuthStrategyResult: |result| result;
    Option<User> => AuthStrategyResult: |user| AuthStrategyResult { user, response_headers: None };
}
