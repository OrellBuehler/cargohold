mod endpoints;
mod operations;

use cargohold_contracts::{
    Access, AccessArgs, BeforeChangeArgs, Collection, CollectionAdmin, Document, Error,
    FieldHookArgs, FindById, Operation, ReadHookArgs, Req, Result, Select, Value, date, document,
    field, js_number, select, text,
};
use cargohold_js::{Js, Prop, now_ms, random_hex, time_of};
use cargohold_local_api::LocalApi;

pub use operations::{
    CartItemMatcherArgs, CartOperation, CartResult, MergeCart, add_item, clear_cart,
    default_cart_item_matcher, merge_cart, remove_item, update_item,
};

use super::{EcommerceCollectionOptions, collection};
use crate::ecommerce::{
    access::{AccessFunction, access_or, conditional},
    fields::{amount_field, currency_field, customer_field, in_sidebar, items_field},
    id_of, t,
};

const WEEK: f64 = 7.0 * 24.0 * 60.0 * 60.0 * 1000.0;

pub fn create_carts_collection(options: &EcommerceCollectionOptions) -> Collection {
    let access = &options.access;
    let slugs = &options.slugs;
    let allows_guests = options.allow_guest_carts;
    let owner = || access_or([access.admin(), access.owner(), with_secret(allows_guests)]);
    let (products, variants) = (slugs.products.clone(), slugs.variants.clone());
    let matcher = options.cart_item_matcher.clone();
    let status = [
        ("active", t!("active")),
        ("purchased", t!("purchased")),
        ("abandoned", t!("abandoned")),
    ];
    let collection = collection("carts", t!("cart"), t!("carts"))
        .create_access(access_or([
            access.admin(),
            access.authenticated(),
            conditional(move |_| allows_guests, is_guest, |_| false),
        ]))
        .delete_access(owner())
        .read_access(owner())
        .update_access(owner())
        .admin(
            CollectionAdmin::new()
                .description(t!("cartsCollectionDescription"))
                .group("Ecommerce")
                .use_as_title("createdAt"),
        )
        .endpoint(endpoints::add_item(matcher))
        .endpoint(endpoints::clear_cart())
        .endpoint(endpoints::merge_cart())
        .endpoint(endpoints::remove_item())
        .endpoint(endpoints::update_item())
        .field(items_field(&slugs.products, options.variants_slug()))
        .field(
            text("secret")
                .admin(in_sidebar().hidden(true).read_only(true))
                .create_access(|_| false)
                .index()
                .label(t!("cartSecret"))
                .read_access(|_| false)
                .update_access(|_| false),
        )
        .field(customer_field(&slugs.customers))
        .field(
            date("purchasedAt")
                .admin(in_sidebar().date(document! { "pickerAppearance": "dayAndTime" }))
                .label(t!("purchasedAt")),
        )
        .field(
            select("status", status)
                .admin(in_sidebar().read_only(true))
                .after_read(status_of)
                .label(t!("status"))
                .virtual_field(),
        )
        .after_read(show_new_secret)
        .before_change(move |args| prepare(products.clone(), variants.clone(), args));
    let Some(currencies) = &options.currencies else {
        return collection;
    };
    let mut subtotal = amount_field(currencies, None).label(t!("subtotal"));
    subtotal.base.name = Some("subtotal".into());
    collection.field(
        cargohold_contracts::row()
            .admin(in_sidebar())
            .field(subtotal)
            .field(currency_field(currencies)),
    )
}

fn is_guest(args: AccessArgs) -> bool {
    args.req.user.is_none()
}

fn with_secret(allows_guests: bool) -> AccessFunction {
    let filter = move |args: AccessArgs| {
        let secret = args.req.context.get("cartSecret");
        let secret = secret.defined_or(args.req.query.prop("secret"));
        match secret {
            Some(Value::String(secret)) if allows_guests && !secret.is_empty() => {
                Access::Where(field("secret").equals(secret))
            }
            _ => Access::Deny,
        }
    };
    AccessFunction::new(filter)
}

fn status_of(args: FieldHookArgs) -> Value {
    if args.data.prop("purchasedAt").is_truthy() {
        return "purchased".into();
    }
    let created_at = args.data.prop("createdAt");
    let is_new = created_at.is_truthy() && now_ms() - time_of(created_at) < WEEK;
    if is_new { "active" } else { "abandoned" }.into()
}

fn show_new_secret(args: ReadHookArgs) -> Option<Document> {
    let secret = args.req.context.get("newCartSecret");
    let secret = secret.filter(|secret| secret.is_truthy())?;
    let mut doc = args.doc;
    doc.insert("secret".into(), secret);
    Some(doc)
}

async fn prepare(
    products_slug: String,
    variants_slug: String,
    args: BeforeChangeArgs,
) -> Result<Document> {
    let BeforeChangeArgs {
        mut data,
        operation,
        req,
        ..
    } = args;
    let has_owner = data.prop("customer").is_truthy() || data.prop("secret").is_truthy();
    if operation == Operation::Create && !has_owner {
        let secret = random_hex(20);
        data.insert("secret".into(), secret.as_str().into());
        req.context.set("newCartSecret", secret);
    }
    let price_field = format!("priceIn{}", data.prop("currency").to_text());
    let mut subtotal = 0.0;
    for item in data.prop("items").list().into_iter().flatten() {
        let variant = item.prop("variant").filter(|variant| variant.is_truthy());
        let (slug, target) = match variant {
            Some(variant) => (&variants_slug, Some(variant)),
            None => (&products_slug, item.prop("product")),
        };
        let price = price_of(&req, slug, target, &price_field).await?;
        subtotal += price * item.prop("quantity").to_number();
    }
    data.insert("subtotal".into(), js_number(subtotal));
    Ok::<_, Error>(data)
}

async fn price_of(req: &Req, slug: &str, target: Option<&Value>, price_field: &str) -> Result<f64> {
    let find = FindById::new(slug, id_of(target).to_id())
        .depth(0)
        .override_access(true)
        .select(Select::include([price_field]));
    let found = req.cms.find_by_id(find).await?;
    Ok(found.prop(price_field).to_number())
}
