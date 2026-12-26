use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, Document,
    js::{Js, Prop, log},
};

use crate::revalidate::{revalidate_path, revalidate_tag};

pub fn revalidate_post(args: AfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        if args.doc.prop("_status").is("published") {
            let path = format!("/posts/{}", args.doc.prop("slug").to_text());
            log::info(format!("Revalidating post at path: {}", path));
            revalidate_path(&args.req, &path);
            revalidate_tag(&args.req, "posts-sitemap");
        }
        if args.previous_doc.prop("_status").is("published")
            && !args.doc.prop("_status").is("published")
        {
            let old_path = format!("/posts/{}", args.previous_doc.prop("slug").to_text());
            log::info(format!("Revalidating old post at path: {}", old_path));
            revalidate_path(&args.req, &old_path);
            revalidate_tag(&args.req, "posts-sitemap");
        }
    }
    Some(args.doc)
}

pub fn revalidate_delete(args: AfterDeleteArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        let path = format!("/posts/{}", args.doc.prop("slug").to_text());
        revalidate_path(&args.req, &path);
        revalidate_tag(&args.req, "posts-sitemap");
    }
    Some(args.doc)
}
