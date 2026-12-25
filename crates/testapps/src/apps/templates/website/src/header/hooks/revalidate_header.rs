use cargohold::{
    Document, GlobalAfterChangeArgs,
    js::{Js, log, revalidate_tag},
};

pub fn revalidate_header(args: GlobalAfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        log::info("Revalidating header");
        revalidate_tag("global_header");
    }
    Some(args.doc)
}
