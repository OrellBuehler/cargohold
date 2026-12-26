use cargohold::{
    AfterChangeArgs, Document,
    js::{log, revalidate_tag},
};

pub fn revalidate_redirects(args: AfterChangeArgs) -> Option<Document> {
    log::info("Revalidating redirects");
    revalidate_tag("redirects");
    Some(args.doc)
}
