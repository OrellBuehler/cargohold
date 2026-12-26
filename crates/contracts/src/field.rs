use std::{collections::BTreeMap, sync::Arc};

use http::Extensions;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{
    Access, BlockJsx, Component, ConditionArgs, DefaultValueArgs, Document, Editor,
    FieldAccessArgs, FieldHookArgs, FieldHookOutput, FilterOptionsArgs, Function, IntoFunction,
    JsonSchemaArgs, Label, SelectFilterOptionsArgs, SlugifyArgs, Sort, SyncFunction, Toggle,
    ValidateArgs, Validity, Value, Where, macros::model, toggle::toggles,
};

#[derive(Clone, Debug, Serialize)]
#[serde(transparent)]
pub struct Field(Arc<FieldParts>);

#[derive(Clone, Debug, Serialize)]
pub struct FieldParts {
    #[serde(flatten)]
    pub base: FieldBase,
    #[serde(flatten)]
    pub kind: FieldKind,
}

impl Field {
    pub fn new(base: FieldBase, kind: impl Into<FieldKind>) -> Self {
        Self(Arc::new(FieldParts {
            base,
            kind: kind.into(),
        }))
    }

    pub fn name(&self) -> Option<&str> {
        self.0.base.name.as_deref()
    }

    pub fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn affects_data(&self) -> bool {
        self.name().is_some() && !matches!(self.kind, FieldKind::Ui(_))
    }

    pub fn fields(&self) -> &[Self] {
        match &self.kind {
            FieldKind::Array(kind) => &kind.fields,
            FieldKind::Collapsible(kind) => &kind.fields,
            FieldKind::Group(kind) => &kind.fields,
            FieldKind::Row(kind) => &kind.fields,
            FieldKind::Tab(kind) => &kind.fields,
            FieldKind::Tabs(kind) => &kind.tabs,
            _ => &[],
        }
    }

    pub fn fields_mut(&mut self) -> Option<&mut Vec<Self>> {
        match &mut Arc::make_mut(&mut self.0).kind {
            FieldKind::Array(kind) => Some(&mut kind.fields),
            FieldKind::Collapsible(kind) => Some(&mut kind.fields),
            FieldKind::Group(kind) => Some(&mut kind.fields),
            FieldKind::Row(kind) => Some(&mut kind.fields),
            FieldKind::Tab(kind) => Some(&mut kind.fields),
            FieldKind::Tabs(kind) => Some(&mut kind.tabs),
            _ => None,
        }
    }

    pub fn has_many(&self) -> bool {
        match &self.kind {
            FieldKind::Number(kind) => kind.has_many,
            FieldKind::Relationship(kind) => kind.has_many,
            FieldKind::Select(kind) => kind.has_many,
            FieldKind::Text(kind) => kind.has_many,
            FieldKind::Upload(kind) => kind.has_many,
            _ => false,
        }
    }

    pub fn relation_to(&self) -> Option<&Relation> {
        match &self.kind {
            FieldKind::Relationship(kind) => Some(&kind.relation_to),
            FieldKind::Upload(kind) => Some(&kind.relation_to),
            _ => None,
        }
    }
}

impl std::ops::Deref for Field {
    type Target = FieldParts;

    fn deref(&self) -> &FieldParts {
        &self.0
    }
}

impl std::ops::DerefMut for Field {
    fn deref_mut(&mut self) -> &mut FieldParts {
        Arc::make_mut(&mut self.0)
    }
}

impl std::ops::Deref for FieldParts {
    type Target = FieldBase;

    fn deref(&self) -> &FieldBase {
        &self.base
    }
}

impl std::ops::DerefMut for FieldParts {
    fn deref_mut(&mut self) -> &mut FieldBase {
        &mut self.base
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct FieldBase {
        name: Option<String>,
        label: Option<Label>,
        required: bool,
        localized: bool,
        unique: bool,
        index: bool,
        hidden: bool,
        disable_duplicate: bool,
        #[serde(rename = "virtual")]
        virtual_field: Option<Virtual>,
        #[serde(rename = "saveToJWT")]
        save_to_jwt: Option<SaveToJwt>,
        default_value: Option<DefaultValue>,
        #[serde(skip_serializing_if = "FieldAccess::is_empty")]
        access: FieldAccess,
        #[serde(skip_serializing_if = "FieldHooks::is_empty")]
        hooks: FieldHooks,
        validate: async fn(ValidateArgs) -> Validity,
        #[serde(skip_serializing_if = "FieldAdmin::is_default")]
        admin: FieldAdmin,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        #[serde(skip)]
        typed_custom: Extensions,
        #[serde(rename = "jsonSchema", deserialize_with = "crate::data::if_list")]
        json_schema_overrides: Vec<SyncFunction<JsonSchemaArgs, Value>>,
        #[serde(rename = "graphQL")]
        graphql: Option<GraphqlField>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Virtual {
    Unstored(bool),
    Path(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SaveToJwt {
    Enabled(bool),
    As(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphqlField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complexity: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DefaultValue {
    Function(Function<DefaultValueArgs, Option<Value>>),
    Value(Value),
}

impl DefaultValue {
    pub fn function<M>(function: impl IntoFunction<DefaultValueArgs, Option<Value>, M>) -> Self {
        Self::Function(function.into_function())
    }
}

impl<T: Into<Value>> From<T> for DefaultValue {
    fn from(value: T) -> Self {
        Self::Value(value.into())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FieldAccess {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create: Option<Function<FieldAccessArgs, bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<Function<FieldAccessArgs, bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<Function<FieldAccessArgs, bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validate: Option<Function<FieldAccessArgs, bool>>,
}

impl FieldAccess {
    pub fn is_empty(&self) -> bool {
        self.create.is_none()
            && self.read.is_none()
            && self.update.is_none()
            && self.validate.is_none()
    }
}

pub type FieldHook = Function<FieldHookArgs, FieldHookOutput>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FieldHooks {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after_change: Vec<FieldHook>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after_read: Vec<FieldHook>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub before_change: Vec<FieldHook>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub before_duplicate: Vec<FieldHook>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub before_validate: Vec<FieldHook>,
}

impl FieldHooks {
    pub fn is_empty(&self) -> bool {
        self.after_change.is_empty()
            && self.after_read.is_empty()
            && self.before_change.is_empty()
            && self.before_duplicate.is_empty()
            && self.before_validate.is_empty()
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct FieldAdmin {
        condition: fn(ConditionArgs) -> bool,
        description: Option<Label>,
        disabled: Toggle<DisabledIn>,
        hidden: bool,
        position: Option<Position>,
        read_only: Option<bool>,
        class_name: Option<String>,
        style: Option<Document>,
        width: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        #[serde(skip_serializing_if = "FieldComponents::is_default")]
        components: FieldComponents,

        allow_create: Option<bool>,
        allow_edit: Option<bool>,
        appearance: Option<String>,
        auto_complete: Option<String>,
        date: Option<Document>,
        default_columns: Vec<String>,
        disable_row_types: Option<bool>,
        editor_options: Option<Document>,
        editor_props: Option<Document>,
        hide_gutter: bool,
        init_collapsed: Option<bool>,
        is_clearable: Option<bool>,
        is_sortable: Option<bool>,
        language: Option<String>,
        layout: Option<String>,
        max_height: Option<f64>,
        placeholder: Option<Label>,
        rows: Option<f64>,
        rtl: Option<bool>,
        sort_options: Option<Value>,
        step: Option<f64>,
    }
}

impl FieldAdmin {
    pub fn is_default(&self) -> bool {
        serde_json::to_value(self).is_ok_and(|value| value == serde_json::json!({}))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DisabledIn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bulk_edit: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_by: Option<bool>,
}

toggles!(DisabledIn);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Position {
    Main,
    Sidebar,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FieldComponents {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_label: Option<Component>,
    #[serde(
        rename = "afterInput",
        deserialize_with = "crate::data::one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub after_input: Vec<Component>,
    #[serde(
        rename = "beforeInput",
        deserialize_with = "crate::data::one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub before_input: Vec<Component>,
    #[serde(flatten)]
    pub other: BTreeMap<String, Component>,
}

impl FieldComponents {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Relation {
    One(String),
    Many(Vec<String>),
}

impl Default for Relation {
    fn default() -> Self {
        Self::One(String::new())
    }
}

impl Relation {
    pub fn collections(&self) -> &[String] {
        match self {
            Self::One(collection) => std::slice::from_ref(collection),
            Self::Many(collections) => collections,
        }
    }

    pub fn is_polymorphic(&self) -> bool {
        matches!(self, Self::Many(_))
    }
}

impl From<&str> for Relation {
    fn from(collection: &str) -> Self {
        Self::One(collection.into())
    }
}

impl From<String> for Relation {
    fn from(collection: String) -> Self {
        Self::One(collection)
    }
}

impl From<Vec<String>> for Relation {
    fn from(collections: Vec<String>) -> Self {
        Self::Many(collections)
    }
}

impl<const N: usize> From<[&str; N]> for Relation {
    fn from(collections: [&str; N]) -> Self {
        Self::Many(collections.map(str::to_string).into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SelectOption {
    Value(String),
    Labeled { label: Label, value: String },
}

impl SelectOption {
    pub fn value(&self) -> &str {
        match self {
            Self::Value(value) | Self::Labeled { value, .. } => value,
        }
    }
}

impl From<&str> for SelectOption {
    fn from(value: &str) -> Self {
        Self::Value(value.into())
    }
}

impl<L: Into<Label>> From<(&str, L)> for SelectOption {
    fn from((value, label): (&str, L)) -> Self {
        Self::Labeled {
            label: label.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Labels {
    pub plural: Label,
    pub singular: Label,
}

impl Labels {
    pub fn new(singular: impl Into<Label>, plural: impl Into<Label>) -> Self {
        Self {
            plural: plural.into(),
            singular: singular.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DbName {
    Name(String),
    Function(SyncFunction<Option<String>, String>),
}

impl DbName {
    pub fn resolve(&self, table_name: Option<&str>) -> String {
        match self {
            Self::Name(name) => name.clone(),
            Self::Function(function) => function.call(table_name.map(Into::into)),
        }
    }
}

impl From<&str> for DbName {
    fn from(name: &str) -> Self {
        Self::Name(name.into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BlockRef {
    Slug(String),
    Block(Box<Block>),
}

impl From<&str> for BlockRef {
    fn from(slug: &str) -> Self {
        Self::Slug(slug.into())
    }
}

impl From<Block> for BlockRef {
    fn from(block: Block) -> Self {
        Self::Block(Box::new(block))
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Block(slug: String) {
        fields: Vec<Field>,
        labels: Option<Labels>,
        interface_name: Option<String>,
        db_name: Option<DbName>,
        #[serde(rename = "graphQL")]
        graphql: Option<GraphqlBlock>,
        #[serde(rename = "imageURL")]
        image_url: Option<String>,
        image_alt_text: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        admin: Option<BlockAdmin>,
        jsx: Option<BlockJsx>,
    }
}

impl Block {
    pub fn field(mut self, field: impl Into<Field>) -> Self {
        self.fields.push(field.into());
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphqlBlock {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singular_name: Option<String>,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct BlockAdmin {
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        components: IndexMap<String, Component>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        disable_block_name: bool,
        group: Option<Label>,
        images: Option<Document>,
        jsx: Option<Component>,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Timezone {
    Enabled(bool),
    Config(Box<TimezoneConfig>),
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct TimezoneConfig {
        default_timezone: Option<String>,
        #[serde(rename = "override")]
        override_field: fn(Field) -> Field,
        required: bool,
        #[serde(deserialize_with = "crate::data::if_list")]
        supported_timezones: Vec<TimezoneOption>,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimezoneOption {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FilterOptions {
    Function(Function<FilterOptionsArgs, Access>),
    Where(Where),
}

impl FilterOptions {
    pub fn function<M>(function: impl IntoFunction<FilterOptionsArgs, Access, M>) -> Self {
        Self::Function(function.into_function())
    }
}

impl From<Where> for FilterOptions {
    fn from(filter: Where) -> Self {
        Self::Where(filter)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BlocksFilter {
    Slugs(Vec<String>),
    Function(Function<FilterOptionsArgs, Option<Vec<String>>>),
}

#[derive(Clone, Debug)]
pub struct FieldBuilder<K> {
    pub base: FieldBase,
    pub kind: K,
}

impl<K: Default> FieldBuilder<K> {
    fn named(name: impl Into<String>) -> Self {
        Self {
            base: FieldBase::new().name(name),
            kind: K::default(),
        }
    }

    fn unnamed() -> Self {
        Self {
            base: FieldBase::new(),
            kind: K::default(),
        }
    }
}

macro_rules! base_setters {
    (flags: $($flag:ident)+; values: $($value:ident: $value_ty:ty),+;
     access: $($access:ident $access_field:ident)+; hooks: $($hook:ident)+) => {
        impl<K> FieldBuilder<K> {
            $(pub fn $flag(mut self) -> Self {
                self.base.$flag = true;
                self
            })+

            $(pub fn $value(mut self, $value: impl Into<$value_ty>) -> Self {
                self.base = self.base.$value($value);
                self
            })+

            $(pub fn $access<M>(mut self, access: impl IntoFunction<FieldAccessArgs, bool, M>) -> Self {
                self.base.access.$access_field = Some(access.into_function());
                self
            })+

            $(pub fn $hook<M>(mut self, hook: impl IntoFunction<FieldHookArgs, FieldHookOutput, M>) -> Self {
                self.base.hooks.$hook.push(hook.into_function());
                self
            })+

            pub fn validate<M>(mut self, validate: impl IntoFunction<ValidateArgs, Validity, M>) -> Self {
                self.base.validate = Some(validate.into_function());
                self
            }

            pub fn virtual_field(mut self) -> Self {
                self.base.virtual_field = Some(Virtual::Unstored(true));
                self
            }

            pub fn virtual_path(mut self, path: impl Into<String>) -> Self {
                self.base.virtual_field = Some(Virtual::Path(path.into()));
                self
            }

            pub fn save_to_jwt(mut self) -> Self {
                self.base.save_to_jwt = Some(SaveToJwt::Enabled(true));
                self
            }

            pub fn save_to_jwt_as(mut self, name: impl Into<String>) -> Self {
                self.base.save_to_jwt = Some(SaveToJwt::As(name.into()));
                self
            }

            pub fn leave_out_of_jwt(mut self) -> Self {
                self.base.save_to_jwt = Some(SaveToJwt::Enabled(false));
                self
            }

            pub fn json_schema_override(
                mut self,
                change: impl Fn(JsonSchemaArgs) -> Value + Send + Sync + 'static,
            ) -> Self {
                self.base.json_schema_overrides.push(SyncFunction::new(change));
                self
            }

            pub fn without_label(self) -> Self {
                self.label(Label::Hidden)
            }
        }
    };
}

base_setters! {
    flags: required localized unique index hidden disable_duplicate;
    values: label: Label, default_value: DefaultValue, admin: FieldAdmin, custom: Document,
        graphql: GraphqlField;
    access: create_access create read_access read update_access update validate_access validate;
    hooks: after_change after_read before_change before_duplicate before_validate
}

macro_rules! field_kinds {
    ($($variant:ident($kind:ident) $name:literal { $($body:tt)* })+) => {
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[serde(tag = "type")]
        pub enum FieldKind {
            $(#[serde(rename = $name)] $variant($kind),)+
        }

        impl FieldKind {
            pub fn type_name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => $name,)+
                }
            }
        }

        $(
            model! {
                #[derive(Clone, Debug, Serialize, Deserialize)]
                pub struct $kind via FieldBuilder.kind { $($body)* }
            }

            impl From<$kind> for FieldKind {
                fn from(kind: $kind) -> Self {
                    Self::$variant(kind)
                }
            }

            impl From<FieldBuilder<$kind>> for Field {
                fn from(builder: FieldBuilder<$kind>) -> Self {
                    Self::new(builder.base, builder.kind)
                }
            }
        )+
    };
}

field_kinds! {
    Array(ArrayField) "array" {
        fields: Vec<Field>,
        labels: Option<Labels>,
        interface_name: Option<String>,
        db_name: Option<DbName>,
        min_rows: Option<i64>,
        max_rows: Option<i64>,
    }
    Blocks(BlocksField) "blocks" {
        blocks: Vec<BlockRef>,
        filter_options: Option<BlocksFilter>,
        labels: Option<Labels>,
        min_rows: Option<i64>,
        max_rows: Option<i64>,
    }
    Checkbox(CheckboxField) "checkbox" {}
    Code(CodeField) "code" {
        min_length: Option<i64>,
        max_length: Option<i64>,
    }
    Collapsible(CollapsibleField) "collapsible" {
        fields: Vec<Field>,
    }
    Date(DateField) "date" {
        timezone: Option<Timezone>,
    }
    Email(EmailField) "email" {}
    Group(GroupField) "group" {
        fields: Vec<Field>,
        interface_name: Option<String>,
    }
    Join(JoinField) "join" {
        collection: Relation,
        on: String,
        default_limit: Option<i64>,
        default_sort: Option<Sort>,
        has_many: Option<bool>,
        max_depth: Option<i64>,
        orderable: bool,
        #[serde(rename = "where")]
        filter: Option<Where>,
    }
    Json(JsonField) "json" {
        interface_name: Option<String>,
        #[serde(deserialize_with = "crate::data::unless_list")]
        json_schema: Option<JsonSchema>,
    }
    Number(NumberField) "number" {
        has_many: bool,
        min: Option<f64>,
        max: Option<f64>,
        min_rows: Option<i64>,
        max_rows: Option<i64>,
    }
    Point(PointField) "point" {}
    Radio(RadioField) "radio" {
        options: Vec<SelectOption>,
        interface_name: Option<String>,
        db_name: Option<DbName>,
        enum_name: Option<DbName>,
    }
    Relationship(RelationshipField) "relationship" {
        relation_to: Relation,
        filter_options: Option<FilterOptions>,
        has_many: bool,
        max_depth: Option<i64>,
        min_rows: Option<i64>,
        max_rows: Option<i64>,
    }
    RichText(RichTextField) "richText" {
        editor: Option<Editor>,
        max_depth: Option<i64>,
    }
    Row(RowField) "row" {
        fields: Vec<Field>,
    }
    Select(SelectField) "select" {
        options: Vec<SelectOption>,
        filter_options: async fn(SelectFilterOptionsArgs) -> Vec<SelectOption>,
        has_many: bool,
        interface_name: Option<String>,
        db_name: Option<DbName>,
        enum_name: Option<DbName>,
    }
    Slug(SlugField) "slug" {
        slugify: async fn(SlugifyArgs) -> Option<String>,
        use_as_slug: Option<String>,
    }
    Tab(TabField) "tab" {
        id: Option<String>,
        description: Option<Label>,
        fields: Vec<Field>,
        interface_name: Option<String>,
    }
    Tabs(TabsField) "tabs" {
        tabs: Vec<Field>,
    }
    Text(TextField) "text" {
        has_many: bool,
        min_length: Option<i64>,
        max_length: Option<i64>,
        min_rows: Option<i64>,
        max_rows: Option<i64>,
    }
    Textarea(TextareaField) "textarea" {
        min_length: Option<i64>,
        max_length: Option<i64>,
    }
    Ui(UiField) "ui" {}
    Upload(UploadField) "upload" {
        relation_to: Relation,
        display_preview: Option<bool>,
        filter_options: Option<FilterOptions>,
        has_many: bool,
        max_depth: Option<i64>,
        min_rows: Option<i64>,
        max_rows: Option<i64>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonSchema {
    pub file_match: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
    pub uri: String,
}

macro_rules! constructors {
    ($($function:ident -> $kind:ident;)+) => {
        $(pub fn $function(name: impl Into<String>) -> FieldBuilder<$kind> {
            FieldBuilder::named(name)
        })+
    };
}

constructors! {
    array -> ArrayField;
    blocks -> BlocksField;
    checkbox -> CheckboxField;
    code -> CodeField;
    date -> DateField;
    email -> EmailField;
    group -> GroupField;
    json -> JsonField;
    number -> NumberField;
    point -> PointField;
    rich_text -> RichTextField;
    tab -> TabField;
    text -> TextField;
    textarea -> TextareaField;
    ui -> UiField;
}

pub fn radio<O: Into<SelectOption>>(
    name: impl Into<String>,
    options: impl IntoIterator<Item = O>,
) -> FieldBuilder<RadioField> {
    FieldBuilder::<RadioField>::named(name).options(options)
}

pub fn select<O: Into<SelectOption>>(
    name: impl Into<String>,
    options: impl IntoIterator<Item = O>,
) -> FieldBuilder<SelectField> {
    FieldBuilder::<SelectField>::named(name).options(options)
}

pub fn relationship(
    name: impl Into<String>,
    to: impl Into<Relation>,
) -> FieldBuilder<RelationshipField> {
    FieldBuilder::<RelationshipField>::named(name).relation_to(to)
}

pub fn upload(name: impl Into<String>, to: impl Into<Relation>) -> FieldBuilder<UploadField> {
    FieldBuilder::<UploadField>::named(name).relation_to(to)
}

pub fn join(
    name: impl Into<String>,
    collection: impl Into<Relation>,
    on: impl Into<String>,
) -> FieldBuilder<JoinField> {
    FieldBuilder::named(name).collection(collection).on(on)
}

pub fn slug(name: impl Into<String>) -> FieldBuilder<SlugField> {
    FieldBuilder::named(name).index().required().unique()
}

pub fn row() -> FieldBuilder<RowField> {
    FieldBuilder::unnamed()
}

pub fn tabs() -> FieldBuilder<TabsField> {
    FieldBuilder::unnamed()
}

pub fn collapsible(label: impl Into<Label>) -> FieldBuilder<CollapsibleField> {
    FieldBuilder::unnamed().label(label)
}

pub fn unlabeled_collapsible() -> FieldBuilder<CollapsibleField> {
    FieldBuilder::unnamed()
}

pub fn unnamed_group() -> FieldBuilder<GroupField> {
    FieldBuilder::unnamed()
}

pub fn unnamed_tab(label: impl Into<Label>) -> FieldBuilder<TabField> {
    FieldBuilder::unnamed().label(label)
}

macro_rules! push_field {
    ($($kind:ident)+) => {
        $(impl FieldBuilder<$kind> {
            pub fn field(mut self, field: impl Into<Field>) -> Self {
                self.kind.fields.push(field.into());
                self
            }
        })+
    };
}

push_field! { ArrayField CollapsibleField GroupField RowField TabField }

impl FieldBuilder<SlugField> {
    pub fn not_unique(mut self) -> Self {
        self.base.unique = false;
        self
    }

    pub fn optional(mut self) -> Self {
        self.base.required = false;
        self
    }
}

impl FieldBuilder<TabsField> {
    pub fn tab(mut self, tab: impl Into<Field>) -> Self {
        self.kind.tabs.push(tab.into());
        self
    }
}

impl FieldBuilder<BlocksField> {
    pub fn block(mut self, block: impl Into<BlockRef>) -> Self {
        self.kind.blocks.push(block.into());
        self
    }
}
