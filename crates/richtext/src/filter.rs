use cargohold_contracts::{
    Access, BaseFilterArgs, Block, BlockRef, Error, Field, FieldKind, FilterOptions,
    FilterOptionsArgs, Hidden, HiddenArgs, Result,
};

async fn base_filter(args: &FilterOptionsArgs) -> Result<Access> {
    let slug = args.relation_to.as_deref().unwrap_or_default();
    let Some(collection) = args.req.cms.config.collection(slug) else {
        return Ok(Access::Allow);
    };
    let admin = &collection.admin;
    if let Some(Hidden::Function(hidden)) = &admin.hidden {
        let user = args.req.user.clone();
        if hidden.call(HiddenArgs { user }) {
            return Ok(Access::Deny);
        }
    }
    let filter = admin
        .base_filter
        .as_ref()
        .or(admin.base_list_filter.as_ref());
    let Some(filter) = filter else {
        return Ok(Access::Allow);
    };
    let filter = filter.call(BaseFilterArgs {
        req: args.req.clone(),
        limit: 0,
        page: 1,
        sort: Some("id".into()),
    });
    Ok(filter.await?.map_or(Access::Allow, Access::Where))
}

pub(crate) fn with_base_filter(own: Option<FilterOptions>) -> FilterOptions {
    FilterOptions::function(move |args: FilterOptionsArgs| {
        let own = own.clone();
        async move {
            let own = match own {
                Some(FilterOptions::Function(function)) => function.call(args.clone()).await?,
                Some(FilterOptions::Where(filter)) => Access::Where(filter),
                None => Access::Allow,
            };
            if own.is_denied() {
                return Ok(Access::Deny);
            }
            Ok::<_, Error>(match (own, base_filter(&args).await?) {
                (Access::Where(own), Access::Where(base)) => Access::Where(own.and(base)),
                (own, Access::Allow) => own,
                (_, base) => base,
            })
        }
    })
}

pub(crate) fn apply_base_filter(fields: &mut [Field]) {
    for field in fields {
        match &field.kind {
            FieldKind::Relationship(_) => {
                if let FieldKind::Relationship(kind) = &mut field.kind {
                    kind.filter_options = Some(with_base_filter(kind.filter_options.take()));
                }
            }
            FieldKind::Blocks(_) => {
                if let FieldKind::Blocks(kind) = &mut field.kind {
                    for block in &mut kind.blocks {
                        if let BlockRef::Block(block) = block {
                            let block: &mut Block = block;
                            apply_base_filter(&mut block.fields);
                        }
                    }
                }
            }
            _ if !field.fields().is_empty() => {
                if let Some(fields) = field.fields_mut() {
                    apply_base_filter(fields);
                }
            }
            _ => {}
        }
    }
}
