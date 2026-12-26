use cargohold::{Collection, date, json, number, relationship, rich_text, text};

use crate::apps::port_example::src::{
    access::visible_now,
    hooks::{
        delete_comments, outline, page_path, reading_time, slug_from_title, tell_website,
        unique_slug,
    },
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .read_access(visible_now::visible_now)
        .field(text("title").required())
        .field(
            text("slug")
                .before_validate(slug_from_title::slug_from_title)
                .index(),
        )
        .field(rich_text("content"))
        .field(number("readingTime"))
        .field(json("headings"))
        .field(text("path"))
        .field(relationship("parent", "posts"))
        .field(date("publishedAt"))
        .field(date("expiresAt"))
        .after_change(tell_website::tell_website)
        .after_delete(delete_comments::delete_comments)
        .before_change(reading_time::reading_time)
        .before_change(outline::outline)
        .before_change(page_path::page_path)
        .before_validate(unique_slug::unique_slug)
}
