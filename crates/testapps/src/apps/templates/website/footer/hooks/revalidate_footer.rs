use cargohold::{
    Document, GlobalAfterChangeArgs,
    js::{Js, log, revalidate_tag},
};

pub fn revalidate_footer(args: GlobalAfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        log::info("Revalidating footer");
        revalidate_tag("global_footer");
    }
    Some(args.doc)
}
