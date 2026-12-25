use cargohold::{
    AccessArgs, Global,
    js::{Js, Prop},
    text,
};

pub fn site_settings() -> Global {
    Global::new("site-settings")
        .read_access(|args: AccessArgs| !args.req.user.prop("email").is("editor@example.com"))
        .field(text("title"))
}
