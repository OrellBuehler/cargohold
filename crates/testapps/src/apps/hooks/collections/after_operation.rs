use cargohold::{AfterOperationArgs, Collection, Document, HookOperation, OperationResult, text};

pub fn after_operation_collection() -> Collection {
    Collection::new("afterOperation")
        .after_operation(after_operation_after_operation)
        .field(text("title").required())
        .versions(false)
}

fn after_operation_after_operation(args: AfterOperationArgs) -> OperationResult {
    let titled = |mut doc: Document, title: &str| {
        doc.insert("title".into(), title.into());
        doc
    };
    match (args.operation, args.result) {
        (HookOperation::Create, OperationResult::Document(doc)) => {
            OperationResult::Document(titled(doc, "Title created"))
        }
        (HookOperation::Find, OperationResult::Page(mut page)) => {
            if let Some(first) = page.docs.first_mut() {
                first.insert("title".into(), "Title read".into());
            }
            OperationResult::Page(page)
        }
        (HookOperation::FindById, OperationResult::Document(doc)) => {
            OperationResult::Document(titled(doc, "Title read"))
        }
        (HookOperation::Update, OperationResult::Bulk(mut bulk)) => {
            for doc in &mut bulk.docs {
                doc.insert("title".into(), "Title updated".into());
            }
            OperationResult::Bulk(bulk)
        }
        (HookOperation::UpdateById, OperationResult::Document(doc)) => {
            OperationResult::Document(titled(doc, "Title updated"))
        }
        (_, result) => result,
    }
}
