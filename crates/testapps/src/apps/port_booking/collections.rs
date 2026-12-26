use std::env;

use cargohold::{
    Access, AccessArgs, Auth, AuthEmailArgs, Collection, CollectionAdmin, ConditionArgs,
    DefaultValue, DefaultValueArgs, Document, Endpoint, Error, FieldAdmin, FieldHookArgs,
    ForgotPasswordOptions, Labels, LocalApi, LoginHookArgs, Position, Result, UpdateById, Upload,
    ValidateArgs, Validity, Value, array, checkbox, date, field, group, join,
    js::{Assign, Js, Prop, add},
    now_iso, number, radio, relationship, row, select, tabs, text, textarea, unnamed_tab,
};

use crate::apps::port_booking::{
    endpoints::rooms,
    fields::link,
    hooks::{booking, photo},
};

pub fn rooms() -> Collection {
    Collection::new("rooms")
        .endpoint(Endpoint::get("/:id/free", rooms::free))
        .endpoint(Endpoint::get("/export", rooms::export_bookings))
        .labels(Labels::new("Room", "Rooms"))
        .read_access(|_| true)
        .field(text("name").required().localized())
        .field(
            row()
                .field(text("open").default_value("08:00"))
                .field(text("close")),
        )
        .field(
            tabs().tab(
                unnamed_tab("Links").field(
                    group("map")
                        .field(radio("type", ["reference", "custom"]).default_value("reference"))
                        .field(
                            text("url")
                                .required()
                                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                                    args.sibling_data.prop("type").is("custom")
                                }))
                                .validate(link::url_validate),
                        ),
                ),
            ),
        )
        .field(join("bookings", "bookings", "room"))
        .field(
            relationship("changedBy", "users")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .read_only(true),
                )
                .before_change(|args: FieldHookArgs| {
                    args.req.user.prop("id").defined_or(Value::Null)
                }),
        )
}

pub fn bookings() -> Collection {
    Collection::new("bookings")
        .admin(
            CollectionAdmin::new()
                .default_columns(["code", "start", "room"])
                .use_as_title("code"),
        )
        .create_access(|args: AccessArgs| args.req.user.is_some())
        .read_access(bookings_read_access)
        .before_change(booking::plan_booking)
        .after_change(booking::tell_booking)
        .before_delete(booking::protect_past)
        .after_delete(booking::clean_up)
        .after_read(booking::add_duration)
        .field(text("code").admin(FieldAdmin::new().read_only(true)))
        .field(radio("kind", ["short", "long"]).default_value("short"))
        .field(
            date("start")
                .required()
                .default_value(DefaultValue::function(|_| Value::from(now_iso()))),
        )
        .field(date("end"))
        .field(relationship("room", "rooms").required())
        .field(
            relationship("user", "users").default_value(DefaultValue::function(
                |args: DefaultValueArgs| args.req.user.prop("id").cloned().unwrap_or_default(),
            )),
        )
        .field(number("guests").validate(|args: ValidateArgs| {
            if args.data.prop("kind").is("short") && args.value.to_number() > 4.0 {
                Validity::from(args.req.i18n.t("validation:lessThanMax"))
            } else {
                Validity::Valid
            }
        }))
        .field(
            relationship("changedBy", "users")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .read_only(true),
                )
                .before_change(|args: FieldHookArgs| {
                    args.req.user.prop("id").defined_or(Value::Null)
                }),
        )
}

fn bookings_read_access(args: AccessArgs) -> Access {
    if args.req.user.prop("roles").includes("admin") {
        return Access::Allow;
    }
    if args.req.user.is_some() {
        return Access::Where(field("user").equals(args.req.user.prop("id").cloned()));
    }
    Access::Deny
}

pub fn users() -> Collection {
    Collection::new("users")
        .auth(
            Auth::new().forgot_password(
                ForgotPasswordOptions::new()
                    .generate_email_subject(|args: AuthEmailArgs| {
                        format!(
                            "Hello {}",
                            args.user.prop("name").truthy_or("there").to_text()
                        )
                    })
                    .generate_email_html(|args: AuthEmailArgs| {
                        format!(
                            "<p>Hi {},</p><a href=\"{}/reset?token={}\">Reset</a>",
                            args.user.prop("name").to_text(),
                            env::var("WEBSITE_URL").ok().to_text(),
                            args.token
                        )
                    }),
            ),
        )
        .before_operation(photo::check_login)
        .before_login(users_before_login)
        .after_login(users_after_login)
        .field(text("name"))
        .field(checkbox("blocked"))
        .field(date("lastLogin"))
        .field(number("logins"))
        .field(
            select("roles", ["admin", "user"])
                .has_many(true)
                .save_to_jwt(),
        )
        .field(
            relationship("changedBy", "users")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .read_only(true),
                )
                .before_change(|args: FieldHookArgs| {
                    args.req.user.prop("id").defined_or(Value::Null)
                }),
        )
}

fn users_before_login(args: LoginHookArgs) -> Result<Option<Document>> {
    if args.user.prop("blocked").is_truthy() {
        return Err(Error::internal("This account is blocked").with_name("Error"));
    }
    Ok(Some(args.user))
}

async fn users_after_login(args: LoginHookArgs) -> Result<Option<Document>> {
    args.req
        .cms
        .update_by_id(
            UpdateById::new(
                "users",
                args.user.prop("id").to_id(),
                Document::new()
                    .with("lastLogin", now_iso())
                    .with("logins", add(args.user.prop("logins").truthy_or(0), 1)),
            )
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(None)
}

pub fn photos() -> Collection {
    Collection::new("photos")
        .upload(Upload::new().static_dir(env::var("PHOTOS_DIR").ok().truthy_or("photos").to_text()))
        .before_operation(photo::name_photo)
        .before_operation(photo::write_note)
        .before_operation(photo::describe_photo)
        .after_operation(photo::show_photos)
        .field(text("alt"))
        .field(text("note"))
        .field(text("originalName"))
        .field(checkbox("hidden"))
        .field(array("changes").field(text("by")).field(number("size")))
        .field(
            relationship("changedBy", "users")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .read_only(true),
                )
                .before_change(|args: FieldHookArgs| {
                    args.req.user.prop("id").defined_or(Value::Null)
                }),
        )
}

pub fn comments() -> Collection {
    Collection::new("comments")
        .field(relationship("booking", "bookings"))
        .field(textarea("text"))
}
