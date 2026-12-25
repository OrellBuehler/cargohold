use cargohold::js::{Js, Prop};
use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, DocUrlArgs, document, text, textarea,
};

pub fn format_doc_url() -> Collection {
    Collection::new("format-doc-url")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": "/components/CustomIcon.tsx#CustomIcon",
                    "beforeListTable": [
                        {
                            "path": "/components/BeforeList/index.js#SelectFormatDocURLButton",
                        },
                    ],
                })
                .format_doc_url(format_doc_url_format_doc_url),
        )
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(textarea("description"))
}

fn format_doc_url_format_doc_url(args: DocUrlArgs) -> Option<String> {
    let doc = &args.doc;
    let url = args.default_url;
    let is_trash = args.view_type.as_deref() == Some("trash");
    if doc.prop("title").is("no-link") {
        return None;
    }
    if doc.prop("title").is("custom-link") {
        return Some("/custom-destination".into());
    }
    let is_dev = args.req.user.prop("email").is("dev@payloadcms.com");
    if is_dev && !is_trash && doc.prop("_status").is("draft") {
        return Some(url + "?admin=true");
    }
    if is_trash {
        return Some(url + "?from=trash");
    }
    if args.collection_slug == "format-doc-url" && doc.prop("_status").is("published") {
        return Some(url + "?published=true");
    }
    Some(url)
}
