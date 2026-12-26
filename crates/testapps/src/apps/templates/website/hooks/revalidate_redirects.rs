use cargohold::{
    AfterChangeArgs, Document,
    js::{log, revalidate_tag_as},
};

pub fn revalidate_redirects(args: AfterChangeArgs) -> Option<Document> {
    log::info("Revalidating redirects");
    revalidate_tag_as(&args.req, "redirects", "max");
    Some(args.doc)
}
