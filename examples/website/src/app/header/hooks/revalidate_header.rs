use cargohold::{
    Document, GlobalAfterChangeArgs,
    js::{Js, log, revalidate_tag_as},
};

pub fn revalidate_header(args: GlobalAfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        log::info("Revalidating header");
        revalidate_tag_as(&args.req, "global_header", "max");
    }
    Some(args.doc)
}
