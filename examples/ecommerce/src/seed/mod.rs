use bytes::Bytes;
use cargohold::{
    AccessArgs, Create, Delete, Document, DocumentExt, Endpoint, Error, File, Id, LocalApi, Req,
    Response, Result, UpdateGlobal, Value, Where, document, field, js::Assign, json, json_response,
    now_iso,
};
use http::StatusCode;

use crate::app::access::is_admin::is_admin;

const COLLECTIONS: [&str; 13] = [
    "categories",
    "media",
    "pages",
    "orders",
    "transactions",
    "carts",
    "addresses",
    "variants",
    "products",
    "variantOptions",
    "variantTypes",
    "form-submissions",
    "forms",
];

const HAT: &[u8] = include_bytes!("hat-logo.png");
const BLACK: &[u8] = include_bytes!("tshirt-black.png");
const WHITE: &[u8] = include_bytes!("tshirt-white.png");
const HERO: &[u8] = include_bytes!("image-hero1.webp");

pub fn endpoint() -> Endpoint {
    Endpoint::post("/seed", handler)
}

async fn handler(req: Req) -> Result<Response> {
    if !is_admin(AccessArgs::new(&req, "users")) {
        return Err(Error::forbidden(&req.i18n));
    }
    seed(&req.with(|parts| parts.user = None)).await?;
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

async fn image(
    req: &Req,
    name: &str,
    mimetype: &str,
    content: &'static [u8],
    text: &str,
) -> Result<Id> {
    let file = File {
        data: Bytes::from_static(content),
        mimetype: mimetype.into(),
        name: name.into(),
        size: content.len() as u64,
        ..File::default()
    };
    create(req, "media", read(text, &[])?, Some(file)).await
}

async fn set_nav(req: &Req, global: &str, links: &[(&str, &str, bool)]) -> Result<()> {
    let items: Vec<Value> = links
        .iter()
        .map(|(label, url, is_new_tab)| {
            json!({ "link": { "type": "custom", "label": label, "url": url, "newTab": is_new_tab } })
        })
        .collect();
    let update = UpdateGlobal::new(global, document! { "navItems": items })
        .depth(0)
        .override_access(true)
        .req(req);
    req.cms.update_global(update).await?;
    Ok(())
}

async fn delete(req: &Req, collection: &str, filter: Where) -> Result<()> {
    let delete = Delete::new(collection)
        .filter(filter)
        .override_access(true)
        .req(req);
    req.cms.delete(delete).await?;
    Ok(())
}

async fn seed(req: &Req) -> Result<()> {
    req.context.set("disableRevalidate", true);

    for global in ["header", "footer"] {
        set_nav(req, global, &[]).await?;
    }
    for collection in COLLECTIONS {
        delete(req, collection, Where::default()).await?;
    }

    let email = "customer@example.com";
    delete(req, "users", field("email").equals(email)).await?;
    let customer = document! {
        "name": "Customer",
        "email": email,
        "password": "password",
        "roles": ["customer"],
    };
    let customer = &create(req, "users", customer, None).await?;

    let png = "image/png";
    let text = include_str!("image-hat.json");
    let hat_image = image(req, "hat-logo.png", png, HAT, text).await?;
    let text = include_str!("image-tshirt-black.json");
    let black_image = image(req, "tshirt-black.png", png, BLACK, text).await?;
    let text = include_str!("image-tshirt-white.json");
    let white_image = image(req, "tshirt-white.png", png, WHITE, text).await?;
    let text = include_str!("image-hero-1.json");
    let hero = image(req, "image-hero1.webp", "image/webp", HERO, text).await?;

    let mut categories = Vec::new();
    for title in ["Accessories", "T-Shirts", "Hats"] {
        let category = document! { "title": title, "slug": title };
        categories.push(create(req, "categories", category, None).await?);
    }

    let sizes = [
        ("Small", "small"),
        ("Medium", "medium"),
        ("Large", "large"),
        ("X Large", "xlarge"),
    ];
    let (size, sizes) = variant_type(req, "size", "Size", &sizes).await?;
    let colors = [("Black", "black"), ("White", "white")];
    let (color, colors) = variant_type(req, "color", "Color", &colors).await?;

    let ids = [
        ("image", &hat_image),
        ("color", &color),
        ("category", &categories[2]),
    ];
    let hat = read(include_str!("product-hat.json"), &ids)?;
    let hat = &create(req, "products", hat, None).await?;
    let ids = [
        ("black_image", &black_image),
        ("white_image", &white_image),
        ("black", &colors[0]),
        ("white", &colors[1]),
        ("hero", &hero),
        ("color", &color),
        ("size", &size),
        ("category", &categories[1]),
        ("hat", hat),
    ];
    let shirt = read(include_str!("product-tshirt.json"), &ids)?;
    let shirt = &create(req, "products", shirt, None).await?;

    let mut white_shirts = Vec::new();
    for size in &sizes {
        white_shirts.push(variant(req, shirt, [size, &colors[1]], 492).await?);
    }
    for (index, size) in sizes.iter().enumerate() {
        let inventory = if index == 1 { 0 } else { 492 };
        variant(req, shirt, [size, &colors[0]], inventory).await?;
    }

    let form = read(include_str!("contact-form.json"), &[])?;
    let form = create(req, "forms", form, None).await?;
    let ids = [("hero", &hero), ("hat_image", &hat_image)];
    create(req, "pages", read(include_str!("home.json"), &ids)?, None).await?;
    let contact = read(include_str!("contact-page.json"), &[("form", &form)])?;
    create(req, "pages", contact, None).await?;

    let address: Document = serde_json::from_str(include_str!("address-us.json"))?;
    for address in [
        address.clone(),
        serde_json::from_str(include_str!("address-uk.json"))?,
    ] {
        let address = address.with("customer", customer);
        create(req, "addresses", address, None).await?;
    }

    let mut transaction = None;
    for status in ["pending", "succeeded"] {
        let data = document! {
            "currency": "USD",
            "customer": customer,
            "paymentMethod": "stripe",
            "stripe": { "customerID": "cus_123", "paymentIntentID": "pi_123" },
            "status": status,
            "billingAddress": address,
        };
        transaction = Some(create(req, "transactions", data, None).await?);
    }

    let item = |variant: &Id| json!({ "product": shirt, "variant": variant, "quantity": 1 });
    let items = json!([item(&white_shirts[0]), item(&white_shirts[1])]);
    for cart in [
        document! {
            "customer": customer,
            "currency": "USD",
            "items": [item(&white_shirts[1])],
        },
        document! {
            "currency": "USD",
            "createdAt": "2023-01-01T00:00:00.000Z",
            "items": [{ "product": hat, "quantity": 1 }],
        },
        document! {
            "customer": customer,
            "currency": "USD",
            "purchasedAt": now_iso(),
            "subtotal": 7499,
            "items": items,
        },
    ] {
        create(req, "carts", cart, None).await?;
    }
    for status in ["completed", "processing"] {
        let order = document! {
            "amount": 7499,
            "currency": "USD",
            "customer": customer,
            "shippingAddress": address,
            "items": items,
            "status": status,
            "transactions": [transaction],
        };
        create(req, "orders", order, None).await?;
    }

    let links = [
        ("Home", "/", false),
        ("Shop", "/shop", false),
        ("Account", "/account", false),
    ];
    set_nav(req, "header", &links).await?;
    let source = "https://github.com/OrellBuehler/cargohold/tree/main/examples/ecommerce";
    let links = [
        ("Admin", "/admin", false),
        ("Find my order", "/find-order", false),
        ("Source Code", source, true),
        ("Payload", "https://payloadcms.com/", true),
    ];
    set_nav(req, "footer", &links).await
}

async fn variant_type(
    req: &Req,
    name: &str,
    label: &str,
    options: &[(&str, &str)],
) -> Result<(Id, Vec<Id>)> {
    let data = document! { "name": name, "label": label };
    let variant_type = create(req, "variantTypes", data, None).await?;
    let mut ids = Vec::new();
    for (label, value) in options {
        let data = document! { "label": label, "value": value, "variantType": variant_type };
        ids.push(create(req, "variantOptions", data, None).await?);
    }
    Ok((variant_type, ids))
}

async fn variant(req: &Req, product: &Id, options: [&Id; 2], inventory: u32) -> Result<Id> {
    let data = document! {
        "product": product,
        "options": options,
        "inventory": inventory,
        "priceInUSDEnabled": true,
        "priceInUSD": 4999,
        "_status": "published",
    };
    create(req, "variants", data, None).await
}
