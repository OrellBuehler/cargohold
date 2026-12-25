mod args;
mod auth;
mod collection;
mod global;
mod related;

use std::sync::{Arc, PoisonError};

use cargohold_contracts::{
    Document, Field, FieldKind, GraphqlOperation, GraphqlOperationArgs, Page, Permission, Relation,
    Req, Result, RichTextPopulationArgs, SanitizedCollection, SanitizedGlobal, Select, Value,
    document,
};
use http::HeaderValue;
use serde::Serialize;

use crate::{
    error,
    execute::{Execution, Group, Scope, Source},
    schema::format_name,
};
use args::Args;

#[derive(Clone, Debug)]
pub enum Resolver {
    Introspection,
    Property(String),
    Permission(String),
    Group(String),
    Relationship(Arc<Relationship>),
    Join(Arc<Join>),
    RichText(Arc<RichText>),
    Access,
    Collection(Arc<SanitizedCollection>, CollectionOperation),
    Global(Arc<SanitizedGlobal>, GlobalOperation),
    Custom(Arc<GraphqlOperation>),
}

#[derive(Debug)]
pub struct Relationship {
    pub name: String,
    pub relation_to: Relation,
    pub has_many: bool,
}

#[derive(Debug)]
pub struct Join {
    pub name: String,
    pub collection: Relation,
    pub on: String,
    pub is_polymorphic: bool,
    pub parent_collection: Option<String>,
}

#[derive(Debug)]
pub struct RichText {
    pub field: Field,
    pub parent_is_localized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionOperation {
    Count,
    Create,
    Delete,
    DocAccess,
    Duplicate,
    Find,
    FindById,
    FindVersionById,
    FindVersions,
    ForgotPassword,
    Initialized,
    Login,
    Logout,
    Me,
    RefreshToken,
    RenameFile,
    ResetPassword,
    RestoreVersion,
    Unlock,
    Update,
    Validate,
    VerifyEmail,
}

impl CollectionOperation {
    fn changes_draft(self) -> bool {
        matches!(
            self,
            Self::Delete | Self::Find | Self::FindById | Self::FindVersions | Self::Update
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalOperation {
    DocAccess,
    Find,
    FindVersionById,
    FindVersions,
    RestoreVersion,
    Update,
    Validate,
}

type Resolved = (Option<Scope>, Value);

fn to_value(value: &impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

fn page(page: Page) -> Result<Value> {
    let mut value = to_value(&page.info)?;
    value["docs"] = page.docs.into_iter().map(Value::Object).collect();
    Ok(value)
}

fn by_formatted_name<T: Serialize + Default>(
    results: &indexmap::IndexMap<String, T>,
    slugs: impl Iterator<Item = impl AsRef<str>>,
) -> Result<Document> {
    slugs
        .map(|slug| {
            let slug = slug.as_ref();
            let result = match results.get(slug) {
                Some(result) => to_value(result)?,
                None => Document::new().into(),
            };
            Ok((format_name(slug), result))
        })
        .collect()
}

impl<'d> Execution<'d> {
    pub async fn resolve(
        &self,
        scope: &Scope,
        group: &Group<'d>,
        args: &Document,
        source: Source<'_>,
    ) -> error::Result<Resolved> {
        let args = Args(args);
        let req = &scope.req;
        Ok(match &group.field.resolver {
            Resolver::Introspection => (None, Value::Null),
            Resolver::Property(name) | Resolver::Permission(name) | Resolver::Group(name) => {
                (None, source.get(name).clone())
            }
            Resolver::Relationship(field) => {
                let select = scope.selects.then(|| self.select_related(group)).flatten();
                let value = source.get(&field.name);
                (
                    None,
                    related::load(scope, field, args, select, value).await?,
                )
            }
            Resolver::Join(field) => {
                let select = scope.selects.then(|| self.select_related(group)).flatten();
                (
                    None,
                    related::join(scope, field, args, select, source.id()).await?,
                )
            }
            Resolver::RichText(field) => (None, rich_text(scope, field, args, source).await?),
            Resolver::Access => (None, access(req).await?),
            Resolver::Collection(collection, operation) => {
                let scope = self.scope(req, args, operation.changes_draft());
                let is_list = matches!(
                    operation,
                    CollectionOperation::Find | CollectionOperation::FindVersions
                );
                let select = || self.root_select(group, args, is_list);
                let value = self
                    .collection(&scope.req, collection, *operation, args, select)
                    .await?;
                (Some(scope), value)
            }
            Resolver::Global(global, operation) => {
                let scope = self.scope(req, args, false);
                let is_list = *operation == GlobalOperation::FindVersions;
                let select = || self.root_select(group, args, is_list);
                let value = global::run(&scope.req, global, *operation, args, select).await?;
                (Some(scope), value)
            }
            Resolver::Custom(operation) => {
                let args = GraphqlOperationArgs {
                    args: args.0.clone(),
                    req: req.clone(),
                };
                let value = match &operation.resolve {
                    Some(resolve) => resolve.call(args).await?,
                    None => Value::Null,
                };
                (None, value)
            }
        })
    }

    fn root_select(&self, group: &Group<'d>, args: Args<'_>, is_list: bool) -> Option<Select> {
        if args.flag("select") != Some(true) {
            return None;
        }
        let select = self.select(group);
        if is_list {
            select.child("docs")
        } else {
            Some(select)
        }
    }

    fn scope(&self, req: &Req, args: Args<'_>, changes_draft: bool) -> Scope {
        let mut scope = Scope {
            req: args.localized(req),
            draft: false,
            selects: args.flag("select") == Some(true),
        };
        let given = req.query.get("draft").and_then(Value::as_str);
        let mut draft = given.map(ToOwned::to_owned);
        if changes_draft {
            let is_off = args.flag("draft").unwrap_or(given == Some("false"));
            if is_off {
                draft = Some("false".into());
            } else if given == Some("true") {
                draft = Some("true".into());
            }
        }
        scope.draft = draft.as_deref().is_some_and(|draft| !draft.is_empty());
        if draft.as_deref() != given {
            let mut query = Document::clone(&req.query);
            query.insert("draft".into(), draft.into());
            scope.req = scope.req.with(|parts| parts.query = Arc::new(query));
        }
        scope
    }

    fn set_cookie(&self, cookie: HeaderValue) {
        *self.cookie.lock().unwrap_or_else(PoisonError::into_inner) = Some(cookie);
    }
}

async fn rich_text(
    scope: &Scope,
    field: &RichText,
    args: Args<'_>,
    source: Source<'_>,
) -> Result<Value> {
    let name = field.field.name().unwrap_or_default();
    let value = source.get(name).clone();
    let FieldKind::RichText(text) = &field.field.kind else {
        return Ok(value);
    };
    let Some(editor) = &text.editor else {
        return Ok(value);
    };
    let depth = args.number("depth");
    let depth = depth.unwrap_or(scope.req.cms.config.default_depth);
    let population = RichTextPopulationArgs {
        value,
        req: scope.req.clone(),
        field: field.field.clone(),
        parent_is_localized: field.parent_is_localized,
        sibling_data: source.value.as_object().cloned().unwrap_or_default(),
        depth: text
            .max_depth
            .map_or(depth, |max_depth| max_depth.min(depth)),
        draft: args.is_on("draft"),
    };
    editor.populate_graphql(population).await
}

async fn access(req: &Req) -> Result<Value> {
    let auth = &req.cms.operations.auth;
    let permissions = auth.permissions(req.clone(), Permission::new()).await?;
    let config = &req.cms.config;
    let slugs = config.collections.iter().map(|collection| &collection.slug);
    let collections = by_formatted_name(&permissions.collections, slugs)?;
    let slugs = config.globals.iter().map(|global| &global.slug);
    let globals = by_formatted_name(&permissions.globals, slugs)?;
    let mut access = document! { "canAccessAdmin": permissions.can_access_admin };
    access.extend(collections);
    access.extend(globals);
    Ok(access.into())
}
