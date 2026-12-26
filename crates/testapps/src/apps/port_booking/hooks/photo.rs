use cargohold::{
    AfterOperationArgs, BeforeOperationArgs, Document, EmailMessage, Error, File, HookOperation,
    OperationArgs, OperationResult, Result, Value,
    http::StatusCode,
    js::{
        Assign, AssignShared, ChangeFile, Js, OperationParts, Prop, ResultParts, bytes_of,
        join_lists, list_of, pattern,
    },
    json,
};

pub fn name_photo(mut args: BeforeOperationArgs) -> Option<OperationArgs> {
    if args.operation != HookOperation::Create && args.operation != HookOperation::Update
        || args.req.file.is_none()
    {
        return Some(args.args);
    }
    let original = args
        .req
        .file
        .as_ref()
        .map(|file| file.name.as_str())
        .map(str::to_string);
    let extension = original.split(".").at(-1);
    let base = original.slice(0, original.last_index_of(".")).lower_case();
    args.change_file(|file| {
        file.name = format!(
            "{}.{}",
            base.replaced(pattern!("[^a-z0-9]+", "g"), "-").to_text(),
            extension.to_text()
        )
    });
    args.req.context.assign("originalName", &original);
    Some(args.args)
}

pub fn describe_photo(mut args: BeforeOperationArgs) -> Option<OperationArgs> {
    if args.operation == HookOperation::Create {
        let data = Document::new()
            .with("alt", args.req.file.as_ref().map(|file| file.name.as_str()))
            .with_all(args.args.data_ref())
            .with("originalName", args.req.context.get("originalName"));
        return Some(args.args.with_data_of(data));
    }
    if args.operation == HookOperation::UpdateById || args.operation == HookOperation::Update {
        let value = join_lists([
            args.args.data_ref().prop("changes").defined_or(json!([])),
            Some(json!([Some(Value::from(
                Document::new()
                    .with("by", args.req.user.prop("name"))
                    .with("size", args.req.file.as_ref().map(|file| file.size))
            ))])),
        ]);
        args.args.data_mut().assign("changes", value);
        if args.args.data_ref().prop("alt").is("") {
            args.args.data_mut().assign_at(&["alt"], None::<Value>);
        }
    }
    Some(args.args)
}

pub fn write_note(mut args: BeforeOperationArgs) -> Option<OperationArgs> {
    if args.operation != HookOperation::Create || !args.args.data_ref().prop("note").is_truthy() {
        return Some(args.args);
    }
    let data = bytes_of(
        format!("Note: {}", args.args.data_ref().prop("note").to_text()),
        "utf8",
    );
    args.set_file(File {
        data: data.clone(),
        mimetype: "text/plain".to_string(),
        name: "note.txt".to_string(),
        size: data.len() as u64,
        ..File::default()
    });
    Some(args.args)
}

pub async fn show_photos(mut args: AfterOperationArgs) -> Result<Option<OperationResult>> {
    if args.operation == HookOperation::Create {
        args.req
            .cms
            .send_email(
                EmailMessage::default()
                    .subject(format!(
                        "Photo {}",
                        args.result.doc_ref().prop("filename").to_text()
                    ))
                    .to(["photos@rooms.test"]),
            )
            .await?;
        args.result.doc_mut().assign("isNew", true);
    }
    if args.operation == HookOperation::Find {
        let total_docs = args.result.total_docs();
        for doc in args.result.docs_mut() {
            let value = format!(
                "{} ({})",
                doc.prop("alt").defined_or("-").to_text(),
                total_docs.to_text()
            );
            doc.assign("label", value);
        }
        let docs = list_of(
            args.result
                .docs_ref()
                .iter()
                .filter(|doc_2| !doc_2.prop("hidden").is_truthy())
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .collect::<Value>(),
        );
        args.result = args.result.with_docs(docs);
    }
    if args.operation == HookOperation::FindById {
        let doc_2 = Document::new().with_all(args.result.doc_ref()).with(
            "label",
            format!(
                "{} by {}",
                args.result.doc_ref().prop("alt").to_text(),
                args.req.user.prop("name").to_text()
            ),
        );
        return Ok(Some(args.result.with_doc(doc_2)));
    }
    Ok(Some(args.result))
}

pub fn check_login(mut args: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    if args.operation != HookOperation::Login {
        return Ok(Some(args.args));
    }
    if args.args.data_ref().prop("email").ends_with("@spam.test") {
        return Err(Error::api("Not welcome", StatusCode::FORBIDDEN));
    }
    let value = args
        .args
        .data_ref()
        .prop("email")
        .replaced(pattern!("^mailto:"), "");
    args.args.data_mut().assign("email", value);
    Ok(Some(args.args))
}
