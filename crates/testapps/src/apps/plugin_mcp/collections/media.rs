use cargohold::{
    AllowedUrl, Collection, GenerateInstructions, IntoFunction, PasteUrl, Upload,
    UploadInstructions, UploadRequest, Value, json, text,
};

pub fn media() -> Collection {
    Collection::new("media")
        .field(text("alt"))
        .upload(Upload::new().paste_url(PasteUrl {
            allow_list: vec![AllowedUrl {
                hostname: "127.0.0.1".into(),
                protocol: Some("http".into()),
                ..AllowedUrl::default()
            }],
        }))
        .versions(false)
}

fn test_provider(args: GenerateInstructions) -> Value {
    let UploadRequest {
        filename,
        filesize,
        mime_type,
        ..
    } = args.upload;
    json!({
        "name": "uploadToTestProvider",
        "type": "dispatch",
        "data": { "token": "test-token" },
        "file": {
            "filename": filename,
            "mimeType": mime_type,
            "size": filesize,
            "uploadReference": {},
        },
    })
}

pub fn dispatch_media() -> Collection {
    Collection::new("dispatch-media")
        .upload(Upload::new().upload_instructions(UploadInstructions {
            generate: test_provider.into_function(),
            requires_receipt: false,
            segments: None,
            use_in_admin: true,
        }))
        .versions(false)
}
