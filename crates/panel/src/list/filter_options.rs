use cargohold_contracts::{
    Access, BoxFuture, Document, DocumentRef, Field, FieldKind, FilterOption, FilterOptions,
    FilterOptionsArgs, Node, RelationshipField, Req, Result, SanitizedCollection, UploadField,
    Where, field, json,
};
use cargohold_hooks::join_all;

use crate::form_state::is_hidden_or_disabled;

type Found<'a> = Vec<(String, &'a FilterOptions, &'a [String])>;

fn collect<'a>(fields: &'a [Field], prefix: Option<&str>, found: &mut Found<'a>) {
    for field in fields.iter().filter(|field| !is_hidden_or_disabled(field)) {
        let path = match (prefix, field.name()) {
            (Some(prefix), Some(name)) => Some(format!("{prefix}.{name}")),
            (prefix, name) => name.or(prefix).map(str::to_owned),
        };
        if let FieldKind::Relationship(RelationshipField { filter_options, .. })
        | FieldKind::Upload(UploadField { filter_options, .. }) = &field.kind
            && let (Some(options), Some(path)) = (filter_options, &path)
            && let Some(relation) = field.relation_to()
        {
            found.push((path.clone(), options, relation.collections()));
        }
        collect(field.fields(), path.as_deref(), found);
    }
}

pub(crate) async fn resolved(
    options: &FilterOptions,
    args: impl Fn(String) -> FilterOptionsArgs,
    collections: &[String],
) -> Result<indexmap::IndexMap<String, FilterOption>> {
    let filters = collections.iter().map(|slug| {
        let args = args(slug.clone());
        Box::pin(async move {
            let filter = match options {
                FilterOptions::Where(filter) => filter.clone(),
                FilterOptions::Function(function) => match function.call(args).await? {
                    Access::Allow => Where::default(),
                    Access::Deny => field("id").exists(false),
                    Access::Where(filter) => filter,
                },
            };
            Ok((slug.clone(), FilterOption::Where(filter)))
        }) as BoxFuture<'_, Result<(String, FilterOption)>>
    });
    Ok(join_all(filters).await?.into_iter().collect())
}

pub(super) async fn resolve(req: &Req, collection: &SanitizedCollection) -> Result<Node> {
    let mut found = Found::new();
    collect(&collection.fields, None, &mut found);
    let empty = DocumentRef::from(Document::new());
    let options = found.into_iter().map(|(path, options, collections)| {
        let args = |slug: String| FilterOptionsArgs {
            req: req.clone(),
            id: None,
            relation_to: Some(slug),
            data: std::sync::Arc::new(Document::new()),
            sibling_data: empty.clone(),
            block_data: None,
        };
        Box::pin(async move {
            let filters = resolved(options, args, collections).await?;
            Ok((path, json!(filters)))
        }) as BoxFuture<'_, Result<(String, cargohold_contracts::Value)>>
    });
    Ok(Node::map(join_all(options).await?))
}
