use cargohold_contracts::{
    AfterDeleteArgs, BeforeDeleteArgs, Delete, Document, Error, Function, Hook, Update, document,
    field,
};

use super::Names;

pub fn delete_children() -> Hook<BeforeDeleteArgs, ()> {
    Function::new(|args: BeforeDeleteArgs| async move {
        args.req.context.set("isDeleting", true);
        if let Some(names) = Names::of(&args.collection) {
            let delete = Delete::new(args.collection.slug.as_str())
                .filter(field(names.parent).equals(args.id))
                .override_access(true);
            let write = &args.req.cms.operations.write;
            write.delete(args.req.clone(), delete).await?;
        }
        Ok::<_, Error>(())
    })
}

pub fn clear_references() -> Hook<AfterDeleteArgs> {
    Function::new(|args: AfterDeleteArgs| async move {
        let hierarchy = args.collection.hierarchy.get();
        let related = hierarchy.map(|hierarchy| &hierarchy.related_collections);
        for (collection, related) in related.into_iter().flatten() {
            let name = related.field_name.as_str();
            let update = Update::new(collection.as_str(), document! { name: null })
                .filter(field(name).equals(args.id.clone()))
                .override_access(true);
            let write = &args.req.cms.operations.write;
            write.update(args.req.clone(), update).await?;
        }
        Ok::<_, Error>(None::<Document>)
    })
}
