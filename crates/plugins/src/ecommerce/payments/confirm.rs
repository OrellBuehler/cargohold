use std::{
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

use cargohold_contracts::{
    Create, Document, Error, Find, FindById, Req, Response, Result, UpdateById, Value,
    db::{DbContext, UpdateOne},
    document, field, json, json_response,
};
use cargohold_http::read_data;
use cargohold_js::{
    Js, Prop, commit_transaction, init_transaction, iso_date, kill_transaction, now_ms, sleep,
};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{ConfirmOrderArgs, Payment, Purchase, message};
use crate::ecommerce::{Slugs, id_of, items_of, normalize_email};

const POLL_INTERVAL: f64 = 25.0;
const WAIT_TIMEOUT: f64 = 500.0;

pub(super) async fn confirm(payment: Payment, req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let purchase = match Purchase::of(req, &payment.currencies, &payment.slugs.carts).await? {
        Ok(purchase) => purchase,
        Err(response) => return Ok(response),
    };
    match settle(&payment, purchase).await {
        Ok(answer) => json_response(StatusCode::OK, &answer),
        Err(error) => {
            tracing::error!("Error confirming order. {error}");
            message(StatusCode::INTERNAL_SERVER_ERROR, "Error confirming order.")
        }
    }
}

async fn settle(payment: &Payment, purchase: Purchase) -> Result<Value> {
    let Purchase {
        cart,
        customer_email,
        mut req,
        ..
    } = purchase;
    let cart_id = cart.prop("id").filter(|id| is_id(id)).cloned();
    let cart_id = cart_id.ok_or_else(|| failed("Canonical cart ID is required."))?;
    let submitted_email = normalize_email(Some(&customer_email));
    let cart_email = normalize_email(cart.prop("customerEmail"));
    let is_other = cart_email.is_some() && cart_email != submitted_email;
    if req.user.is_none() && is_other {
        return Err(failed("Customer email does not match the cart."));
    }
    let mut data = req.data.to_object();
    data.insert("cartID".into(), cart_id.clone());
    data.insert(
        "customerEmail".into(),
        submitted_email.unwrap_or_default().into(),
    );

    let owns_transaction = init_transaction(&mut req).await?;
    let finalize_order = FinalizeOrder(Arc::new(Settlement {
        cart_id,
        owns_transaction,
        slugs: payment.slugs.clone(),
        state: Mutex::new(State {
            progress: Progress::Open,
            req: req.clone(),
            transaction_id: None,
        }),
    }));
    let args = ConfirmOrderArgs {
        carts_slug: payment.slugs.carts.clone(),
        customers_slug: "users".into(),
        data,
        finalize_order: finalize_order.clone(),
        orders_slug: payment.slugs.orders.clone(),
        req,
        transactions_slug: payment.slugs.transactions.clone(),
    };
    let result = match payment.method.confirm_order.call(args).await {
        Ok(answer) => finalize_order.check(&answer).map(|()| answer),
        Err(error) => Err(error),
    };
    let mut req = finalize_order.0.req();
    match (&result, owns_transaction) {
        (Ok(_), true) => commit_transaction(&mut req).await?,
        (Err(_), true) => kill_transaction(&mut req).await?,
        (_, false) => {}
    }
    result
}

#[derive(Clone)]
pub struct FinalizeOrder(Arc<Settlement>);

impl fmt::Debug for FinalizeOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FinalizeOrder")
    }
}

struct Settlement {
    cart_id: Value,
    owns_transaction: bool,
    slugs: Slugs,
    state: Mutex<State>,
}

struct State {
    progress: Progress,
    req: Req,
    transaction_id: Option<Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Progress {
    Open,
    Started,
    Done,
}

impl FinalizeOrder {
    pub async fn call(&self, order_data: Document, transaction_id: &Value) -> Result<Document> {
        let settlement = &self.0;
        let req = settlement.with_state(|state| {
            if state.progress != Progress::Open {
                return Err(failed(
                    "Order settlement was already finalized for this request.",
                ));
            }
            state.progress = Progress::Started;
            state.transaction_id = Some(transaction_id.clone());
            Ok(state.req.clone())
        })?;
        let order = match settlement.finalize(&req, order_data, transaction_id).await {
            Err(error) if settlement.owns_transaction && is_write_conflict(&error) => {
                let mut req = req;
                kill_transaction(&mut req).await?;
                settlement.with_state(|state| state.req = req.clone());
                settlement.wait_for_order(&req, transaction_id).await?
            }
            result => result?,
        };
        settlement.with_state(|state| state.progress = Progress::Done);
        Ok(order)
    }

    fn check(&self, answer: &Value) -> Result<()> {
        let transaction_id = answer.prop("transactionID").filter(|id| is_id(id));
        let transaction_id =
            transaction_id.ok_or_else(|| failed("Transaction ID is missing or invalid."))?;
        self.0.with_state(|state| match state.progress {
            Progress::Open => Err(failed("Payment adapter did not finalize the order.")),
            Progress::Started => Err(failed("Order settlement did not complete successfully.")),
            Progress::Done if !is_same_id(state.transaction_id.as_ref(), Some(transaction_id)) => {
                Err(failed(
                    "Confirmation response transaction does not match the settlement.",
                ))
            }
            Progress::Done => Ok(()),
        })
    }
}

impl Settlement {
    fn with_state<T>(&self, work: impl FnOnce(&mut State) -> T) -> T {
        work(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn req(&self) -> Req {
        self.with_state(|state| state.req.clone())
    }

    async fn finalize(
        &self,
        req: &Req,
        mut order_data: Document,
        transaction_id: &Value,
    ) -> Result<Document> {
        if !is_id(transaction_id) {
            return Err(failed("Transaction ID is missing or invalid."));
        }
        let slugs = &self.slugs;
        let claim = UpdateOne::new(
            slugs.transactions.as_str(),
            document! { "status": "processing" },
        )
        .filter(
            field("id")
                .equals(transaction_id.clone())
                .and(field("status").equals("pending"))
                .and(field("order").exists(false)),
        )
        .options(document! { "atomic": true });
        if self.update(req, claim).await?.is_none() {
            return self.wait_for_order(req, transaction_id).await;
        }
        let transaction = self.transaction(req, transaction_id).await?;
        if !transaction.prop("status").is("processing") {
            return Err(failed(
                "Claimed transaction could not be loaded for settlement.",
            ));
        }
        let known = req
            .cms
            .find_one(self.orders_of(req, transaction_id))
            .await?;
        if known.is_some() {
            return Err(failed(
                "An order already references the claimed transaction.",
            ));
        }

        order_data.insert("transactions".into(), json!([transaction_id]));
        let create = Create::new(slugs.orders.as_str(), order_data)
            .override_access(true)
            .req(req);
        let order = req.cms.create(create).await?;
        let order_id = order.prop("id").filter(|id| is_id(id));
        let order_id = order_id.ok_or_else(|| failed("order ID is missing or invalid."))?;

        let purchased = document! { "purchasedAt": iso_date(now_ms()) };
        self.save(req, &slugs.carts, &self.cart_id, purchased)
            .await?;
        self.decrement_inventory(req, &transaction).await?;
        let settled = document! { "order": order_id, "status": "succeeded" };
        self.save(req, &slugs.transactions, transaction_id, settled)
            .await?;
        Ok(order)
    }

    async fn update(&self, req: &Req, update: UpdateOne) -> Result<Option<Document>> {
        let context = DbContext {
            transaction: req.transaction.clone(),
            i18n: req.i18n.clone(),
        };
        req.cms.db.update_one(&context, update).await
    }

    async fn save(&self, req: &Req, slug: &str, id: &Value, data: Document) -> Result<()> {
        let update = UpdateById::new(slug, id.to_id(), data)
            .override_access(true)
            .req(req);
        req.cms.update_by_id(update).await?;
        Ok(())
    }

    async fn transaction(&self, req: &Req, id: &Value) -> Result<Document> {
        let find = FindById::new(self.slugs.transactions.as_str(), id.to_id())
            .depth(0)
            .override_access(true)
            .req(req);
        Ok(req.cms.find_by_id(find).await?.unwrap_or_default())
    }

    fn orders_of(&self, req: &Req, transaction_id: &Value) -> Find {
        Find::new(self.slugs.orders.as_str())
            .depth(0)
            .filter(field("transactions").equals(transaction_id.clone()))
            .override_access(true)
            .req(req)
    }

    async fn decrement_inventory(&self, req: &Req, transaction: &Document) -> Result<()> {
        let items = items_of(transaction.prop("items"));
        if items.is_empty() {
            return Err(failed(
                "Inventory transaction items are missing or invalid.",
            ));
        }
        for item in items {
            let quantity = item
                .prop("quantity")
                .filter(|quantity| quantity.is_number());
            let quantity = quantity
                .map(Js::to_number)
                .filter(|quantity| *quantity > 0.0);
            let quantity =
                quantity.ok_or_else(|| failed("Inventory item quantity is missing or invalid."))?;
            let variant = item.prop("variant").filter(|variant| !variant.is_null());
            let (slug, id) = match variant {
                Some(variant) => (&self.slugs.variants, Some(variant)),
                None => (&self.slugs.products, item.prop("product")),
            };
            let id = id.filter(|id| is_id(id));
            let id = id.ok_or_else(|| failed("Inventory item target is missing or invalid."))?;
            let less = cargohold_contracts::js_number(-quantity);
            let update = UpdateOne::new(slug.as_str(), document! { "inventory": { "$inc": less } });
            if self.update(req, update.id(id.to_id())).await?.is_none() {
                return Err(failed("Inventory item could not be updated."));
            }
        }
        Ok(())
    }

    async fn wait_for_order(&self, req: &Req, transaction_id: &Value) -> Result<Document> {
        let deadline = now_ms() + WAIT_TIMEOUT;
        loop {
            let transaction = self.transaction(req, transaction_id).await?;
            match transaction.prop("status").string().as_deref() {
                Some("succeeded") => {
                    let order_id = transaction.prop("order");
                    return self.linked_order(req, order_id, transaction_id).await;
                }
                Some("pending" | "processing") => {}
                _ => return Err(failed("Transaction is not available for settlement.")),
            }
            let rest = deadline - now_ms();
            if rest <= 0.0 {
                return Err(failed("Transaction settlement did not complete in time."));
            }
            sleep(POLL_INTERVAL.min(rest)).await;
        }
    }

    async fn linked_order(
        &self,
        req: &Req,
        order_id: Option<&Value>,
        transaction_id: &Value,
    ) -> Result<Document> {
        let order_id = id_of(order_id).filter(|id| is_id(id));
        let order_id = order_id.ok_or_else(|| failed("order ID is missing or invalid."))?;
        let find = self.orders_of(req, transaction_id).disable_errors(true);
        let order = req.cms.find_unique(find).await?;
        let order = order.filter(|order| is_same_id(order.prop("id"), Some(order_id)));
        order.ok_or_else(|| failed("Transaction does not have exactly one canonical linked order."))
    }
}

fn failed(message: &str) -> Error {
    Error::internal(message)
}

fn is_write_conflict(error: &Error) -> bool {
    let is_named = |name| str::contains(&error.message, name);
    is_named("WriteConflict") || is_named("TransientTransactionError")
}

fn is_id(id: &Value) -> bool {
    match id {
        Value::Number(_) => true,
        Value::String(id) => !str::trim(id).is_empty(),
        _ => false,
    }
}

fn is_same_id(one: Option<&Value>, other: Option<&Value>) -> bool {
    let of = |id| id_of(id).filter(|id| is_id(id)).map(Js::to_text);
    of(one) == of(other)
}
