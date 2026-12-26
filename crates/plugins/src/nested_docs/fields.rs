use cargohold_contracts::{
    Access, ArrayField, Error, FieldAdmin, FieldBuilder, FilterOptions, FilterOptionsArgs, Find,
    Id, Position, RelationshipField, Select, Value, array, field, relationship, row, text,
};
use cargohold_local_api::LocalApi;

use super::parents::id_of;

pub fn breadcrumbs_field(name: &str, relation_to: &str) -> FieldBuilder<ArrayField> {
    let half = || FieldAdmin::new().width("50%");
    array(name)
        .admin(FieldAdmin::new().read_only(true))
        .localized()
        .field(
            relationship("doc", relation_to)
                .admin(FieldAdmin::new().disabled(true))
                .max_depth(0),
        )
        .field(
            row()
                .field(text("url").admin(half()).label("URL"))
                .field(text("label").admin(half())),
        )
}

pub fn parent_field(name: &str, relation_to: &str) -> FieldBuilder<RelationshipField> {
    relationship(name, relation_to)
        .admin(FieldAdmin::new().position(Position::Sidebar))
        .max_depth(1)
}

pub(super) fn parent_filter(parent_field: &str) -> FilterOptions {
    let parent_field = parent_field.to_owned();
    FilterOptions::function(move |args: FilterOptionsArgs| {
        let parent_field = parent_field.clone();
        async move { without_descendants(args, &parent_field).await }
    })
}

fn ids(docs: &[cargohold_contracts::Document]) -> Vec<Id> {
    docs.iter().filter_map(|doc| id_of(doc.get("id"))).collect()
}

fn list(ids: &[Id]) -> Value {
    ids.iter().cloned().map(Value::from).collect()
}

async fn without_descendants(args: FilterOptionsArgs, parent_field: &str) -> Result<Access, Error> {
    let Some(id) = args.id else {
        return Ok(Access::Allow);
    };
    let find = || {
        Find::new(args.relation_to.clone().unwrap_or_default())
            .depth(0)
            .limit(0)
            .pagination(false)
            .select(Select::include(["id"]))
            .req(&args.req)
    };
    let mut excluded = vec![id.clone()];
    let mut parents = vec![id.clone()];
    while !parents.is_empty() {
        let children = field("id")
            .not_in(list(&excluded))
            .and(field(parent_field).is_in(list(&parents)));
        let children = find().filter(children).override_access(true);
        parents = ids(&args.req.cms.find(children).await?.docs);
        excluded.extend(parents.iter().cloned());
    }
    let mut hidden = vec![id];
    if excluded.len() > 1 {
        let readable = find()
            .filter(field("id").is_in(list(&excluded[1..])))
            .disable_errors(true);
        hidden.extend(ids(&args.req.cms.find(readable).await?.docs));
    }
    if let Some(selected) = id_of(args.sibling_data.get(parent_field))
        && excluded.contains(&selected)
    {
        hidden.push(selected);
    }
    Ok(field("id").not_in(list(&hidden)).into())
}
