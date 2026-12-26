use cargohold_contracts::{Endpoint, Req, Response, Result, json, json_response};
use cargohold_http::read_data;
use cargohold_js::{Js, Prop};
use http::StatusCode;

use super::operations::{self, CartItemMatcher, CartOperation, CartResult, MergeCart};

const SLUG: &str = "carts";

fn refused(status: StatusCode, message: &str) -> Result<Response> {
    json_response(status, &json!({ "message": message, "success": false }))
}

fn invalid(message: &str) -> Result<Response> {
    refused(StatusCode::BAD_REQUEST, message)
}

fn answer(result: &CartResult) -> Result<Response> {
    let status = match result.success {
        true => StatusCode::OK,
        false => StatusCode::NOT_FOUND,
    };
    json_response(status, result)
}

fn cart_of(req: &Req) -> CartOperation {
    let cart = CartOperation::new(req, SLUG, req.route_params.prop("id").to_id());
    match req.data.prop("secret").filter(|secret| secret.is_truthy()) {
        Some(secret) => cart.secret(&secret.to_text()),
        None => cart,
    }
}

pub(super) fn add_item(matcher: Option<CartItemMatcher>) -> Endpoint {
    Endpoint::post("/:id/add-item", move |req: Req| {
        let matcher = matcher.clone();
        async move {
            let req = read_data(&req).await?;
            let item = req.data.prop("item");
            if !item.prop("product").is_truthy() {
                return invalid("Item with product ID is required");
            }
            let quantity = req.data.prop("quantity").cloned();
            let item = item.to_object();
            let result = operations::add_item(cart_of(&req), item, quantity, matcher.as_ref());
            answer(&result.await?)
        }
    })
}

pub(super) fn clear_cart() -> Endpoint {
    Endpoint::post("/:id/clear", async |req: Req| {
        let req = read_data(&req).await?;
        answer(&operations::clear_cart(cart_of(&req)).await?)
    })
}

pub(super) fn merge_cart() -> Endpoint {
    Endpoint::post("/:id/merge", async |req: Req| {
        if req.user.is_none() {
            return refused(StatusCode::UNAUTHORIZED, "Authentication required");
        }
        let req = read_data(&req).await?;
        let given = |name| req.data.prop(name).filter(|value| value.is_truthy());
        let Some(source_cart_id) = given("sourceCartID") else {
            return invalid("Source cart ID is required");
        };
        let Some(source_secret) = given("sourceSecret") else {
            return invalid("Source cart secret is required");
        };
        let source = MergeCart {
            source_cart_id: source_cart_id.to_id(),
            source_secret: source_secret.to_text(),
        };
        let target = CartOperation::new(&req, SLUG, req.route_params.prop("id").to_id());
        answer(&operations::merge_cart(target, source, None).await?)
    })
}

pub(super) fn remove_item() -> Endpoint {
    Endpoint::post("/:id/remove-item", async |req: Req| {
        let req = read_data(&req).await?;
        let Some(item) = req.data.prop("itemID").filter(|id| id.is_truthy()) else {
            return invalid("Item ID is required");
        };
        answer(&operations::remove_item(cart_of(&req), item).await?)
    })
}

pub(super) fn update_item() -> Endpoint {
    Endpoint::post("/:id/update-item", async |req: Req| {
        let req = read_data(&req).await?;
        let Some(item) = req.data.prop("itemID").filter(|id| id.is_truthy()) else {
            return invalid("Item ID is required");
        };
        let Some(quantity) = req.data.prop("quantity") else {
            return invalid("Quantity is required");
        };
        if !quantity.is_number() && !quantity.prop("$inc").is_number() {
            return invalid("Quantity must be a number or { $inc: number }");
        }
        let remove_on_zero = req.data.prop("removeOnZero");
        let remove_on_zero = remove_on_zero.is_undefined() || remove_on_zero.is_truthy();
        let result = operations::update_item(cart_of(&req), item, quantity, remove_on_zero);
        answer(&result.await?)
    })
}
