use cargohold::{
    Document, GlobalAfterChangeArgs,
    js::{Js, log, revalidate_tag_as},
};

pub fn revalidate_footer(args: GlobalAfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        log::info("Revalidating footer");
        revalidate_tag_as(&args.req, "global_footer", "max");
    }
    Some(args.doc)
}
