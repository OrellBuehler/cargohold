mod confirm;
mod initiate;
mod stripe;
mod validation;

use std::fmt;

use cargohold_contracts::{
    Document, Endpoint, Field, FindById, Function, IntoFunction, Req, Response, Result, Select,
    Value, json, json_response,
};
use cargohold_js::{Js, Prop};
use cargohold_local_api::LocalApi;
use http::StatusCode;

pub use confirm::FinalizeOrder;
pub use stripe::{StripeAdapterOptions, StripeEventArgs, stripe_adapter};
pub use validation::{ProductsValidation, ProductsValidationArgs, default_products_validation};

use super::{Currencies, Slugs};

#[derive(Clone)]
pub struct PaymentAdapter {
    pub confirm_order: Function<ConfirmOrderArgs, Value>,
    pub endpoints: Vec<Endpoint>,
    pub group: Field,
    pub initiate_payment: Function<InitiatePaymentArgs, Value>,
    pub label: Option<String>,
    pub name: String,
}

impl fmt::Debug for PaymentAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PaymentAdapter")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl PaymentAdapter {
    pub fn new<M, N>(
        name: impl Into<String>,
        group: impl Into<Field>,
        initiate_payment: impl IntoFunction<InitiatePaymentArgs, Value, M>,
        confirm_order: impl IntoFunction<ConfirmOrderArgs, Value, N>,
    ) -> Self {
        Self {
            confirm_order: confirm_order.into_function(),
            endpoints: Vec::new(),
            group: group.into(),
            initiate_payment: initiate_payment.into_function(),
            label: None,
            name: name.into(),
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn endpoint(mut self, endpoint: Endpoint) -> Self {
        self.endpoints.push(endpoint);
        self
    }
}

#[derive(Clone, Debug)]
pub struct InitiatePaymentArgs {
    pub billing_address: Option<Value>,
    pub cart: Document,
    pub currency: String,
    pub customer_email: String,
    pub customers_slug: String,
    pub req: Req,
    pub shipping_address: Option<Value>,
    pub transactions_slug: String,
}

#[derive(Clone, Debug)]
pub struct ConfirmOrderArgs {
    pub carts_slug: String,
    pub customers_slug: String,
    pub data: Document,
    pub finalize_order: FinalizeOrder,
    pub orders_slug: String,
    pub req: Req,
    pub transactions_slug: String,
}

#[derive(Clone, Debug)]
pub(super) struct Payment {
    pub currencies: Currencies,
    pub method: PaymentAdapter,
    pub products_validation: Option<ProductsValidation>,
    pub slugs: Slugs,
}

impl Payment {
    pub(super) fn endpoints(self) -> Vec<Endpoint> {
        let path = format!("/payments/{}", self.method.name);
        let own = self.method.endpoints.clone().into_iter().map(|mut own| {
            let slash = if own.path.starts_with("/") { "" } else { "/" };
            own.path = format!("{path}{slash}{}", own.path);
            own
        });
        let payment = self.clone();
        let initiate = Endpoint::post(format!("{path}/initiate"), move |req| {
            initiate::initiate(payment.clone(), req)
        });
        let confirm = Endpoint::post(format!("{path}/confirm-order"), move |req| {
            confirm::confirm(self.clone(), req)
        });
        [initiate, confirm].into_iter().chain(own).collect()
    }
}

fn message(status: StatusCode, message: &str) -> Result<Response> {
    json_response(status, &json!({ "message": message }))
}

struct Purchase {
    cart: Document,
    currency: String,
    customer_email: String,
    req: Req,
}

impl Purchase {
    async fn of(
        req: Req,
        currencies: &Currencies,
        carts_slug: &str,
    ) -> Result<std::result::Result<Self, Response>> {
        let customer_email = match &req.user {
            Some(user) => user.prop("email").to_json(),
            None => req.data.prop("customerEmail").cloned(),
        };
        let customer_email = customer_email.string().unwrap_or_default();
        if req.user.is_none() && str::trim(&customer_email).is_empty() {
            let text = "A customer email is required to make a purchase.";
            return message(StatusCode::BAD_REQUEST, text).map(Err);
        }
        let given = req.data.prop("cartID").filter(|id| id.is_truthy()).cloned();
        let own = req.user.prop("cart").prop("docs").prop(0).cloned();
        let (cart_id, cart) = match (given, own) {
            (None, Some(Value::Object(cart))) => (None, Some(cart)),
            (given, own) => (given.or(own), None),
        };
        let (req, cart) = match (cart, cart_id.filter(|id| id.is_truthy())) {
            (Some(cart), _) => (req, cart),
            (None, Some(id)) => find_cart(req, carts_slug, &id).await?,
            (None, None) => {
                return message(StatusCode::BAD_REQUEST, "Cart ID is required.").map(Err);
            }
        };
        let currency = cart.prop("currency").string();
        let currency = currency.filter(|currency| !currency.is_empty());
        let currency = currency.unwrap_or_else(|| currencies.default_currency.clone());
        if currency.is_empty() {
            return message(StatusCode::BAD_REQUEST, "Currency is required.").map(Err);
        }
        Ok(Ok(Self {
            cart,
            currency,
            customer_email,
            req,
        }))
    }
}

async fn find_cart(req: Req, slug: &str, id: &Value) -> Result<(Req, Document)> {
    let secret = req.data.prop("secret").string();
    let req = match secret.filter(|secret| !secret.is_empty()) {
        None => req,
        Some(secret) => {
            let mut query = Document::clone(&req.query);
            query.insert("secret".into(), secret.into());
            req.with(|parts| parts.query = query.into())
        }
    };
    let select = ["id", "currency", "customerEmail", "items", "subtotal"];
    let find = FindById::new(slug, id.to_id())
        .depth(2)
        .override_access(false)
        .req(&req)
        .select(Select::include(select));
    let cart = req.cms.find_by_id(find).await?.unwrap_or_default();
    Ok((req, cart))
}
