use cargohold::{
    Document, Value,
    js::{Js, Prop},
    plugins::import_export::{ExportBatchArgs, ImportBatchArgs, ImportedBatchArgs},
};

pub fn export_before_hook(args: ExportBatchArgs) -> Vec<Document> {
    let batch_ref = args.export_doc.prop("batchRef");
    let batch_ref = batch_ref.filter(|batch_ref| batch_ref.is_truthy());
    let mut rows = args.data;
    for row in &mut rows {
        row.shift_remove("secret");
        if let Some(batch_ref) = batch_ref {
            row.insert("batchRef".into(), batch_ref.clone());
        }
    }
    rows
}

pub fn export_after_hook(_: ExportBatchArgs) {}

pub fn import_before_hook(args: ImportBatchArgs) -> Vec<Document> {
    let batch_ref = args.import_doc.prop("batchRef");
    let suffix = match batch_ref.filter(|batch_ref| batch_ref.is_truthy()) {
        Some(batch_ref) => format!("_imported_{}", batch_ref.to_text()),
        None => "_imported".into(),
    };
    let mut docs = args.data;
    for doc in &mut docs {
        if let Some(Value::String(title)) = doc.get_mut("title") {
            title.push_str(&suffix);
        }
    }
    docs
}

pub fn import_after_hook(_: ImportedBatchArgs) {}
