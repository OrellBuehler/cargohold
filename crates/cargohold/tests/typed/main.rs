mod generated_types;

use std::{env, fs, path::Path, sync::Arc};

use generated_types::{Header, Post, PostColor, PostLayoutItem, PostRelatedItem, Quote};

use cargohold::{
    Block, Collection, Config, Global, Id, IdType, Related, array, blocks, checkbox, date,
    document, from_document, generate_rust_types, group, join, json, number, point, postgres,
    relationship, sanitize, select, tab, tabs, text, to_document, upload,
};

fn config() -> Config {
    let quote = Block::new("quote").field(text("text").required());
    let picture = Block::new("two-pictures").field(upload("left", "media"));
    let posts = Collection::new("posts")
        .field(text("title").required())
        .field(text("type"))
        .field(text("tags").has_many(true))
        .field(number("price"))
        .field(number("2ndPrice"))
        .field(checkbox("isFree"))
        .field(date("publishedAt"))
        .field(json("anything"))
        .field(point("place"))
        .field(select("color", ["dark-red", "blue"]))
        .field(select("sizes", ["s", "m"]).has_many(true))
        .field(relationship("parent", "posts"))
        .field(relationship("pictures", "media").has_many(true))
        .field(relationship("related", ["posts", "media"]).has_many(true))
        .field(
            array("rows")
                .field(text("label"))
                .field(array("cells").field(text("text"))),
        )
        .field(blocks("layout").block(quote.clone()).block(picture))
        .field(blocks("quotes").block(quote))
        .field(group("seo").field(text("metaTitle").required()))
        .field(tabs().tab(tab("details").field(checkbox("isLong"))))
        .versions(true);
    let media = Collection::new("media")
        .field(text("alt"))
        .field(join("posts", "posts", "pictures"))
        .upload(true);
    Config::new("secret", postgres(""))
        .collection(Collection::new("users").auth(true))
        .collection(posts)
        .collection(media)
        .global(Global::new("header").field(array("links").field(text("url").required())))
}

#[tokio::test]
async fn types_follow_the_config() {
    let (config, _) = sanitize(config()).await.unwrap();
    let types = generate_rust_types(&Arc::new(config), IdType::Number).unwrap();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/typed/generated_types.rs");
    if env::var("UPDATE_TYPES").is_ok() {
        fs::write(&file, &types).unwrap();
    }
    assert_eq!(types, fs::read_to_string(file).unwrap());
}

#[test]
fn documents_become_structs_and_back() {
    let user = document! { "relationTo": "users", "value": 1 };
    let picture = document! {
        "id": 7,
        "alt": "A ship",
        "posts": { "docs": [3], "hasNextPage": false },
        "updatedAt": "2026-12-25T12:00:00.000Z",
        "createdAt": "2026-12-25T12:00:00.000Z",
    };
    let post = document! {
        "id": 3,
        "title": "Ports",
        "type": "news",
        "tags": ["sea"],
        "price": 5,
        "2ndPrice": 2.5,
        "isFree": false,
        "anything": { "nested": [1, null, 1.5] },
        "place": [8, 47.5],
        "color": "dark-red",
        "sizes": ["s", "m"],
        "parent": 2,
        "pictures": [picture, 8],
        "related": [{ "relationTo": "media", "value": 7 }],
        "rows": [{ "label": "First", "cells": [{ "text": "a", "id": "c1" }], "id": "r1" }],
        "layout": [
            { "text": "Ahoy", "id": "b1", "blockType": "quote" },
            { "left": 7, "id": "b2", "blockType": "two-pictures" },
        ],
        "quotes": [{ "text": "Ahoy", "id": "b3", "blockType": "quote" }],
        "seo": { "metaTitle": "All ports" },
        "details": { "isLong": true },
        "createdBy": user.clone(),
        "updatedBy": user,
        "updatedAt": "2026-12-25T12:00:00.000Z",
        "createdAt": "2026-12-25T12:00:00.000Z",
    };
    let typed: Post = from_document(post.clone()).unwrap();
    assert_eq!(typed.color, Some(PostColor::DarkRed));
    assert_eq!(typed.parent, Some(Related::Id(Id::Number(2))));
    let pictures = typed.pictures.as_ref().unwrap();
    assert_eq!(
        pictures[0].document().unwrap().alt.as_deref(),
        Some("A ship")
    );
    assert_eq!(pictures[1].document(), None);
    assert_eq!(
        typed.related,
        Some(vec![PostRelatedItem::Media(Related::Id(Id::Number(7)))])
    );
    let layout = typed.layout.as_ref().unwrap();
    assert!(matches!(&layout[0], PostLayoutItem::Quote(Quote { text, .. }) if text == "Ahoy"));
    assert_eq!(to_document(&typed).unwrap(), post);
}

#[test]
fn missing_and_null_values_are_none() {
    let header: Header = from_document(document! { "id": 1, "links": null }).unwrap();
    assert_eq!(header.links, None);
    assert_eq!(to_document(&header).unwrap(), document! { "id": 1 });
}

#[test]
fn wrong_documents_are_refused() {
    let error = from_document::<Header>(document! { "id": 1, "links": [{}] }).unwrap_err();
    assert_eq!(error.to_string(), "Error: missing field `url`");
}
