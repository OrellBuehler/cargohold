use cargohold::{
    Document, GlobalAfterChangeArgs,
    js::{Js, log},
};

use crate::revalidate::revalidate_tag;

pub fn revalidate_footer(args: GlobalAfterChangeArgs) -> Option<Document> {
    if !args.req.context.get("disableRevalidate").is_truthy() {
        log::info("Revalidating footer");
        revalidate_tag(&args.req, "global_footer");
    }
    Some(args.doc)
}
