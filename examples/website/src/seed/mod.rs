use bytes::Bytes;
use cargohold::{
    Create, Delete, Document, DocumentExt, Endpoint, Error, File, Id, LocalApi, Req, Response,
    Result, UpdateById, UpdateGlobal, Value, Where, document, field, json, json_response,
};
use http::StatusCode;

const COLLECTIONS: [&str; 7] = [
    "categories",
    "media",
    "pages",
    "posts",
    "form-submissions",
    "forms",
    "search",
];

const CATEGORIES: [&str; 6] = [
    "Technology",
    "News",
    "Finance",
    "Design",
    "Software",
    "Engineering",
];

const HERO: &[u8] = include_bytes!("image-hero1.webp");
const POST_1: &[u8] = include_bytes!("image-post1.webp");
const POST_2: &[u8] = include_bytes!("image-post2.webp");
const POST_3: &[u8] = include_bytes!("image-post3.webp");

pub fn endpoint() -> Endpoint {
    Endpoint::post("/seed", handler)
}

async fn handler(req: Req) -> Result<Response> {
    if req.user.is_none() {
        return Err(Error::forbidden(&req.i18n));
    }
    seed(&req).await?;
    json_response(StatusCode::OK, &json!({ "success": true }))
}

fn fill(value: &mut Value, ids: &[(&str, &Id)]) {
    match value {
        Value::String(text) => {
            let name = text.strip_prefix('$');
            if let Some((_, id)) = ids.iter().find(|(own, _)| Some(*own) == name) {
                *value = Value::from((*id).clone());
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| fill(item, ids)),
        Value::Object(object) => object.values_mut().for_each(|item| fill(item, ids)),
        _ => {}
    }
}

fn read(text: &str, ids: &[(&str, &Id)]) -> Result<Document> {
    let mut data: Document = serde_json::from_str(text)?;
    data.values_mut().for_each(|value| fill(value, ids));
    Ok(data)
}

async fn create(req: &Req, collection: &str, data: Document, file: Option<File>) -> Result<Id> {
    let mut create = Create::new(collection, data)
        .depth(0)
        .override_access(true)
        .req(req);
    create.file = file;
    let document = req.cms.create(create).await?;
    document.id().ok_or_else(|| Error::internal("no ID"))
}

async fn image(req: &Req, name: &str, content: &'static [u8], text: &str) -> Result<Id> {
    let file = File {
        data: Bytes::from_static(content),
        mimetype: "image/webp".into(),
        name: name.into(),
        size: content.len() as u64,
        ..File::default()
    };
    create(req, "media", read(text, &[])?, Some(file)).await
}

async fn set_nav(req: &Req, global: &str, items: Value) -> Result<()> {
    let update = UpdateGlobal::new(global, document! { "navItems": items })
        .depth(0)
        .override_access(true)
        .req(req);
    req.cms.update_global(update).await?;
    Ok(())
}

fn link(label: &str, url: &str, is_new_tab: bool) -> Value {
    json!({ "link": { "type": "custom", "label": label, "url": url, "newTab": is_new_tab } })
}

async fn seed(req: &Req) -> Result<()> {
    req.context.set("disableRevalidate", true);

    for global in ["header", "footer"] {
        set_nav(req, global, json!([])).await?;
    }
    for collection in COLLECTIONS {
        let delete = Delete::new(collection)
            .filter(Where::default())
            .override_access(true)
            .req(req);
        req.cms.delete(delete).await?;
    }

    let email = "demo-author@example.com";
    let delete = Delete::new("users")
        .filter(field("email").equals(email))
        .override_access(true)
        .req(req);
    req.cms.delete(delete).await?;
    let author = document! { "name": "Demo Author", "email": email, "password": "password" };
    let author = create(req, "users", author, None).await?;

    let caption = include_str!("image-2.json");
    let image_1 = image(
        req,
        "image-post1.webp",
        POST_1,
        include_str!("image-1.json"),
    )
    .await?;
    let image_2 = image(req, "image-post2.webp", POST_2, caption).await?;
    let image_3 = image(req, "image-post3.webp", POST_3, caption).await?;
    let hero = image(
        req,
        "image-hero1.webp",
        HERO,
        include_str!("image-hero-1.json"),
    )
    .await?;

    for title in CATEGORIES {
        create(
            req,
            "categories",
            document! { "title": title, "slug": title },
            None,
        )
        .await?;
    }

    let mut posts = Vec::new();
    for (text, hero_image, block_image) in [
        (include_str!("post-1.json"), &image_1, &image_2),
        (include_str!("post-2.json"), &image_2, &image_3),
        (include_str!("post-3.json"), &image_3, &image_1),
    ] {
        let ids = [
            ("author", &author),
            ("blockImage", block_image),
            ("heroImage", hero_image),
        ];
        posts.push(create(req, "posts", read(text, &ids)?, None).await?);
    }

    req.context.remove("disableRevalidate");

    for post in &posts {
        let related: Vec<&Id> = posts.iter().filter(|other| *other != post).collect();
        let update = UpdateById::new("posts", post.clone(), document! { "relatedPosts": related })
            .override_access(true)
            .req(req);
        req.cms.update_by_id(update).await?;
    }

    let form = create(
        req,
        "forms",
        read(include_str!("contact-form.json"), &[])?,
        None,
    )
    .await?;
    let home = [("heroImage", &hero), ("metaImage", &image_2)];
    create(req, "pages", read(include_str!("home.json"), &home)?, None).await?;
    let contact = [("contactForm", &form)];
    let contact = read(include_str!("contact-page.json"), &contact)?;
    let contact = create(req, "pages", contact, None).await?;

    let reference = json!({
        "link": {
            "type": "reference",
            "label": "Contact",
            "reference": { "relationTo": "pages", "value": contact },
        },
    });
    set_nav(
        req,
        "header",
        json!([link("Posts", "/posts", false), reference]),
    )
    .await?;
    let source = "https://github.com/OrellBuehler/cargohold/tree/main/examples/website";
    let items = json!([
        link("Admin", "/admin", false),
        link("Source Code", source, true),
        link("Payload", "https://payloadcms.com/", true),
    ]);
    set_nav(req, "footer", items).await
}
