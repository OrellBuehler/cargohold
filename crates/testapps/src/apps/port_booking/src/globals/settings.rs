use cargohold::{
    AccessArgs, ConditionArgs, Document, FieldAdmin, Global, GlobalAfterChangeArgs,
    GlobalBeforeValidateArgs, Value, array, checkbox, group,
    js::{Assign, Js, Prop, log, pattern},
    radio, select, text,
};

use crate::apps::port_booking::src::fields::link;

pub fn settings() -> Global {
    Global::new("settings")
        .read_access(|args: AccessArgs| args.req.user.is_some())
        .update_access(|args: AccessArgs| args.req.user.prop("roles").includes("admin"))
        .before_change(settings_before_change)
        .after_change(settings_after_change)
        .field(
            group("link")
                .field(radio("type", ["reference", "custom"]).default_value("reference"))
                .field(
                    text("url")
                        .required()
                        .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                            args.sibling_data.prop("type").is("custom")
                        }))
                        .validate(link::url_validate),
                )
                .field(text("label").required())
                .field(select("appearance", [("outline", "Outline")]).default_value("default")),
        )
        .field(
            array("webhooks")
                .field(text("url").required())
                .field(text("secret").read_access(|_| false))
                .field(checkbox("enabled").default_value(true))
                .field(select("events", ["booking.created", "booking.updated"]).has_many(true)),
        )
}

fn settings_before_change(mut args: GlobalBeforeValidateArgs) -> Option<Document> {
    let value = args.data.prop("webhooks").list().map(|items| {
        items
            .iter()
            .map(|hook| {
                Some(Value::from(Document::new().with_all(hook).with(
                    "url",
                    hook.prop("url").replaced(pattern!(r"\/$"), ""),
                )))
            })
            .collect::<Value>()
    });
    args.data.assign("webhooks", value);
    Some(args.data)
}

fn settings_after_change(args: GlobalAfterChangeArgs) -> Option<Document> {
    log::info(
        Document::new()
            .with("msg", "Settings changed")
            .with("by", args.req.user.prop("email")),
    );
    Some(args.doc)
}
