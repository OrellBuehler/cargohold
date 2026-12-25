use std::collections::BTreeMap;

use cargohold_contracts::{
    AfterDeleteArgs, BeforeChangeArgs, BeforeDeleteArgs, BeforeOperationArgs, BeforeValidateArgs,
    Delete, Document, Error, Field, Function, Hook, OperationArgs, ReadHookArgs, Result, Select,
    Update, ValidateArgs, Validity, Value, document, field,
};

fn is_set(document: &Document, name: &str) -> bool {
    document.get(name).is_some_and(|value| match value {
        Value::Null => false,
        Value::Array(values) => !values.is_empty(),
        _ => true,
    })
}

fn pending<T>(what: &str) -> Result<T> {
    Err(Error::not_implemented(what))
}

pub(crate) fn add_paths() -> Hook<ReadHookArgs> {
    Function::new(move |args: ReadHookArgs| {
        let is_wanted = ["computeHierarchyPaths", "computeHierarchyPathsViaSelect"]
            .iter()
            .any(|key| args.req.context.get(key) == Some(true.into()));
        if is_wanted {
            return pending("reading the path of a document in a hierarchy");
        }
        Ok(None::<Document>)
    })
}

pub(crate) fn select_paths(names: [String; 2]) -> Hook<BeforeOperationArgs, Option<OperationArgs>> {
    Function::new(move |args: BeforeOperationArgs| {
        let select: Option<&Select> = match &args.args {
            OperationArgs::Find(args) => args.select.as_ref(),
            OperationArgs::FindById(args) => args.select.as_ref(),
            _ => None,
        };
        let json = select.map(|select| cargohold_contracts::json!(select));
        let is_selected = json.is_some_and(|select| {
            names
                .iter()
                .any(|name| select.get(name.as_str()) == Some(&true.into()))
        });
        if is_selected {
            return pending("selecting the path of a document in a hierarchy");
        }
        Ok(None::<OperationArgs>)
    })
}

pub(crate) fn check_parent(parent: String) -> Hook<BeforeChangeArgs> {
    Function::new(move |args: BeforeChangeArgs| {
        let submitted = args.data.get(&parent);
        let stored = args.original_doc.as_ref().and_then(|doc| doc.get(&parent));
        if is_set(&args.data, &parent) && submitted != stored {
            return pending("moving a document in a hierarchy");
        }
        Ok(None::<Document>)
    })
}

pub(crate) fn check_types(parent: String, types: String) -> Hook<BeforeValidateArgs> {
    Function::new(move |args: BeforeValidateArgs| {
        if is_set(&args.data, &parent) || is_set(&args.data, &types) {
            return pending("limiting the collections of a folder");
        }
        Ok(None::<Document>)
    })
}

pub(crate) fn check_item(field: &mut Field) {
    let own = field.validate.take();
    field.validate = Some(Function::new(move |args: ValidateArgs| {
        let own = own.clone();
        async move {
            let is_empty = match &args.value {
                None | Some(Value::Null) => true,
                Some(Value::Array(values)) => values.is_empty(),
                _ => false,
            };
            if !is_empty {
                return pending("limiting the collections of a folder");
            }
            match own {
                Some(own) => own.call(args).await,
                None => Ok(Validity::Valid),
            }
        }
    }));
}

pub(crate) fn delete_children(parent: String) -> Hook<BeforeDeleteArgs, ()> {
    Function::new(move |args: BeforeDeleteArgs| {
        let filter = field(parent.as_str()).equals(args.id);
        async move {
            args.req.context.set("isDeleting", true);
            let delete = Delete::new(args.collection.slug.as_str())
                .filter(filter)
                .override_access(true);
            let write = &args.req.cms.operations.write;
            write.delete(args.req.clone(), delete).await?;
            Ok::<_, Error>(())
        }
    })
}

pub(crate) fn clear_references(names: BTreeMap<String, String>) -> Hook<AfterDeleteArgs> {
    Function::new(move |args: AfterDeleteArgs| {
        let names = names.clone();
        async move {
            let write = &args.req.cms.operations.write;
            for (collection, name) in names {
                let data = document! { name.as_str(): null };
                let filter = field(name.as_str()).equals(args.id.clone());
                let update = Update::new(collection, data)
                    .filter(filter)
                    .override_access(true);
                write.update(args.req.clone(), update).await?;
            }
            Ok::<_, Error>(None::<Document>)
        }
    })
}
