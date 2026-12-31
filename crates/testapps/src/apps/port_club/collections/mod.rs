pub mod shop;

use std::env;

use cargohold::{
    AccessArgs, Auth, AuthCookies, Autosave, Collection, CollectionAdmin, CollectionVersions,
    ConditionArgs, DefaultValue, DefaultValueArgs, Drafts, FieldAdmin, Function, LivePreview,
    PreviewUrl, SameSite, UrlArgs, ValidateArgs, Validity, Value, array, checkbox, date, email,
    group,
    js::{Js, Prop, pattern, time_of},
    json, number, point, radio, relationship, rich_text, select, slug, text,
};

use crate::apps::port_club::{
    access,
    endpoints::{feeds, login, members},
    hooks::{audit, members as hooks_members},
};

pub fn users() -> Collection {
    Collection::new("users")
        .create_access(|args: AccessArgs| {
            json!(["guest", "member", "coach", "board", "admin"])
                .index_of(args.req.user.prop("rank").defined_or("guest"))
                >= json!(["guest", "member", "coach", "board", "admin"]).index_of("board")
        })
        .delete_access(|args: AccessArgs| {
            json!(["guest", "member", "coach", "board", "admin"])
                .index_of(args.req.user.prop("rank").defined_or("guest"))
                >= json!(["guest", "member", "coach", "board", "admin"]).index_of("admin")
        })
        .read_access(access::active_members)
        .admin(
            CollectionAdmin::new()
                .default_columns(["name", "email", "rank"])
                .use_as_title("name"),
        )
        .auth(
            Auth::new()
                .cookies(AuthCookies {
                    same_site: SameSite::Lax,
                    ..AuthCookies::default()
                })
                .token_expiration(86400),
        )
        .endpoint(login::start_o_auth())
        .endpoint(login::finish_o_auth())
        .endpoint(login::request_link())
        .endpoint(login::use_link())
        .endpoint(login::leave())
        .endpoint(members::import_members())
        .field(text("firstName"))
        .field(text("lastName"))
        .field(
            text("name")
                .after_read(hooks_members::full_name)
                .virtual_field(),
        )
        .field(
            text("number")
                .admin(FieldAdmin::new().read_only(true))
                .unique(),
        )
        .field(text("avatar").after_read(hooks_members::avatar))
        .field(
            select(
                "rank",
                [
                    ("guest", "Guest"),
                    ("member", "Member"),
                    ("coach", "Coach"),
                    ("board", "Board"),
                    ("admin", "Admin"),
                ],
            )
            .update_access(access::rank_update_access)
            .default_value("guest")
            .save_to_jwt(),
        )
        .field(select("language", ["de", "en"]))
        .field(date("birthday"))
        .field(number("age").after_read(hooks_members::age).virtual_field())
        .field(text("phone").validate(|args: ValidateArgs| {
            if !args.value.is_truthy() || pattern!(r"^\+?[\d\s()/-]{7,20}$").test(&args.value) {
                Validity::Valid
            } else {
                Validity::from("Enter a phone number.")
            }
        }))
        .field(
            group("address")
                .field(text("street"))
                .field(text("zip"))
                .field(text("city")),
        )
        .field(point("location"))
        .field(date("memberUntil").save_to_jwt())
        .field(checkbox("reminded"))
        .field(relationship("teams", "teams").has_many(true))
        .field(array("otherEmails").field(email("email")))
        .field(text("calendarToken").hidden())
        .field(text("linkHash").hidden())
        .field(date("linkExpires").hidden())
        .field(date("lastLogin"))
        .field(json("logins"))
        .after_change(audit::audit)
        .after_change(hooks_members::welcome)
        .after_delete(audit::audit_delete)
        .after_login(hooks_members::remember_login)
        .after_login(audit::audit_login)
        .after_read(hooks_members::hide_for_others)
        .before_change(hooks_members::member_number)
        .before_change(hooks_members::locate)
        .before_validate(hooks_members::one_email)
}

pub fn teams() -> Collection {
    Collection::new("teams")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required())
        .field(relationship("coaches", "users").has_many(true))
        .field(relationship("members", "users").has_many(true))
        .after_change(audit::audit)
        .after_change(audit::audit_shape)
        .before_delete(audit::keep_used_teams)
}

pub fn events() -> Collection {
    Collection::new("events")
        .read_access(access::own_teams)
        .endpoint(feeds::calendar())
        .endpoint(feeds::program())
        .endpoint(members::sign_up())
        .field(text("title").localized().required())
        .field(date("start").required())
        .field(date("end").validate(end_validate))
        .field(text("place"))
        .field(number("places").min(1))
        .field(relationship("team", "teams"))
        .field(
            radio("visibility", ["everyone", "team"])
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| args.data.prop("team").is_truthy()),
                )
                .default_value(DefaultValue::function(|args: DefaultValueArgs| {
                    if args.req.user.prop("rank").is("coach") {
                        Value::from("team")
                    } else {
                        Value::from("everyone")
                    }
                })),
        )
        .field(relationship("guests", "users").has_many(true))
        .field(relationship("waiting", "users").has_many(true))
}

fn end_validate(args: ValidateArgs) -> Validity {
    if args.value.is_truthy()
        && args.sibling_data.prop("start").is_truthy()
        && time_of(&args.value) < time_of(args.sibling_data.prop("start"))
    {
        return Validity::from("The end is before the start.");
    }
    Validity::Valid
}

pub fn news() -> Collection {
    Collection::new("news")
        .admin(
            CollectionAdmin::new()
                .live_preview(LivePreview::new().url(PreviewUrl::Function(Function::new(
                    |args: UrlArgs| {
                        Some(format!(
                            "{}/{}/news/{}",
                            env::var("SITE_URL").ok().to_text(),
                            args.req.locale.defined_or("de").to_text(),
                            args.data.prop("slug").to_text()
                        ))
                    },
                ))))
                .preview(|args: UrlArgs| {
                    Some(format!(
                        "{}/{}/news/{}?draft=true",
                        env::var("SITE_URL").ok().to_text(),
                        args.req.locale.to_text(),
                        args.data.prop("slug").to_text()
                    ))
                })
                .use_as_title("title"),
        )
        .field(text("title").localized().required())
        .field(slug("slug"))
        .field(rich_text("content"))
        .field(date("publishedAt"))
        .after_change(audit::audit)
        .versions(
            CollectionVersions::new().drafts(
                Drafts::new()
                    .autosave(Autosave {
                        interval: Some(800),
                        ..Autosave::default()
                    })
                    .schedule_publish(true),
            ),
        )
}

pub fn audit_log() -> Collection {
    Collection::new("audit-log")
        .create_access(|_| false)
        .delete_access(|_| false)
        .read_access(|args: AccessArgs| {
            json!(["guest", "member", "coach", "board", "admin"])
                .index_of(args.req.user.prop("rank").defined_or("guest"))
                >= json!(["guest", "member", "coach", "board", "admin"]).index_of("board")
        })
        .update_access(|_| false)
        .field(text("action"))
        .field(text("slug"))
        .field(text("document").index())
        .field(relationship("user", "users"))
        .field(text("ip"))
        .field(json("changes"))
}
