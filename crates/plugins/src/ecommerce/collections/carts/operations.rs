use cargohold_contracts::{
    Context, DeleteById, Document, Find, FindById, Id, Req, Result, SyncFunction, UpdateById,
    Value, document, field, js_number, json,
};
use cargohold_js::{Js, Prop, add, without};
use cargohold_local_api::LocalApi;
use serde::Serialize;

use crate::ecommerce::id_of;

pub type CartItemMatcher = SyncFunction<CartItemMatcherArgs, bool>;

#[derive(Clone, Debug)]
pub struct CartItemMatcherArgs {
    pub existing_item: Document,
    pub new_item: Document,
}

#[derive(Clone, Debug)]
pub struct CartOperation {
    pub cart_id: Id,
    pub carts_slug: String,
    pub req: Req,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CartResult {
    pub cart: Option<Document>,
    pub message: String,
    pub success: bool,
}

impl CartResult {
    fn failed(cart: Option<Document>, message: String) -> Self {
        Self {
            cart,
            message,
            success: false,
        }
    }
}

impl CartOperation {
    pub fn new(req: &Req, carts_slug: impl Into<String>, cart_id: impl Into<Id>) -> Self {
        Self {
            cart_id: cart_id.into(),
            carts_slug: carts_slug.into(),
            req: req.clone(),
        }
    }

    pub fn secret(mut self, secret: &str) -> Self {
        let mut values = self.req.context.to_document();
        values.insert("cartSecret".into(), secret.into());
        let context = Context::default();
        context.extend(values);
        self.req = self.req.with(|parts| parts.context = context);
        self
    }

    async fn cart(&self) -> Result<Document> {
        let find = FindById::new(self.carts_slug.as_str(), self.cart_id.clone())
            .depth(0)
            .override_access(false)
            .req(&self.req);
        Ok(self.req.cms.find_by_id(find).await?.unwrap_or_default())
    }

    async fn save(&self, items: Vec<Value>, message: impl Into<String>) -> Result<CartResult> {
        let data = document! { "items": items };
        let update = UpdateById::new(self.carts_slug.as_str(), self.cart_id.clone(), data)
            .depth(0)
            .override_access(false)
            .req(&self.req);
        Ok(CartResult {
            cart: Some(self.req.cms.update_by_id(update).await?),
            message: message.into(),
            success: true,
        })
    }
}

fn items_of(cart: &Document) -> Vec<Value> {
    cart.prop("items").list().cloned().unwrap_or_default()
}

fn place_of(items: &[Value], item_id: &Value) -> Option<usize> {
    items.iter().position(|item| item.prop("id").is(item_id))
}

pub fn default_cart_item_matcher(args: CartItemMatcherArgs) -> bool {
    let of = |name| id_of(args.existing_item.prop(name));
    let new_variant = args.new_item.prop("variant");
    of("product").is(args.new_item.prop("product"))
        && match new_variant.is_truthy() {
            true => of("variant").is(new_variant),
            false => !of("variant").is_truthy(),
        }
}

pub async fn add_item(
    cart: CartOperation,
    item: Document,
    quantity: Option<Value>,
    matcher: Option<&CartItemMatcher>,
) -> Result<CartResult> {
    let mut items = items_of(&cart.cart().await?);
    let quantity = quantity.unwrap_or_else(|| 1.into());
    let is_same = |existing: &Value| {
        let args = CartItemMatcherArgs {
            existing_item: existing.to_object(),
            new_item: item.clone(),
        };
        match matcher {
            Some(matcher) => matcher.call(args),
            None => default_cart_item_matcher(args),
        }
    };
    if let Some(place) = items.iter().position(is_same) {
        let sum = add(items[place].prop("quantity"), quantity);
        items[place]["quantity"] = sum;
        return cart.save(items, "Item quantity updated").await;
    }
    let mut new_item = document! {
        "product": item.prop("product"),
        "quantity": quantity,
    };
    if let Some(variant) = item.prop("variant").filter(|variant| variant.is_truthy()) {
        new_item.insert("variant".into(), variant.clone());
    }
    new_item.extend(without(&item, &["product", "quantity", "variant"]));
    items.push(new_item.into());
    cart.save(items, "Item added to cart").await
}

pub async fn clear_cart(cart: CartOperation) -> Result<CartResult> {
    cart.cart().await?;
    cart.save(Vec::new(), "Cart cleared").await
}

pub async fn remove_item(operation: CartOperation, item_id: &Value) -> Result<CartResult> {
    let cart = operation.cart().await?;
    let mut items = items_of(&cart);
    let Some(place) = place_of(&items, item_id) else {
        return Ok(CartResult::failed(Some(cart), not_in_cart(item_id)));
    };
    items.remove(place);
    operation.save(items, "Item removed from cart").await
}

fn not_in_cart(item_id: &Value) -> String {
    format!("Item with ID {} not found in cart", item_id.to_text())
}

pub async fn update_item(
    operation: CartOperation,
    item_id: &Value,
    quantity: &Value,
    remove_on_zero: bool,
) -> Result<CartResult> {
    let cart = operation.cart().await?;
    let mut items = items_of(&cart);
    let Some(place) = place_of(&items, item_id) else {
        return Ok(CartResult::failed(Some(cart), not_in_cart(item_id)));
    };
    let current = items[place].prop("quantity").to_number();
    let quantity = match quantity.prop("$inc") {
        Some(more) => current + more.to_number(),
        None => quantity.to_number(),
    };
    if quantity <= 0.0 && remove_on_zero {
        items.remove(place);
        return operation.save(items, "Item removed from cart").await;
    }
    let quantity = match remove_on_zero {
        true => quantity,
        false => quantity.max(1.0),
    };
    items[place]["quantity"] = js_number(quantity);
    operation.save(items, "Item quantity updated").await
}

#[derive(Clone, Debug)]
pub struct MergeCart {
    pub source_cart_id: Id,
    pub source_secret: String,
}

pub async fn merge_cart(
    target: CartOperation,
    source: MergeCart,
    matcher: Option<&CartItemMatcher>,
) -> Result<CartResult> {
    let CartOperation {
        carts_slug, req, ..
    } = &target;
    let id = source.source_cart_id;
    let find = Find::new(carts_slug.as_str())
        .depth(0)
        .filter(
            field("id")
                .equals(json!(id))
                .and(field("secret").equals(source.source_secret)),
        )
        .override_access(true)
        .req(req);
    let Some(guest_cart) = req.cms.find_one(find).await? else {
        let message = format!("Source cart with ID {id} not found or secret mismatch");
        return Ok(CartResult::failed(None, message));
    };
    let source_items = items_of(&guest_cart);
    let mut items = items_of(&target.cart().await?);
    for source_item in &source_items {
        let is_same = |existing: &Value| {
            let args = CartItemMatcherArgs {
                existing_item: existing.to_object(),
                new_item: source_item.to_object(),
            };
            match matcher {
                Some(matcher) => matcher.call(args),
                None => is_same_item(&args),
            }
        };
        match items.iter().position(is_same) {
            Some(place) => {
                let quantity = source_item.prop("quantity");
                let sum = add(items[place].prop("quantity"), quantity);
                items[place]["quantity"] = sum;
            }
            None => items.push(without(source_item, &["id"]).into()),
        }
    }
    let message = format!("Merged {} items from guest cart", source_items.len());
    let result = target.save(items, message).await?;
    let delete = DeleteById::new(carts_slug.as_str(), id)
        .override_access(true)
        .req(req);
    if let Err(error) = req.cms.delete_by_id(delete).await {
        tracing::warn!("The guest cart stays after it was merged: {error}");
    }
    Ok(result)
}

fn is_same_item(args: &CartItemMatcherArgs) -> bool {
    let is_same = |name| {
        let of = |item| id_of(Prop::prop(item, name)).filter(|id| id.is_truthy());
        of(&args.existing_item).is(of(&args.new_item))
    };
    is_same("product") && is_same("variant")
}
