use cargohold_contracts::{
    AfterDeleteArgs, BeforeDeleteArgs, Delete, Document, Error, Function, Hook, Update, document,
    field,
};
use tokio::task::JoinSet;

use super::Names;

pub fn delete_children() -> Hook<BeforeDeleteArgs, ()> {
    Function::new(|args: BeforeDeleteArgs| async move {
        let context = &args.req.context;
        context.set("isDeleting", true);
        let Some(names) = Names::of(&args.collection) else {
            return Ok(());
        };
        let slug = args.collection.slug.as_str();
        let key = format!("isDeleting {slug} {}", args.id);
        if context.get(&key).is_some() {
            return Err(Error::internal("This document is being deleted already."));
        }
        context.set(key.as_str(), true);
        let delete = Delete::new(slug)
            .filter(field(names.parent).equals(args.id))
            .override_access(true);
        let req = args.req.clone();
        let mut task = JoinSet::new();
        task.spawn(async move {
            let write = &req.cms.operations.write;
            write.delete(req.clone(), delete).await.map(|_| ())
        });
        let deleted = task.join_next().await;
        context.remove(&key);
        match deleted {
            Some(Err(error)) => Err(Error::internal(error.to_string())),
            Some(Ok(result)) => result,
            None => Ok(()),
        }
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
