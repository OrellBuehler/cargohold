use cargohold::{AfterChangeArgs, Document, js::log};

use crate::revalidate::revalidate_tag;

pub fn revalidate_redirects(args: AfterChangeArgs) -> Option<Document> {
    log::info("Revalidating redirects");
    revalidate_tag(&args.req, "redirects");
    Some(args.doc)
}
