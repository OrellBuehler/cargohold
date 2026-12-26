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

#[cfg(test)]
mod tests {
    use cargohold_contracts::{document, json};

    use super::*;

    type Change = fn(&mut Case);

    struct Case {
        cart: Value,
        email: Value,
        intent: Value,
        items: Value,
        transaction: Document,
        user: Option<User>,
    }

    fn valid() -> Case {
        let items = json!([{ "id": "item-1", "product": 5, "quantity": 1 }]);
        Case {
            cart: json!(7),
            email: json!("buyer@example.com"),
            intent: json!({
                "amount": 1000,
                "currency": "usd",
                "customer": "cus-1",
                "id": "pi_1",
                "metadata": { "cartID": "7" },
                "status": "succeeded",
            }),
            items: items.clone(),
            transaction: document! {
                "amount": 1000,
                "cart": 7,
                "currency": "USD",
                "customer": 3,
                "items": items,
                "stripe": { "customerID": "cus-1", "paymentIntentID": "pi_1" },
            },
            user: Some(document! { "id": 3 }.into()),
        }
    }

    fn check(change: impl Fn(&mut Case)) -> Option<String> {
        let mut case = valid();
        change(&mut case);
        let settlement = Settlement {
            cart_id: Some(&case.cart),
            cart_items: &case.items,
            customer_email: Some(&case.email),
            intent: &case.intent,
            intent_id: "pi_1",
            transaction: &case.transaction,
            user: case.user.as_ref(),
        };
        settlement.check().err().map(|error| error.message.clone())
    }

    fn as_guest(case: &mut Case, email: &str) {
        case.user = None;
        case.transaction.remove("customer");
        case.transaction
            .insert("customerEmail".into(), email.into());
    }

    #[test]
    fn only_a_payment_that_fits_its_transaction_is_settled() {
        assert_eq!(check(|_| {}), None);
        assert_eq!(check(|case| as_guest(case, " Buyer@Example.COM ")), None);

        let refused: [(&str, Change); 14] = [
            ("PaymentIntent does not match the transaction", |case| {
                case.transaction["stripe"]["paymentIntentID"] = "pi_2".into();
            }),
            (
                "Canonical cart does not match the transaction cart",
                |case| {
                    case.cart = 8.into();
                },
            ),
            (
                "Canonical cart does not match the PaymentIntent cart",
                |case| {
                    case.intent["metadata"]["cartID"] = "8".into();
                },
            ),
            (
                "Authenticated customer does not match the transaction customer",
                |case| case.transaction["customer"] = 4.into(),
            ),
            (
                "Guest transaction belongs to an authenticated customer",
                |case| {
                    case.user = None;
                },
            ),
            ("Guest email does not match the transaction email", |case| {
                as_guest(case, "other@example.com");
            }),
            ("Stripe customer does not match the transaction", |case| {
                case.intent["customer"] = "cus-2".into();
            }),
            (
                "Stripe amount does not match the transaction amount",
                |case| {
                    case.intent["amount"] = 999.into();
                },
            ),
            (
                "Stripe currency does not match the transaction currency",
                |case| case.intent["currency"] = "eur".into(),
            ),
            (
                "Stripe currency does not match the transaction currency",
                |case| case.transaction["currency"] = "usd".into(),
            ),
            (
                "Stripe cart items do not match the transaction items",
                |case| {
                    case.items[0]["quantity"] = 2.into();
                },
            ),
            (
                "Stripe cart items do not match the transaction items",
                |case| {
                    case.items[0]["gift"] = json!({ "variant": null });
                    case.transaction["items"][0]["gift"] = json!({});
                },
            ),
            ("Cart items are missing or invalid", |case| {
                case.items[0]["product"] = Value::Null;
            }),
            ("Payment not completed.", |case| {
                case.intent["status"] = "processing".into();
            }),
        ];
        for (message, change) in refused {
            assert_eq!(check(change).as_deref(), Some(message));
        }
    }

    #[test]
    fn the_same_items_may_be_written_in_other_ways() {
        let same: [fn(&mut Case); 3] = [
            |case| case.items[0]["product"] = json!({ "id": "5", "name": "Hat" }),
            |case| case.transaction["items"][0]["variant"] = Value::Null,
            |case| {
                case.items[0]["gift"] = json!({ "from": "Ada", "to": ["Bob"] });
                case.transaction["items"][0]["gift"] = json!({ "to": ["Bob"], "from": "Ada" });
            },
        ];
        for change in same {
            assert_eq!(check(change), None);
        }
    }
}
