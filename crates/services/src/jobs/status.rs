use cargohold_contracts::{Document, DocumentExt, Value};

pub fn read_job(job: &mut Document) {
    if job.get("input").is_none_or(Value::is_null) {
        job.insert("input".into(), Document::new().into());
    }
    let status = task_status(job);
    job.insert("taskStatus".into(), status);
}

pub(super) fn is_complete(status: &Document) -> bool {
    status.get("complete") == Some(&Value::Bool(true))
}

fn object<'a>(parent: &'a mut Document, name: &str) -> Option<&'a mut Document> {
    parent
        .entry(name)
        .or_insert_with(|| Document::new().into())
        .as_object_mut()
}

fn task_status(job: &Document) -> Value {
    let mut tasks = Document::new();
    let log = job.get("log").and_then(Value::as_array);
    for entry in log.into_iter().flatten().filter_map(Value::as_object) {
        let text = |name| entry.text(name).unwrap_or_default();
        let is_complete = text("state") == "succeeded";
        let status = object(&mut tasks, text("taskSlug"));
        let Some(status) = status.and_then(|ids| object(ids, text("taskID"))) else {
            continue;
        };
        let tried = status.get("totalTried").and_then(Value::as_i64);
        if tried.is_none() || is_complete {
            status.insert("complete".into(), is_complete.into());
            for name in ["input", "output", "taskSlug"] {
                match entry.get(name) {
                    Some(value) => status.insert(name.into(), value.clone()),
                    None => status.shift_remove(name),
                };
            }
        }
        status.insert("totalTried".into(), (tried.unwrap_or(0) + 1).into());
    }
    tasks.into()
}
