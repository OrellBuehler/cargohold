use cargohold::{
    AccessArgs, Global, GlobalVersions,
    js::{Js, Prop},
    text,
};

pub fn disable_publish_global() -> Global {
    Global::new("disable-publish-global")
        .update_access(|args: AccessArgs| !args.data.prop("_status").is("published"))
        .field(text("title"))
        .versions(GlobalVersions::new().drafts(true))
}
