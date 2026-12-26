use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, Document,
    js::{Js, Prop, log, revalidate_path, revalidate_tag_as},
};

pub fn revalidate_page(args: AfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        if args.doc.prop("_status").is("published") {
            let path = if args.doc.prop("slug").is("home") {
                "/".to_string()
            } else {
                format!("/{}", args.doc.prop("slug").to_text())
            };
            log::info(format!("Revalidating page at path: {}", path));
            revalidate_path(&args.req, &path);
            revalidate_tag_as(&args.req, "pages-sitemap", "max");
        }
        if args.previous_doc.prop("_status").is("published")
            && !args.doc.prop("_status").is("published")
        {
            let old_path = if args.previous_doc.prop("slug").is("home") {
                "/".to_string()
            } else {
                format!("/{}", args.previous_doc.prop("slug").to_text())
            };
            log::info(format!("Revalidating old page at path: {}", old_path));
            revalidate_path(&args.req, &old_path);
            revalidate_tag_as(&args.req, "pages-sitemap", "max");
        }
    }
    Some(args.doc)
}

pub fn revalidate_delete(args: AfterDeleteArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        let path = if args.doc.prop("slug").is("home") {
            "/".to_string()
        } else {
            format!("/{}", args.doc.prop("slug").to_text())
        };
        revalidate_path(&args.req, &path);
        revalidate_tag_as(&args.req, "pages-sitemap", "max");
    }
    Some(args.doc)
}
