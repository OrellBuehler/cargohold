use cargohold::{
    AccessArgs, Collection, CollectionAdmin, CollectionVersions,
    js::{Js, Prop},
    text,
};

pub fn disable_publish() -> Collection {
    Collection::new("disable-publish")
        .create_access(|args: AccessArgs| !args.data.prop("_status").is("published"))
        .update_access(|args: AccessArgs| !args.data.prop("_status").is("published"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .versions(CollectionVersions::new().drafts(true))
}
