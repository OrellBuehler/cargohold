use cargohold::{
    Cms, Collection, Config, Create, DocumentExt, FindById, LocalApi, Locale, Localization, Memory,
    Result, UrlArgs, Value,
    db::{DbContext, FindOne, UpdateOne},
    document, field, json, rich_text, start, text,
};
use cargohold_richtext::{html_field, lexical, link_feature, relationship_feature};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn body(node: Value) -> Value {
    json!({ "root": {
        "type": "root", "children": [node], "direction": null, "format": "", "indent": 0,
        "version": 1,
    } })
}

async fn page(cms: &Cms) -> Value {
    let page = Create::new("pages", document! { "title": "One" }).override_access(true);
    cms.create(page).await.unwrap()["id"].clone()
}

#[test]
fn links_have_the_url_of_each_locale() {
    run(async {
        let pages = Collection::new("pages")
            .frontend_url(async |args: UrlArgs| -> Result<_> {
                let locale = args
                    .req
                    .locale
                    .as_ref()
                    .and_then(Locale::code)
                    .unwrap_or_default();
                Ok(Some(format!("/{locale}/{}", args.data["id"])))
            })
            .field(text("title"));
        let editor = lexical().feature(link_feature());
        let posts = Collection::new("posts").field(rich_text("body").editor(editor).localized());
        let config = Config::new("secret", Memory)
            .editor(lexical())
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .collection(pages)
            .collection(posts);
        let cms = start(config).await.unwrap();
        let page = page(&cms).await;
        let link = body(json!({
            "type": "link", "children": [], "version": 2, "fields": {
                "doc": { "relationTo": "pages", "value": page },
                "linkType": "internal", "newTab": false,
            },
        }));
        let data = document! { "body": { "en": link, "es": link } };
        let post = Create::new("posts", data)
            .locale("all")
            .override_access(true);
        let id = cms.create(post).await.unwrap().id().unwrap();
        let find = FindById::new("posts", id)
            .depth(1)
            .locale("all")
            .override_access(true);
        let post = cms.find_by_id(find).await.unwrap().unwrap();
        for locale in ["en", "es"] {
            let link = &post["body"][locale]["root"]["children"][0];
            let url = &link["fields"]["doc"]["frontendURL"];
            assert_eq!(*url, json!(format!("/{locale}/{page}")));
        }
    });
}

#[test]
fn nodes_of_collections_that_are_not_enabled_keep_their_id() {
    run(async {
        let relationship = relationship_feature().enabled_collections(["files"]);
        let posts = Collection::new("posts")
            .field(rich_text("body").editor(lexical().feature(relationship)));
        let config = Config::new("secret", Memory)
            .editor(lexical())
            .collection(Collection::new("pages").field(text("title")))
            .collection(Collection::new("files").field(text("title")))
            .collection(posts);
        let cms = start(config).await.unwrap();
        let page = page(&cms).await;
        let node = |collection: &str| {
            body(json!({
                "type": "relationship", "format": "", "relationTo": collection, "value": page,
                "version": 2,
            }))
        };
        let refused =
            Create::new("posts", document! { "body": node("pages") }).override_access(true);
        assert_eq!(cms.create(refused).await.unwrap_err().status, 400);

        for (collection, is_populated) in [("pages", false), ("files", true)] {
            let file = Create::new("files", document! { "title": "One" }).override_access(true);
            cms.create(file).await.unwrap();
            let post = cms
                .create(Create::new("posts", document! {}).override_access(true))
                .await
                .unwrap();
            let id = post.id().unwrap();
            let data = document! { "body": node(collection) };
            let update = UpdateOne::new("posts", data).id(id.clone());
            let context = DbContext::default();
            cms.db.update_one(&context, update).await.unwrap();
            let find = FindById::new("posts", id).depth(2).override_access(true);
            let post = cms.find_by_id(find).await.unwrap().unwrap();
            let value = &post["body"]["root"]["children"][0]["value"];
            assert_eq!(value.is_object(), is_populated);
        }
    });
}

#[test]
fn text_that_is_no_tree_is_refused() {
    run(async {
        let link = link_feature().enabled_collections(["pages"]);
        let posts =
            Collection::new("posts").field(rich_text("body").editor(lexical().feature(link)));
        let config = Config::new("secret", Memory)
            .editor(lexical())
            .collection(Collection::new("pages").field(text("title")))
            .collection(posts);
        let cms = start(config).await.unwrap();
        let page = page(&cms).await;
        let link = |id: &Value| {
            json!({ "type": "link", "children": [], "version": 2, "fields": {
                "doc": { "relationTo": "pages", "value": id }, "linkType": "internal",
            } })
        };
        let cases = [
            (json!({ "root": { "children": [["a"]] } }), 201),
            (body(json!({ "type": "paragraph", "children": [[]] })), 201),
            (body(json!({ "type": "paragraph", "children": "" })), 201),
            (body(link(&page)), 201),
            (body(link(&json!("missing"))), 400),
            (json!({ "root": { "children": "text" } }), 500),
            (body(json!("text")), 500),
            (
                body(json!({ "type": "paragraph", "children": "text" })),
                500,
            ),
            (body(json!({ "type": "paragraph", "children": [1] })), 500),
        ];
        for (body, status) in cases {
            let post = Create::new("posts", document! { "body": body }).override_access(true);
            let own = cms
                .create(post)
                .await
                .map_or_else(|error| error.status.as_u16(), |_| 201);
            assert_eq!(own, status, "{body}");
        }
    });
}

#[test]
fn an_html_field_converts_on_each_read() {
    run(async {
        let posts = Collection::new("posts")
            .field(rich_text("body"))
            .field(html_field("html", "body"))
            .field(html_field("kept", "body").store_in_db(true));
        let config = Config::new("secret", Memory)
            .editor(lexical())
            .collection(posts);
        let cms = start(config).await.unwrap();
        let paragraph = body(json!({
            "type": "paragraph", "direction": null, "format": "", "indent": 0, "version": 1,
            "textFormat": 0, "textStyle": "",
            "children": [{
                "type": "text", "text": "a < b", "detail": 0, "format": 1, "mode": "normal",
                "style": "", "version": 1,
            }],
        }));
        for (data, html) in [
            (document! {}, ""),
            (
                document! { "body": paragraph },
                "<div class=\"payload-richtext\"><p><strong>a &lt; b</strong></p></div>",
            ),
        ] {
            let post = Create::new("posts", data).override_access(true);
            let post = cms.create(post).await.unwrap();
            assert_eq!(post["html"], html);
            assert_eq!(post["kept"], html);
            let find = FindOne::new("posts").filter(field("id").equals(post["id"].clone()));
            let context = DbContext::default();
            let stored = cms.db.find_one(&context, find).await.unwrap().unwrap();
            assert_eq!(stored["html"], Value::Null);
        }
    });
}
