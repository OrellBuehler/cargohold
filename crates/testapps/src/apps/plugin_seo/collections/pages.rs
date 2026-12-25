use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Document, Error,
    FieldAdmin, FieldHookArgs, Labels, Position, ReadHookArgs, Result, UrlArgs, Value, field,
    js::{Assign, AssignShared, Js, Prop, add},
    relationship, tabs, text, unnamed_tab,
};

pub fn pages() -> Collection {
    Collection::new("pages")
        .read_access(|args: AccessArgs| {
            if args.req.user.prop("email").is("editor@example.com") {
                Access::Where(field("title").equals("Readable page"))
            } else {
                Access::Allow
            }
        })
        .after_read(pages_after_read)
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .frontend_url(|args: UrlArgs| {
            Some(format!(
                "/{}/{}",
                args.req.locale.to_text(),
                args.data.prop("slug").defined_or("").to_text()
            ))
        })
        .field(
            tabs().tab(
                unnamed_tab("General")
                    .field(text("title").label("Title").required())
                    .field(text("excerpt").label("Excerpt"))
                    .field(
                        relationship("featuredMedia", "media")
                            .after_change(featured_media_after_change),
                    ),
            ),
        )
        .field(
            text("slug")
                .required()
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
}

fn pages_after_read(args: ReadHookArgs) -> Result<Option<Document>> {
    if args.req.user.prop("email").is("editor@example.com")
        && args.doc.prop("title").is("Test page")
    {
        return Err(
            Error::internal("Read hooks should not run for an inaccessible document")
                .with_name("Error"),
        );
    }
    Ok(Some(args.doc))
}

fn featured_media_after_change(args: FieldHookArgs) -> Option<Value> {
    if args.previous_value.is(&args.value)
        && !args.previous_value.is_null()
        && !args.previous_value.is_undefined()
    {
        args.req.context.assign(
            "identicalCount",
            add(args.req.context.get("identicalCount").truthy_or(0), 1),
        );
    }
    args.value
}
