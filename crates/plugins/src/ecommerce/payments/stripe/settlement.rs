use cargohold_contracts::{Document, Error, Result, User, Value};
use cargohold_js::{Js, Prop};

use crate::ecommerce::{id_of, normalize_email};

pub(super) struct Settlement<'a> {
    pub cart_id: Option<&'a Value>,
    pub cart_items: &'a Value,
    pub customer_email: Option<&'a Value>,
    pub intent: &'a Value,
    pub intent_id: &'a str,
    pub transaction: &'a Document,
    pub user: Option<&'a User>,
}

fn relation(value: Option<&Value>) -> Option<String> {
    let id = id_of(value).filter(|id| id.is_number() || id.is_string());
    id.map(Js::to_text).filter(|id| !str::trim(id).is_empty())
}

fn ensure(is_met: bool, message: &str) -> Result<()> {
    match is_met {
        true => Ok(()),
        false => Err(Error::internal(message)),
    }
}

fn normalized(items: Option<&Value>) -> Result<Vec<Document>> {
    let invalid = || Error::internal("Cart items are missing or invalid");
    let items = items.list().filter(|items| !items.is_empty());
    let normalize = |item: &Value| {
        let mut item = item.as_object().cloned().ok_or_else(invalid)?;
        let product = relation(item.get("product")).ok_or_else(invalid)?;
        if !item.prop("quantity").is_number() {
            return Err(invalid());
        }
        item.insert("product".into(), product.into());
        match item.shift_remove("variant") {
            None | Some(Value::Null) => {}
            variant => {
                let variant = relation(variant.as_ref())
                    .ok_or_else(|| Error::internal("Cart item variant relationship is invalid"))?;
                item.insert("variant".into(), variant.into());
            }
        }
        Ok(item)
    };
    items.ok_or_else(invalid)?.iter().map(normalize).collect()
}

impl Settlement<'_> {
    pub(super) fn check(&self) -> Result<()> {
        let (intent, transaction) = (self.intent, self.transaction);
        let own = transaction.prop("stripe");
        ensure(
            own.prop("paymentIntentID").is(self.intent_id) && intent.prop("id").is(self.intent_id),
            "PaymentIntent does not match the transaction",
        )?;
        let cart = relation(self.cart_id);
        ensure(
            cart.is_some() && cart == relation(transaction.prop("cart")),
            "Canonical cart does not match the transaction cart",
        )?;
        ensure(
            cart == relation(intent.prop("metadata").prop("cartID")),
            "Canonical cart does not match the PaymentIntent cart",
        )?;
        self.check_customer()?;
        let customer = own.prop("customerID").filter(|id| id.is_string());
        let customer = customer.map(Js::to_text).filter(|id| !id.is_empty());
        ensure(
            customer.is_some() && customer == relation(intent.prop("customer")),
            "Stripe customer does not match the transaction",
        )?;
        ensure(
            intent.prop("amount").is(transaction.prop("amount")),
            "Stripe amount does not match the transaction amount",
        )?;
        let currency = intent.prop("currency").upper_case();
        ensure(
            currency.is_some() && currency == transaction.prop("currency").string(),
            "Stripe currency does not match the transaction currency",
        )?;
        ensure(
            normalized(Some(self.cart_items))? == normalized(transaction.prop("items"))?,
            "Stripe cart items do not match the transaction items",
        )?;
        ensure(
            intent.prop("status").is("succeeded"),
            "Payment not completed.",
        )
    }

    fn check_customer(&self) -> Result<()> {
        let customer = relation(self.transaction.prop("customer"));
        let Some(user) = self.user else {
            ensure(
                customer.is_none(),
                "Guest transaction belongs to an authenticated customer",
            )?;
            let email = normalize_email(self.customer_email);
            return ensure(
                email.is_some() && email == normalize_email(self.transaction.prop("customerEmail")),
                "Guest email does not match the transaction email",
            );
        };
        let user = relation(user.prop("id"));
        ensure(
            user.is_some(),
            "Authenticated customer ID is missing or invalid",
        )?;
        ensure(
            user == customer,
            "Authenticated customer does not match the transaction customer",
        )
    }
}
