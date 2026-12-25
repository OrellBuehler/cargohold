use cargohold::{
    Access, AccessArgs, AdminConfig, Authorship, Collection, CollectionVersions, Config,
    DisabledIn, DocumentExt, FieldAdmin, Global, GlobalVersions, TypescriptConfig, field, group,
    relationship, text,
};

use cargohold_fields::{created_by, updated_by};

fn users() -> Collection {
    Collection::new("users")
        .read_access(users_read_access)
        .auth(true)
        .versions(false)
}

fn users_read_access(args: AccessArgs) -> Access {
    match &args.req.user {
        Some(user) => field("id").equals(user.id()).into(),
        None => Access::Deny,
    }
}

fn admins() -> Collection {
    Collection::new("admins").auth(true).versions(false)
}

fn posts() -> Collection {
    Collection::new("posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
}

fn draft_posts() -> Collection {
    Collection::new("draft-posts")
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn no_authorship() -> Collection {
    Collection::new("no-authorship")
        .authorship(false)
        .field(text("title"))
}

fn created_only() -> Collection {
    Collection::new("created-only")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .authorship(Authorship {
            updated_by: false,
            ..Authorship::default()
        })
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn updated_only() -> Collection {
    Collection::new("updated-only")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .authorship(Authorship {
            created_by: false,
            ..Authorship::default()
        })
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn custom_authorship() -> Collection {
    Collection::new("custom-authorship")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(
            created_by().label("Author").admin(
                FieldAdmin::new()
                    .disabled(DisabledIn {
                        bulk_edit: Some(true),
                        ..DisabledIn::default()
                    })
                    .hidden(false),
            ),
        )
        .field(
            updated_by().label("Editor").admin(
                FieldAdmin::new()
                    .disabled(DisabledIn {
                        bulk_edit: Some(true),
                        ..DisabledIn::default()
                    })
                    .hidden(false),
            ),
        )
}

fn raw_authorship() -> Collection {
    Collection::new("raw-authorship")
        .field(text("title"))
        .field(relationship("createdBy", []))
}

fn menu() -> Global {
    Global::new("menu")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
}

fn group_menu() -> Global {
    Global::new("group-menu")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(group("settings").field(text("label").default_value("Default label")))
        .field(text("title"))
        .versions(GlobalVersions::new().drafts(true))
}

pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .collection(admins())
        .collection(posts())
        .collection(draft_posts())
        .collection(no_authorship())
        .collection(created_only())
        .collection(updated_only())
        .collection(custom_authorship())
        .collection(raw_authorship())
        .global(menu())
        .global(group_menu())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .admin(AdminConfig::new().auto_login(false))
}
