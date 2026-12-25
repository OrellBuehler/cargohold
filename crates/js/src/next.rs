use crate::Js;

pub fn revalidate_path(path: impl Js) {
    tracing::info!("The page {} changed", path.to_text());
}

pub fn revalidate_tag(tag: impl Js) {
    tracing::info!("The pages with the tag {} changed", tag.to_text());
}
