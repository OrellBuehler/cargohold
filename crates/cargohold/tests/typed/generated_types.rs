// Written by `cargohold generate:rust-types`. The next run overwrites changes.
#![allow(dead_code)]

use cargohold::{
    Document, Related, Value,
    serde::{Deserialize, Serialize},
};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct User {
    pub id: i64,
    #[serde(rename = "createdBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<UserCreatedBy>,
    #[serde(rename = "updatedBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<UserUpdatedBy>,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    pub email: String,
    #[serde(rename = "resetPasswordToken")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_password_token: Option<String>,
    #[serde(rename = "resetPasswordExpiration")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_password_expiration: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub salt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(rename = "resetPasswordRequestedAt")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_password_requested_at: Option<String>,
    #[serde(rename = "loginAttempts")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_attempts: Option<f64>,
    #[serde(rename = "lockUntil")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_until: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<Vec<UserSession>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    pub collection: UserCollection,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum UserCreatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum UserUpdatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct UserSession {
    pub id: String,
    #[serde(rename = "createdAt")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
    #[serde(rename = "refreshCount")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_count: Option<f64>,
    #[serde(rename = "refreshedAt")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refreshed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Document>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub enum UserCollection {
    #[serde(rename = "users")]
    Users,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(rename = "2ndPrice")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _2nd_price: Option<f64>,
    #[serde(rename = "isFree")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_free: Option<bool>,
    #[serde(rename = "publishedAt")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anything: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<PostColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sizes: Option<Vec<PostSize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Related<Post>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pictures: Option<Vec<Related<Media>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related: Option<Vec<PostRelatedItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<PostRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<Vec<PostLayoutItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quotes: Option<Vec<PostQuote>>,
    pub seo: PostSeo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<PostDetails>,
    #[serde(rename = "createdBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<PostCreatedBy>,
    #[serde(rename = "updatedBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<PostUpdatedBy>,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub enum PostColor {
    #[serde(rename = "dark-red")]
    DarkRed,
    #[serde(rename = "blue")]
    Blue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub enum PostSize {
    #[serde(rename = "s")]
    S,
    #[serde(rename = "m")]
    M,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PostRelatedItem {
    #[serde(rename = "posts")]
    Posts(Related<Post>),
    #[serde(rename = "media")]
    Media(Related<Media>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PostRow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<Vec<PostRowCell>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PostRowCell {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "blockType")]
pub enum PostLayoutItem {
    #[serde(rename = "quote")]
    Quote(Quote),
    #[serde(rename = "two-pictures")]
    TwoPictures(TwoPictures),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "blockType")]
pub enum PostQuote {
    #[serde(rename = "quote")]
    Quote(Quote),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PostSeo {
    #[serde(rename = "metaTitle")]
    pub meta_title: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PostDetails {
    #[serde(rename = "isLong")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_long: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PostCreatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PostUpdatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct Media {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posts: Option<MediaPosts>,
    #[serde(rename = "createdBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<MediaCreatedBy>,
    #[serde(rename = "updatedBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<MediaUpdatedBy>,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(rename = "thumbnailURL")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(rename = "mimeType")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filesize: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _stored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _transforms: Option<UploadTransforms>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<MediaOriginal>,
    #[serde(rename = "focalX")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focal_x: Option<f64>,
    #[serde(rename = "focalY")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focal_y: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct MediaPosts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docs: Option<Vec<Related<Post>>>,
    #[serde(rename = "hasNextPage")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_next_page: Option<bool>,
    #[serde(rename = "totalDocs")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_docs: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum MediaCreatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum MediaUpdatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct MediaOriginal {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(rename = "mimeType")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filesize: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(rename = "_objectKey")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _object_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _stored: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PayloadKv {
    pub id: i64,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PayloadLockedDocument {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<PayloadLockedDocumentDocument>,
    #[serde(rename = "globalSlug")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_slug: Option<String>,
    pub user: PayloadLockedDocumentUser,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PayloadLockedDocumentDocument {
    #[serde(rename = "users")]
    Users(Related<User>),
    #[serde(rename = "posts")]
    Posts(Related<Post>),
    #[serde(rename = "media")]
    Media(Related<Media>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PayloadLockedDocumentUser {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PayloadPreference {
    pub id: i64,
    pub user: PayloadPreferenceUser,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PayloadPreferenceUser {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PayloadMigration {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<f64>,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct PayloadLlmInstruction {
    pub id: String,
    #[serde(rename = "entitySlug")]
    pub entity_slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "entityType")]
    pub entity_type: PayloadLlmInstructionEntityType,
    #[serde(rename = "additionalInstructions")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_instructions: Option<String>,
    #[serde(rename = "systemInstructions")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_instructions: Option<String>,
    #[serde(rename = "createdBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<PayloadLlmInstructionCreatedBy>,
    #[serde(rename = "updatedBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<PayloadLlmInstructionUpdatedBy>,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub enum PayloadLlmInstructionEntityType {
    #[serde(rename = "collection")]
    Collection,
    #[serde(rename = "global")]
    Global,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PayloadLlmInstructionCreatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum PayloadLlmInstructionUpdatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct Header {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<HeaderLink>>,
    #[serde(rename = "createdBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<HeaderCreatedBy>,
    #[serde(rename = "updatedBy")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<HeaderUpdatedBy>,
    #[serde(rename = "updatedAt")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(rename = "createdAt")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct HeaderLink {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum HeaderCreatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde", tag = "relationTo", content = "value")]
pub enum HeaderUpdatedBy {
    #[serde(rename = "users")]
    Users(Related<User>),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct Quote {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "blockName")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "cargohold::serde")]
pub struct TwoPictures {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<Related<Media>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "blockName")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_name: Option<String>,
}

pub type UploadTransforms = Document;
